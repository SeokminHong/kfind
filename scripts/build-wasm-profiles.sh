#!/usr/bin/env bash

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
profile="${1:-}"
cargo_args=(--locked --no-default-features)
case "$profile" in
  core) cargo_args+=(--features kfind/contextual-evidence,kfind/robust) ;;
  contextual) cargo_args+=(--features contextual-evidence,kfind/robust) ;;
  *)
    echo "Usage: $0 {core|contextual} [output-dir] [profile-json]" >&2
    exit 2
    ;;
esac

output_dir="${2:-$repo_root/target/wasm-profiles/$profile}"
mkdir -p "$output_dir"
output_dir="$(cd "$output_dir" && pwd)"
profile_json="${3:-$output_dir/profile.json}"
mkdir -p "$(dirname "$profile_json")"
profile_json="$(cd "$(dirname "$profile_json")" && pwd)/$(basename "$profile_json")"
rm -f "$profile_json"
cd "$repo_root"

rm -rf "$output_dir/generated" "$output_dir/node"
wasm-pack build "$repo_root/crates/kfind-wasm" --target bundler \
  --out-dir "$output_dir/generated" --out-name kfind --release -- "${cargo_args[@]}"
wasm-pack build "$repo_root/crates/kfind-wasm" --target nodejs \
  --out-dir "$output_dir/node" --out-name kfind --release -- "${cargo_args[@]}"
rm -f "$output_dir/generated/.gitignore" "$output_dir/generated/package.json" \
  "$output_dir/generated/README.md" "$output_dir/node/.gitignore" "$output_dir/node/README.md"

node "$repo_root/scripts/lib/share-wasm-module.mjs" "$output_dir"

feature_tree="$(cargo tree --color never -p kfind-wasm --target wasm32-unknown-unknown \
  --edges normal --prefix none --format '{p}|{f}' "${cargo_args[@]}")"
node "$repo_root/scripts/lib/wasm-profile.mjs" "$profile" "$output_dir" \
  "$feature_tree" "$profile_json"
