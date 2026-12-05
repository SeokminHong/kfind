#!/usr/bin/env bash

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
package_dir="$repo_root/packages/kfind"
pnpm --dir "$package_dir" install --frozen-lockfile --ignore-scripts
assets_dir="$package_dir/assets"
component_source_dir="${KFIND_COMPONENT_RESOURCE_DIR:-$repo_root/target/component-resource}"
full_pos_source_dir="${KFIND_FULL_POS_RESOURCE_DIR:-$repo_root/target/full-pos-resource}"

if [[ -z "${KFIND_COMPONENT_RESOURCE_DIR:-}" ]]; then
  "$repo_root/scripts/build-component-resource.sh" "$component_source_dir"
fi
if [[ -z "${KFIND_FULL_POS_RESOURCE_DIR:-}" ]]; then
  "$repo_root/scripts/build-full-pos.sh" "$full_pos_source_dir"
fi

source "$repo_root/scripts/lib/full-pos-source.sh"
test "$(sha256_file "$full_pos_source_dir/lexicon.bin")" = "$(<"$repo_root/data/generated/full-pos.sha256")"
component_path="$component_source_dir/morphology-component-compact.kfc"
if [[ "$(sha256_file "$component_path")" != "$(<"$repo_root/data/generated/morphology-component-compact.sha256")" ]]; then
  printf 'component checksum mismatch: %s\n' "$component_path" >&2
  exit 1
fi

"$repo_root/scripts/build-wasm-profiles.sh" core "$package_dir" \
  "$repo_root/target/wasm-profiles/core.json"
rm -rf "$assets_dir"
mkdir -p "$assets_dir/LICENSES"
install -m 0644 \
  "$component_path" \
  "$assets_dir/morphology-component-compact.kfc"
install -m 0644 "$component_source_dir/MANIFEST.toml" "$assets_dir/MANIFEST.toml"
install -m 0644 "$full_pos_source_dir/lexicon.bin" "$assets_dir/full-pos.bin"
install -m 0644 "$full_pos_source_dir/MANIFEST.toml" "$assets_dir/full-pos.MANIFEST.toml"
install -m 0644 "$repo_root/data/frames/krdict.kfpf" "$assets_dir/krdict.kfpf"
install -m 0644 "$repo_root/data/frames/NOTICE.md" "$assets_dir/LICENSES/KRDict-frames-NOTICE.md"
install -m 0644 \
  "$component_source_dir/LICENSES/mecab-ko-dic-COPYING" \
  "$assets_dir/LICENSES/mecab-ko-dic-COPYING"
install -m 0644 \
  "$repo_root/data/enriched/predicates.tsv" \
  "$assets_dir/predicates.enriched.tsv"
install -m 0644 \
  "$repo_root/data/enriched/MANIFEST.toml" \
  "$assets_dir/predicates.enriched.MANIFEST.toml"
install -m 0644 \
  "$repo_root/data/enriched/NOTICE.md" \
  "$assets_dir/LICENSES/NIKL-derived-data-NOTICE.md"
cp "$repo_root/LICENSE" "$package_dir/LICENSE"
