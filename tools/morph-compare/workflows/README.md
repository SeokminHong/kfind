# 종합 검색 벤치마크

`run.py`는 설정마다 독립 프로세스를 실행해 UTF-8 byte 범위를
수집합니다. 실행기와 입력의 SHA-256, 버전, 질의 순서, 성공·실패,
각 질의의 단계 시간과 반환 범위는 `raw/*.json`에 보존합니다.
같은 설정과 실행 파일, 입력 및 환경으로 재실행하면 성공한 관측을 재사용합니다.
별도 출력 경로를 지정하면 새로 측정합니다.

## 실행

```sh
bash tools/morph-compare/workflows/setup.sh fixtures
bash tools/morph-compare/workflows/setup.sh python
bash tools/morph-compare/workflows/setup.sh garu
bash tools/morph-compare/workflows/setup.sh nori
bash tools/morph-compare/workflows/setup.sh komoran
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml
cargo build --locked --release --manifest-path tools/morph-compare/external/lindera-runner/Cargo.toml
scripts/build-full-pos.sh target/benchmark/full-pos
scripts/build-component-resource.sh target/benchmark/component
```

Frame Precision에 필요한 사전은 `scripts/build-predicate-frames.sh`로
생성합니다. 변수로 리소스를 전달하면 실행기가 현재 저장소 checksum과 검증합니다.
등록한 adapter 중 실패한 건은 원인을 보존하고 나머지를 계속 실행합니다.
실패한 실행이 있으면 최종 종료 코드는 1입니다.

```sh
p=target/benchmark
export KFIND_FULL_POS_LEXICON="$p/full-pos/lexicon.bin"
export KFIND_COMPONENT_RESOURCE="$p/component/morphology-component-compact.kfc"
# Frame Precision도 실행할 때 생성된 파일을 지정합니다.
# export KFIND_PREDICATE_FRAMES="$p/predicate-frames/krdict.kfpf"
scripts/benchmark-run.sh run --name search-workflows -- \
  "$p/venv/bin/python" tools/morph-compare/workflows/run.py \
  --output "$p/standard" --level standard --backend '*' \
  --native tools/morph-compare/runner/target/release/search-workload \
  --lindera tools/morph-compare/external/lindera-runner/target/release/lindera-benchmark-runner \
  --garu "$p/node/node_modules/garu-ko/dist/node.js" --nori "$p/nori" --komoran "$p/komoran" \
  --fixture canonical="$p/fixtures/canonical.jsonl" --fixture robust="$p/fixtures/robust.jsonl" \
  --corpus-source "$p/corpora/ko_kaist-ud-test.conllu" --corpus-source "$p/corpora/ko_ksl-ud-test.conllu"
python3 tools/morph-compare/workflows/compare.py "$p/standard/report.json" --csv "$p/standard/report.csv"
```

`--fixture query-matrix=PATH`로 고정 표제어·품사 조합을, `--intent PATH`로
문서의 주석된 전체 원문 범위를 실행합니다. `--corpus-source`는 고정
CoNLL-U의 문장 줄이나 UTF-8 텍스트 파일의 줄을 읽습니다. 크기는 바이트
예산이며 전체 줄을 보존합니다. 원본을 끝까지 읽어도 예산의 95%에
못 미치면 해당 크기를 `skipped_datasets`에 기록합니다. `--corpus-normalization`은
입력의 NFC·NFD 또는 교대 혼합을 선택합니다.

고정 Wikimedia 덤프의 실제 문서 규모를 만들 때는 다음 명령으로
ns=0의 redirect 아닌 문서를 덤프 순서로 추출합니다. 결과 JSONL에는
문서 title과 revision이 있으며 `--corpus-source`로 읽을 수 있습니다.

```sh
scripts/benchmark-run.sh run --name wiki-corpus -- \
  python3 tools/morph-compare/workflows/prepare_wiki.py \
  https://dumps.wikimedia.org/kowiki/20261201/kowiki-20261201-pages-articles.xml.bz2 \
  target/benchmark/wiki/kowiki-20261201.jsonl --bytes 1073741824
```

| 단계 | 크기 기본값 | 질의 순서 |
| --- | --- | --- |
| Quick | 1 KiB, 분리 문서 | 혼합 12회 |
| Standard | 1, 10, 100 KiB, 분리·연결 | 동일 및 혼합 각 100회 |
| Full | 1 KiB–1 GiB, 분리·연결 | 동일 및 혼합 각 1,000회 |
| Stress | 1, 10 MiB, 분리·연결 | 동일 및 혼합 각 100회, 결과가 많은 질의 포함 |

`--size`, `--repeat`, `--runs`, `--backend`로 조정할 수 있습니다.
Fixture는 품질 분모 전체를 한 번 평가합니다. 질의 순서에 다시 등장하는
matcher만 해제 시점까지 재사용합니다. 초기화·전처리·색인 구축은
질의 앞에 한 번, index reopen은 별도 단계에서 측정합니다.

## 비교 범위

| 그룹 | 검색 방식 | 결과 |
| --- | --- | --- |
| 원문 | Python bytes, 겹침을 허용한 리터럴 정규식, SQLite FTS5 trigram 후보 후 원문 확인 | 원래 검색 문자열의 byte 범위 |
| 분석 토큰 | Kiwi, MeCab-ko, Lindera, KOMORAN, Garu, kuromoji-ko의 기본 분석에서 명시된 표제어·coarse POS를 비교 | 분석기가 제공한 원문 범위에 복원한 byte 범위 |
| Kiwi 인덱스 | 같은 정규화 토큰을 메모리 posting 또는 SQLite B-tree에 저장하고 검색 | 분석 캐시 스캔과 같은 결과 |
| Lucene | 기본 Nori 분석기의 질의 토큰 합집합을 영구 posting에서 조회 | postings offset을 원문 byte 범위로 변환 |
| kfind | literal·inflection·derivation, smart·token·any, 명시 및 무품사, Robust와 Precision | 제품 API의 최종 범위 |

