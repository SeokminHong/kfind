#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"
out="${1:-$repo_root/target/contextual-package}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
core="$repo_root/packages/kfind"
contextual="$repo_root/packages/contextual"
frames="${KFIND_PREDICATE_FRAMES:-$repo_root/data/frames/krdict.kfpf}"
notice="$repo_root/data/frames/NOTICE.md"
checksum="$repo_root/data/generated/predicate-frames.sha256"
source "$repo_root/scripts/lib/full-pos-source.sh"
test -f "$core/assets/morphology-component-compact.kfc"
test "$(sha256_file "$frames")" = "$(<"$checksum")"
grep -Fq "CC BY-SA 2.0 KR" "$notice"
"$repo_root/scripts/build-contextual-package.sh"

pack() {
  local package=$1
  local report=$2
  npm pack --ignore-scripts --json --pack-destination "$out" "$package" > "$report"
  printf '%s/%s\n' "$out" "$(jq -er '.[0].filename' "$report")"
}
core_tgz="$(pack "$core" "$out/core-pack.json")"
contextual_tgz="$(pack "$contextual" "$out/contextual-pack.json")"
if ! jq -e '.[0].files | map(.path) |
  all(.[]; startswith("contextual/") | not) and
  (map(select(endswith(".kfpf"))) == ["assets/krdict.kfpf"])' \
  "$out/core-pack.json" >/dev/null; then
  echo "Core must ship its predicate frames asset and exclude Contextual bindings" >&2
  exit 1
fi
if ! jq -e '.[0].files | all(.[]; .path | startswith("assets/") or endswith(".kfpf") | not)' \
  "$out/contextual-pack.json" >/dev/null; then
  echo "Contextual must exclude bundled resource assets" >&2
  exit 1
fi

install_consumer() {
  local consumer=$1
  shift
  mkdir -p "$out/$consumer"
  npm install --prefix "$out/$consumer" --ignore-scripts --package-lock=false \
    --no-audit --no-fund "$@"
  install -m 0644 "$repo_root/scripts/test-contextual-package.mjs" "$out/$consumer/test.mjs"
}
install_consumer core "$core_tgz"
install_consumer contextual "$contextual_tgz"
install_consumer both "$core_tgz" "$contextual_tgz"
install -m 0644 "$repo_root/scripts/fixtures/npm-contextual/ownership.ts" "$out/both/ownership.ts"

component="$core/assets/morphology-component-compact.kfc"
node "$out/core/test.mjs" core "$component" "$frames"
node "$out/contextual/test.mjs" contextual "$component" "$frames"
node "$out/both/test.mjs" both "$component" "$frames" \
  "$out/contextual/node_modules/@kfind/contextual/node.cjs"

cp -R "$repo_root/scripts/fixtures/npm-contextual/." "$out/contextual/"
install -m 0644 "$repo_root/scripts/fixtures/npm-spa/vite.config.mjs" "$out/contextual/vite.config.mjs"
mkdir -p "$out/contextual/public/resources"
install -m 0644 "$component" "$out/contextual/public/resources/component.kfc"
install -m 0644 "$frames" "$out/contextual/public/resources/krdict.kfpf"
install -m 0644 "$notice" "$out/contextual/public/resources/NOTICE.md"
(
  cd "$out/contextual"
  npm install --ignore-scripts --no-audit --no-fund --no-save \
    vite@8.1.4 vite-plugin-wasm@3.6.0 typescript@6.0.3
  ./node_modules/.bin/tsc --strict --noEmit --target esnext \
    --module esnext --moduleResolution bundler --lib esnext,dom src/main.ts
  ./node_modules/.bin/tsc --strict --noEmit --target esnext \
    --module esnext --moduleResolution bundler --lib esnext,dom ../both/ownership.ts
  ./node_modules/.bin/vite build
  ./node_modules/.bin/vite build --ssr src/ssr.ts --outDir dist-ssr
  node dist-ssr/ssr.mjs
)
test "$(sha256_file "$out/contextual/dist/resources/krdict.kfpf")" = "$(<"$checksum")"
