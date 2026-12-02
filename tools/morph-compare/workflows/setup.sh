#!/usr/bin/env bash
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)
suite="$repo/tools/morph-compare/workflows"
dest=${2:-"$repo/target/benchmark"}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)

case "${1:-}" in
  python)
    python3 -m venv "$dest/venv"
    "$dest/venv/bin/python" -m pip install --no-deps \
      'kiwipiepy_model==0.25.0' 'mecab-ko-dic==1.0.0'
    "$dest/venv/bin/python" -m pip install --only-binary=:all: \
      'kiwipiepy==0.25.1' 'mecab-ko==1.0.3' \
      'numpy==2.5.5' 'tqdm==4.70.1' 'PyKomoran==0.1.6' 'py4j==0.10.9.2'
    ;;
  legacy-python)
    python3 -m venv "$dest/legacy-venv"
    "$dest/legacy-venv/bin/python" -m pip install --no-deps \
      'kiwipiepy_model==0.23.0' 'mecab-ko-dic==1.0.0'
    "$dest/legacy-venv/bin/python" -m pip install --only-binary=:all: \
      'kiwipiepy==0.23.2' \
      'numpy==2.5.5' 'tqdm==4.70.1'
    ;;
  legacy-container)
    mkdir -p "$dest/container-legacy"
    docker build -f "$repo/tools/morph-compare/external/Dockerfile" \
      --build-arg KIWIPIEPY_VERSION=0.23.2 --build-arg KIWIPIEPY_MODEL_VERSION=0.23.0 \
      --build-arg MECAB_KO_VERSION=1.0.2 --tag kfind-morph-baseline-legacy:local "$repo"
    docker run --rm --network none --user "$(id -u):$(id -g)" \
      --volume "$dest/container-legacy:/snapshot" kfind-morph-baseline-legacy:local \
      --backends kiwi,mecab-ko --output /snapshot/baselines.json
    ;;
  garu)
    npm install --prefix "$dest/node" --save-exact garu-ko@0.15.3
    ;;
  browser)
    npm install --prefix "$dest/node" --save-exact playwright@1.65.2
    ;;
  nori)
    mkdir -p "$dest/nori"
    while read -r hash artifact; do
      url="https://repo.maven.apache.org/maven2/org/apache/lucene/$artifact/10.6.0/$artifact-10.6.0.jar"
      curl -fsSL --retry 2 -o "$dest/nori/$artifact-10.6.0.jar" "$url"
      (cd "$dest/nori" && printf '%s  %s-10.6.0.jar\n' "$hash" "$artifact" | shasum -a 256 -c)
    done < "$suite/nori.sha256"
    javac -cp "$dest/nori/*" -d "$dest/nori" "$suite/NoriSearch.java"
    ;;
  komoran)
    mkdir -p "$dest/komoran"
    jar=$("$dest/venv/bin/python" -c 'from importlib.metadata import distribution; print(distribution("PyKomoran").locate_file("PyKomoran/libs/KOMORAN-3.3.9.jar"))')
    cp "$jar" "$dest/komoran/komoran.jar"
    (cd "$dest/komoran" && printf '%s  %s\n' \
      ae7301005652ea50126ad1b35ee1b0e1d820b315a469b59fa7603911c3f02a41 komoran.jar | shasum -a 256 -c)
    javac -cp "$dest/komoran/komoran.jar" -d "$dest/komoran" \
      "$repo/tools/morph-compare/external/KomoranRunner.java"
    ;;
  fixtures)
    morph="$repo/tools/morph-compare"
    mkdir -p "$dest/fixtures"
    python3 "$morph/python/fetch_sources.py" --manifest "$morph/sources.json" --output "$dest/corpora"
    python3 "$morph/python/dataset.py" --manifest "$morph/sources.json" --sources "$dest/corpora" \
      --output "$dest/fixtures/canonical.jsonl" --metadata "$dest/fixtures/canonical-metadata.json" --split test
    python3 "$morph/python/apply_fixture_contract.py" --cases "$dest/fixtures/canonical.jsonl" \
      --metadata "$dest/fixtures/canonical-metadata.json" --reviews "$morph/quality-contract-reviews.tsv"
    python3 "$morph/python/robustness_dataset.py" --manifest "$morph/sources.json" --sources "$dest/corpora" \
      --output "$dest/fixtures/robust.jsonl" --metadata "$dest/fixtures/robust-metadata.json" --query-mode explicit-pos
    python3 "$morph/python/query_matrix.py" --manifest "$morph/sources.json" --sources "$dest/corpora" \
      --canonical-cases "$dest/fixtures/canonical.jsonl" --output "$dest/fixtures/query-matrix.jsonl" \
      --metadata "$dest/fixtures/query-matrix-metadata.json" --contract-reviews "$morph/query-matrix-contract-reviews.tsv" \
      --split test --query-mode explicit-pos
    ;;
  *)
    printf 'usage: %s {python|legacy-python|legacy-container|garu|browser|nori|komoran|fixtures} [destination]\n' "$0" >&2
    exit 2
    ;;
esac
