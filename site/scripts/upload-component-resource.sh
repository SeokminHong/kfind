#!/usr/bin/env bash

set -euo pipefail

site_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
repo_root="$(cd "$site_dir/.." && pwd)"
component_dir="$repo_root/target/component-resource"
component_asset="$component_dir/morphology-component-compact.kfc"

source "$repo_root/scripts/lib/full-pos-source.sh"
if [[ ! -f "$component_asset" ]] || [[ "$(sha256_file "$component_asset")" != "$(<"$repo_root/data/generated/morphology-component-compact.sha256")" ]]; then
  "$repo_root/scripts/build-component-resource.sh" "$component_dir"
fi

wrangler r2 object put \
  "kfind-assets/morphology-component-compact.kfc" \
  --file "$component_asset" \
  --content-type "application/octet-stream" \
  --cache-control "public, max-age=3600" \
  --remote
