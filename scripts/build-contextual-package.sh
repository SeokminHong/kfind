#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"
package_dir="$repo_root/packages/contextual"
cargo_version="$(cargo pkgid --locked -p kfind-wasm | sed -E 's/.*[#@]//')"
core_version="$(node -p 'require("./packages/kfind/package.json").version')"
contextual_version="$(node -p 'require("./packages/contextual/package.json").version')"
if [[ "$contextual_version" != "$core_version" || "$contextual_version" != "$cargo_version" ]]; then
  echo "Contextual, Core and Cargo versions must match" >&2
  exit 1
fi
"$repo_root/scripts/build-wasm-profiles.sh" contextual "$package_dir" \
  "$repo_root/target/wasm-profiles/contextual.json"
install -m 0644 "$repo_root/LICENSE" "$package_dir/LICENSE"
