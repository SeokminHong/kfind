#!/usr/bin/env bash

set -euo pipefail

site_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
repo_root="$(cd "$site_dir/.." && pwd)"
wasm_dir="$site_dir/src/generated-wasm"
advanced_wasm_dir="$wasm_dir/advanced"
benchmark_dir="$site_dir/src/generated-benchmark"
benchmark_snapshot="$repo_root/docs/benchmarks/site-morphology.json"
search_baseline_snapshot="$repo_root/docs/benchmarks/site-search-baseline.json"

node "$site_dir/scripts/export-integration-benchmarks.mjs" --check

rm -rf "$wasm_dir" "$benchmark_dir"
mkdir -p "$wasm_dir" "$benchmark_dir"

node "$site_dir/scripts/export-workflow-charts.mjs" \
  "$repo_root/docs/benchmarks/assets/search-workflows-2026-12-02" \
  "$benchmark_dir/site-search-workflows.json"

wasm-pack build "$repo_root/crates/kfind-wasm" \
  --target web \
  --out-dir "$wasm_dir" \
  --out-name kfind \
  --release

wasm-pack build "$repo_root/crates/kfind-wasm" \
  --target web \
  --out-dir "$advanced_wasm_dir" \
  --out-name kfind \
  --release -- --locked --no-default-features --features contextual-evidence,robust

rm -f \
  "$wasm_dir/.gitignore" \
  "$wasm_dir/package.json" \
  "$wasm_dir/README.md" \
  "$advanced_wasm_dir/.gitignore" \
  "$advanced_wasm_dir/package.json" \
  "$advanced_wasm_dir/README.md"

frame="$repo_root/data/frames/krdict.kfpf"
expected="$(<"$repo_root/data/generated/predicate-frames.sha256")"
source "$repo_root/scripts/lib/full-pos-source.sh"
if [[ "$(sha256_file "$frame")" != "$expected" ]]; then
  echo "site Predicate Frames checksum mismatch" >&2
  exit 1
fi
install -m 0644 "$frame" "$advanced_wasm_dir/krdict.kfpf"

full_pos_dir="${KFIND_FULL_POS_RESOURCE_DIR:-$repo_root/target/full-pos-resource}"
if [[ ! -f "$full_pos_dir/lexicon.bin" ]]; then
  "$repo_root/scripts/build-full-pos.sh" "$full_pos_dir"
fi
test "$(sha256_file "$full_pos_dir/lexicon.bin")" = "$(<"$repo_root/data/generated/full-pos.sha256")"
install -m 0644 "$full_pos_dir/lexicon.bin" "$wasm_dir/full-pos.bin"
install -m 0644 "$repo_root/data/enriched/predicates.tsv" "$wasm_dir/predicates.enriched.tsv"

component_dir="$repo_root/target/component-resource"
component="$component_dir/morphology-component-compact.kfc"
if [[ ! -f "$component" ]] || [[ "$(sha256_file "$component")" != "$(<"$repo_root/data/generated/morphology-component-compact.sha256")" ]]; then
  "$repo_root/scripts/build-component-resource.sh" "$component_dir"
fi
node "$site_dir/scripts/export-search-pipeline.mjs" "$component"

install -m 0644 \
  "$benchmark_snapshot" \
  "$benchmark_dir/site-morphology.json"
install -m 0644 \
  "$search_baseline_snapshot" \
  "$benchmark_dir/site-search-baseline.json"

install -m 0644 "$repo_root/docs/benchmarks/site-dubeolsik.json" "$benchmark_dir/site-dubeolsik.json"
install -m 0644 "$repo_root/docs/benchmarks/site-natural-particle-survey.json" "$benchmark_dir/site-natural-particle-survey.json"
install -m 0644 "$repo_root/docs/benchmarks/site-main-integration.json" "$benchmark_dir/site-main-integration.json"

node "$site_dir/scripts/render-benchmark-charts.mjs" "$benchmark_dir"

pages_file_limit=$((25 * 1024 * 1024))
for asset in "$wasm_dir/kfind_bg.wasm" "$advanced_wasm_dir/kfind_bg.wasm" "$advanced_wasm_dir/krdict.kfpf"; do
  if (( $(wc -c < "$asset") >= pages_file_limit )); then
    echo "site artifact $asset exceeds the Cloudflare Pages 25 MiB file limit" >&2
    exit 1
  fi
done
