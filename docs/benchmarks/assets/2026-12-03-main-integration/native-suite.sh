#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 7 ]]; then
  printf 'usage: bash native-suite.sh REVISION RESOURCE_DIR FIXTURE_DIR PYTHON GARU_NODE_MODULE KOMORAN_DIR LINDERA_BINARY\n' >&2
  exit 2
fi
revision=$1
resources=$2
fixtures=$3
runner=tools/morph-compare/runner/target/release/search-workload
workflow=tools/morph-compare/workflows/run.py
run_python=$4
garu=$5
komoran=$6
lindera=$7
output=${KFIND_INTEGRATION_OUTPUT:-target/main-integration}

export KFIND_BENCH_PRODUCT_REVISION="$revision"
export KFIND_FULL_POS_LEXICON="$resources/lexicon.bin"
export KFIND_COMPONENT_RESOURCE="$resources/morphology-component-compact.kfc"
export KFIND_ENRICHED_PREDICATES="$resources/predicates.enriched.tsv"
export KFIND_PREDICATE_FRAMES="$resources/krdict.kfpf"

cargo build --release --locked --manifest-path tools/morph-compare/runner/Cargo.toml --bin search-workload

scripts/benchmark-run.sh run --name kfind-20-quality -- "$run_python" "$workflow" \
  --output "$output/fixtures" --native "$runner" --python "$run_python" --garu "$garu" --komoran "$komoran" --lindera "$lindera" \
  --backend 'native-*' --backend literal-scan --backend kiwi-scan --backend mecab-ko-scan \
  --backend garu-scan --backend komoran-scan --backend lindera-scan \
  --fixture "canonical=$fixtures/canonical.jsonl" --fixture "query-matrix=$fixtures/query-matrix.jsonl" \
  --fixture "robust=$fixtures/robust.jsonl" --intent tools/morph-compare/real_corpus/intent-tasks.tsv \
  --runs 5

measure_corpus() {
  local size=$1
  local repeat=$2
  scripts/benchmark-run.sh run --name "kfind-20-latency-$size" -- "$run_python" "$workflow" \
    --output "$output/corpus-$size" --native "$runner" --python "$run_python" --garu "$garu" --komoran "$komoran" --lindera "$lindera" \
    --backend native-inflection-smart --backend native-smart-untagged --backend native-exploratory \
    --backend native-frame --backend native-frame-fuzzy --backend native-literal \
    --backend kiwi-scan --backend mecab-ko-scan --backend garu-scan --backend komoran-scan --backend lindera-scan \
    --corpus-source "$fixtures/../corpora/ko_kaist-ud-test.conllu" \
    --corpus-source "$fixtures/../corpora/ko_ksl-ud-test.conllu" --corpus-normalization mixed \
    --level standard --size "$size" --runs 5 --repeat "$repeat"
}

measure_corpus 1024 1200
measure_corpus 102400 100
