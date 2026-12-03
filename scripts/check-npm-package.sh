#!/usr/bin/env bash

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
package_dir="$repo_root/packages/kfind"
enriched_source="$repo_root/data/enriched/predicates.tsv"
component_checksum="$repo_root/data/generated/morphology-component-compact.sha256"
full_pos_checksum="$repo_root/data/generated/full-pos.sha256"

"$repo_root/scripts/test-npm-package.sh"

cargo_version="$(
  cargo metadata --no-deps --format-version 1 |
    jq -r '.packages[] | select(.name == "kfind-wasm") | .version'
)"
npm_version="$(node -p "require('$package_dir/package.json').version")"
npm_name="$(node -p "require('$package_dir/package.json').name")"
npm_license="$(node -p "require('$package_dir/package.json').license")"
npm_bin="$(node -p "require('$package_dir/package.json').bin.kfind")"
test "$cargo_version" = "$npm_version"
test "$npm_name" = "@kfind/kfind"
test "$npm_license" = "SEE LICENSE IN LICENSES.md"
test "$npm_bin" = "bin/kfind.js"

npm pack --ignore-scripts --dry-run --json "$package_dir" | node -e '
  const { createHash } = require("node:crypto");
  const fs = require("node:fs");
  const report = JSON.parse(fs.readFileSync(0, "utf8"))[0];
  const files = new Map(report.files.map((file) => [file.path, file.size]));
  const asset = "assets/morphology-component-compact.kfc";
  const component = fs.readFileSync(process.argv[2] + "/" + asset);
  const componentHash = fs.readFileSync(process.argv[3], "utf8").trim();
  if (files.get(asset) !== component.length ||
      createHash("sha256").update(component).digest("hex") !== componentHash) {
    throw new Error("missing or invalid " + asset);
  }
  const enriched = "assets/predicates.enriched.tsv";
  if (files.get(enriched) !== Number(process.argv[1])) {
    throw new Error("missing or invalid " + enriched);
  }
  for (const required of [
    "assets.d.ts",
    "assets.js",
    "bin/kfind.js",
    "node/kfind.js",
    "generated/kfind_bg.wasm",
    "node/package.json",
    "assets/MANIFEST.toml",
    "assets/full-pos.bin",
    "assets/full-pos.MANIFEST.toml",
    "assets/krdict.kfpf",
    "assets/LICENSES/KRDict-frames-NOTICE.md",
    "assets/LICENSES/mecab-ko-dic-COPYING",
    "assets/predicates.enriched.MANIFEST.toml",
    "assets/LICENSES/NIKL-derived-data-NOTICE.md",
    "LICENSES.md",
  ]) {
    if (!files.has(required)) {
      throw new Error("missing " + required);
    }
  }
  if (files.has("node/kfind_bg.wasm")) {
    throw new Error("package contains a second copy of its WASM module");
  }
  const executable = report.files.find((file) => file.path === "bin/kfind.js");
  if (executable.mode !== 0o755) {
    throw new Error("bin/kfind.js is not executable");
  }
' "$(wc -c < "$enriched_source")" "$package_dir" "$component_checksum"

grep -Fq "원자료 저작자·제공자는 국립국어원입니다." \
  "$package_dir/assets/LICENSES/NIKL-derived-data-NOTICE.md"
grep -Fq "CC BY-SA 2.0 KR" \
  "$package_dir/assets/LICENSES/NIKL-derived-data-NOTICE.md"

packed_consumer_dir="$(
  mktemp -d "${TMPDIR:-/tmp}/kfind-packed-consumer.XXXXXX"
)"

cleanup_packed_consumer() {
  if [[ -d "$packed_consumer_dir" ]]; then
    rm -rf -- "$packed_consumer_dir"
  fi
}
trap cleanup_packed_consumer EXIT

npm pack \
  --ignore-scripts \
  --pack-destination "$packed_consumer_dir" \
  "$package_dir" >/dev/null

shopt -s nullglob
packed_tarballs=("$packed_consumer_dir"/*.tgz)
test "${#packed_tarballs[@]}" -eq 1

mkdir "$packed_consumer_dir/consumer"
npm install \
  --ignore-scripts \
  --no-audit \
  --no-fund \
  --prefix "$packed_consumer_dir/consumer" \
  "${packed_tarballs[0]}" >/dev/null
cp "$repo_root/scripts/test-npm-assets.mjs" \
  "$packed_consumer_dir/consumer/test-npm-assets.mjs"
node "$packed_consumer_dir/consumer/test-npm-assets.mjs" "$enriched_source" "$component_checksum" "$full_pos_checksum"

# node:sqlite is available on the supported CI consumer (Node.js 24).
if node -e 'require("node:sqlite")' 2>/dev/null; then
  for file in sqlite-wasm.mjs sqlite-index.mjs search-page.mjs conformance.mjs smart-fixture.json; do
    cp "$repo_root/tools/retrieval-prototype/$file" "$packed_consumer_dir/consumer/"
  done
  node "$packed_consumer_dir/consumer/sqlite-wasm.mjs"
fi

cp -R "$repo_root/scripts/fixtures/npm-spa/." \
  "$packed_consumer_dir/consumer"
(
  cd "$packed_consumer_dir/consumer"
  npm install --ignore-scripts --no-audit --no-fund --no-save \
    vite@8.1.4 vite-plugin-wasm@3.6.0 typescript@6.0.3
  ./node_modules/.bin/tsc --strict --noEmit --target esnext \
    --module esnext --moduleResolution bundler --lib esnext,dom src/main.ts
  ./node_modules/.bin/vite build
)
node "$repo_root/scripts/test-npm-spa-assets.mjs" \
  "$packed_consumer_dir/consumer/dist" "$enriched_source" "$component_checksum" "$full_pos_checksum"