Nori 기본 설정은 품사 조건을 적용하지 않습니다. kfind는 별도 문서
색인 없이 사용자 질의가 만든 matcher를 적용합니다. 분석 토큰 경로는
표제어와 품사가 있는 질의를 그 자체로 검색 키에 매핑합니다.
단일 Smart atom을 요구하는 Precision API와 하나의 표제어·품사를
요구하는 분석기에는 복합 질의를 제공하지 않습니다. 제외한 질의 ID를
결과에 기록합니다.

구축 시간은 전체 warm 질의 시간과 더하지 않고 측정한 질의 수별
prefix에 한 번만 포함합니다. `compare.py`는 원문 검색과 trigram,
Kiwi 스캔과 두 인덱스의 반환 범위 동일성을 검사합니다. 같은
입력·환경·질의 순서의 report로 re-run 비교를 수행하며, 표본 사이 중첩을
고려해 중앙값 증감과 신뢰구간 분리를 함께 기록합니다.

`--kuromoji NODE_MODULES/kuromoji-ko/dist/index.js --backend kuromoji-scan`은
패키지에 포함된 사전을 사용합니다. MeCab 출력 형식을 공통 어댑터로 읽어
원문 범위와 품사를 대응하며, Node 초기화·원문 분석과 캐시된 토큰 검색의 시간을 각각 기록합니다.

`--hephaex CLI --hephaex-dictionary DIRECTORY --backend hephaex-scan`은 Rust
MeCab-ko의 JSON 토큰을 분석합니다. 분석기는 공백을 제거한 각 물리적 줄의 UTF-8
좌표를 반환합니다. 실행기는 해당 좌표를 원문에 투영한 뒤 분석기가 반환한 표제어와
품사로 검색합니다. 실행 파일과 사전 파일의 체크섬, 분석 프로세스와 전달 비용을 기록합니다.

`setup.sh legacy-python`은 이전 Kiwi와 모델을 별도 환경에 설치합니다.
이전 MeCab-ko wheel까지 같은 Python 3.12 조건에서 비교하려면
`scripts/refresh-morph-baselines.sh`로 기본 이미지를 준비한 뒤
`setup.sh legacy-container`를 전역 lock 아래 실행합니다.

## 배포 빌드와 브라우저

```sh
scripts/benchmark-run.sh run --name search-builds -- \
  python3 tools/morph-compare/workflows/build_profiles.py target/benchmark/builds
wasm-pack build crates/kfind-wasm --target web --out-dir ../../target/benchmark/wasm-web \
  --out-name kfind --release -- --locked --no-default-features
bash tools/morph-compare/workflows/setup.sh browser
scripts/benchmark-run.sh run --name browser-wasm -- \
  node tools/morph-compare/workflows/browser.mjs target/benchmark/node/node_modules/playwright \
  target/benchmark/wasm-web README.md target/benchmark/browser.json
```

`run.py --wasm PROFILE=target/benchmark/builds/wasm-PROFILE/kfind.js`는
대상 빌드에서 같은 Node 검색 경로를 실행합니다. 브라우저는 설치된 Chrome과
격리된 프로필에서 main thread·Worker를 각각 새 프로세스로 실행합니다.
브라우저 WebAssembly의 메모리는 linear memory 크기입니다. 네이티브나
Node의 process RSS와 단위나 의미를 섞지 않습니다.

macOS의 `profile_native.py`는 같은 원문과 질의로 표집 전후의 결과를
검증하고 `sample`의 CPU 스택에 phase별 원시 관측을 첨부합니다. 긴
워크로드의 hot path를 확인하는 별도 실행입니다.

SQLite 연결 수를 바꿀 때는 `kfind-sqlite`의 `scale` 예제를 bundled
Release로 빌드합니다. 위키백과 JSONL의 첫 64개 `text`를 한 줄당
JSON 문자열로 변환해 `scale build DB_PATH`의 stdin에 전달합니다.
`scale parallel DB_PATH WORKERS 8`에서 연결 1·2·4·8개를 측정하며
`KFIND_SCALE_MIXED=1`은 WAL writer가 붙는 실행입니다.

기존 [독립 형태 비교](../README.md), [SQLite 검색과 도구 계약](../../../docs/benchmarks/README.md)은
기존 fixture, 인덱스 의미와 전용 통계를 보존합니다.

## 보고서 생성

`publish.py`는 프로세스 관측을 gzip JSONL, 요약을 JSON·CSV, 차트를 SVG로 생성합니다.
다음 인자의 경로는 각 실행의 출력입니다. `--help`에서 프로파일, 이전 버전,
스트레스 규모, 새 main 비교와 기존 site의 원본 보고서도 지정할 수 있습니다.

```sh
p=target/benchmark
python3 -m venv "$p/plots"
"$p/plots/bin/python" -m pip install matplotlib==3.11.0
"$p/plots/bin/python" tools/morph-compare/workflows/publish.py "$p/public" \
  --quality "$p/quality-final/report.json" --corpus "$p/corpus-final/report.json" \
  --repeat "$p/repeat-final/report.json" --build "$p/builds/report.json" \
  --browser "$p/browser.json" --ripgrep "$p/ripgrep16/report.json"
```
