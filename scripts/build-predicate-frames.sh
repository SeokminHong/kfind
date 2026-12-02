#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ "$#" -lt 1 || "$#" -gt 2 ]]; then
  echo "Usage: $0 {ARCHIVE|--frozen} [OUTPUT]" >&2
  exit 2
fi
source_input="$1"
if [[ "$source_input" != --frozen ]]; then
  source_input="$(cd "$(dirname "$source_input")" && pwd)/$(basename "$source_input")"
fi
output_dir="${2:-$repo_root/target/predicate-frames}"
mkdir -p "$output_dir"
output_dir="$(cd "$output_dir" && pwd)"
stage="$(mktemp -d)"
trap 'rm -rf -- "$stage"' EXIT

cd "$repo_root"
source "$repo_root/scripts/lib/full-pos-source.sh"
resource="$stage/krdict.kfpf"
if [[ "$source_input" == --frozen ]]; then
  install -m 0644 "$repo_root/data/frames/krdict.kfpf" "$resource"
else
  python3 tools/nikl-lexicon/predicate_frames.py compile "$source_input" > "$resource"
fi
sha256="$(sha256_file "$resource")"
expected="$(<data/generated/predicate-frames.sha256)"
if [[ "$sha256" != "$expected" ]]; then
  echo "Predicate Frames SHA-256 mismatch: expected $expected, got $sha256" >&2
  exit 1
fi

statistics="$(cargo run --quiet --release --locked -p kfind-data \
  --bin kfind-data-inspect-predicate-frames -- "$resource")"
IFS=$'\t' read -r bytes senses keys _ <<< "$(sed -n '2p' <<< "$statistics")"
engine_version="$(cargo pkgid --locked -p kfind-data | sed -E 's/.*[#@]//')"
python3 - "$sha256" "$bytes" "$senses" "$keys" "$engine_version" > "$stage/MANIFEST.json" <<'PY'
import json
import sys
import tomllib

sha256, size, senses, keys, engine_version = sys.argv[1:]
with open("data/SOURCES.toml", "rb") as source_file:
    source = next(row for row in tomllib.load(source_file)["source"] if row["name"] == "krdict")
print(json.dumps({
    "file": "krdict.kfpf",
    "format": "KFPF1",
    "validatedEngineVersion": engine_version,
    "engineFeature": "contextual-evidence",
    "source": {key: source[key] for key in ("title", "provider", "snapshot", "sha256", "license", "license_url")},
    "sha256": sha256,
    "bytes": int(size),
    "senseRecords": int(senses),
    "lookupKeys": int(keys),
    "notice": "NOTICE.md",
}, ensure_ascii=False, indent=2))
PY

install -m 0644 "$resource" "$output_dir/krdict.kfpf"
install -m 0644 "$repo_root/data/frames/NOTICE.md" "$output_dir/NOTICE.md"
install -m 0644 "$stage/MANIFEST.json" "$output_dir/MANIFEST.json"
printf '%s\n' "$output_dir/krdict.kfpf"
