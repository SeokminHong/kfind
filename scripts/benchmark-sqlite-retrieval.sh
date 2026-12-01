#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$repo_root"
. "$repo_root/scripts/lib/benchmark-guard.sh"
guard_benchmark_entrypoint "$repo_root" sqlite-retrieval "$0" "$@"

output=${1:-target/benchmark/sqlite-retrieval/$(git rev-parse --short=12 HEAD)}
mkdir -p "$output"
output=$(cd "$output" && pwd)
artifacts="$output/artifacts.jsonl"
cargo build -p kfind-sqlite --example compare --features bundled --release --locked --message-format=json > "$artifacts"
runner=$(jq -r 'select(.target.name == "compare" and .executable != null) | .executable' "$artifacts")

{
    git rev-parse HEAD
    git rev-parse origin/main
    uname -a
    rustc -Vv
    cargo -V
    shasum -a 256 "$runner" data/fixtures/morphology_cases.tsv
    if [[ -n ${KFIND_SQLITE_BENCH_COMPONENT:-} ]]; then
        shasum -a 256 "$KFIND_SQLITE_BENCH_COMPONENT"
    fi
} > "$output/environment.txt"

variants=(Direct Udf Trigram EncodedFts Postings Hybrid)
work=$(mktemp -d "${TMPDIR:-/tmp}/kfind-sqlite-retrieval.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
case $(uname -s) in
    Darwin) time_options=(-l) ;;
    Linux) time_options=(-v) ;;
    *) time_options=() ;;
esac
for rows in 512 4096; do
    for lines in 1 4; do
        for run in 0 1 2 3 4 5; do
            for i in 0 1 2 3 4 5; do
                variant=${variants[$(((i + run) % ${#variants[@]}))]}
                prefix="$output/$rows-$lines-$run-$variant"
                /usr/bin/time "${time_options[@]}" "$runner" "$variant" "$rows" "$lines" 9 "$work/measure.db" \
                    > "$prefix.jsonl" 2> "$prefix.time"
                rm -f "$work/measure.db"
            done
        done
    done
done
