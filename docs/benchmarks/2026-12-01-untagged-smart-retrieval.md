# 검색창용 Untagged Smart 품질과 후보 조회

2026-12-01에 macOS 26.6.2 arm64, Apple M1 Max, Rust 1.97.0 release,
bundled SQLite 3.54.1, Node.js 26.11.1, PostgreSQL 17.6에서 측정했습니다.
기준 `0eeb4d93`과 SQLite 측정 도구 `dc9ca065`, WASM 빌드 `20d3cd58`의
형태 matcher 및 SQLite planner 소스는 같습니다. DB 비교 기준선은 동일 바이너리의
직접 Scan입니다. 기존 Tagged Any 결과는
[별도 규모 실험](2026-12-01-sqlite-retrieval-scale.md)에 있습니다.

## 리소스 프로파일과 직접 검색 품질

UD Korean-Kaist r2.18 test의 기존 무품사 fixture 1,000건을 사용했습니다.
양성 500건과 hard negative 500건이며 seed는 `kfind-morph-benchmark-v1`,
JSONL SHA-256은 `2b7001950decb247ec696927fd6ad2d9e57fe495a1973c5f3550404b2713fba9`입니다.
두 프로파일 모두 Smart와 component를 사용했습니다. Full POS 행에는 enriched
predicate도 포함됩니다. 동일 문장 안의 목표 표제어·span을 판단하는 이 평가에는
구 검색이나 실제 사용자 질의 빈도가 반영되지 않습니다.

| 프로파일 | 집계 | TP | FP | TN | FN | Precision | Recall | F1 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Embedded + component | Raw | 355 | 2 | 498 | 145 | 99.44% | 71.00% | 82.85% |
| Embedded + component | Contract adjusted | 355 | 2 | 498 | 145 | 99.44% | 71.00% | 82.85% |
| Full POS + enriched + component | Raw | 495 | 2 | 498 | 5 | 99.60% | 99.00% | 99.30% |
| Full POS + enriched + component | Contract adjusted | 495 | 2 | 498 | 5 | 99.60% | 99.00% | 99.30% |

계약 review는 두 프로파일 모두 0건입니다. 질의 결과는 워밍업을 제외한 새
process 5회에서 동일했습니다. 아래 값은 중앙값 [최솟값, 최댓값]입니다.

| 프로파일 | 초기화 ms | Cases/s | p95 ms | Peak RSS MiB |
| --- | ---: | ---: | ---: | ---: |
| Embedded + component | 37.58 [37.23, 38.05] | 72,248 [71,750, 73,992] | 0.0378 [0.0371, 0.0390] | 47.09 [47.06, 47.22] |
| Full POS + enriched + component | 63.81 [63.53, 64.27] | 24,783 [24,100, 26,261] | 0.1042 [0.0978, 0.1057] | 65.45 [65.33, 65.48] |

검색 없이 초기화한 별도 process 5회 중앙값은 embedded 3.53 ms/6.30 MiB,
embedded + component 19.73 ms/42.11 MiB, full POS + enriched 27.94 ms/24.03 MiB,
full POS + enriched + component 43.95 ms/59.80 MiB였습니다. 초기화에는
파일 읽기와 단독 resource 검증이 포함됩니다. 품질 runner의 초기화에는 fixture용
resource fingerprint 계산도 들어갑니다. 파일 크기와 SHA-256은 다음과 같습니다.

| 파일 | Byte | SHA-256 |
| --- | ---: | --- |
| Full POS | 4,374,674 | `83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0` |
| Enriched TSV | 43,418 | `67e99dc49c8d74d7584b370d1ca26e2e07e30ad5dce9391a7615734fadcc668e` |
| Component | 37,321,433 | `272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01` |

별도 tarball 소비자에서 component 없이 full POS와 enriched만 전달한
`권한 확인하다`는 필요한 리소스를 명시한 컴파일 오류를 반환했습니다.
사용자 사전과 enriched 단독의 품질 효과는 이 프로파일 비교에서 분리하지 않았습니다.

## SQLite 검색

[Kubernetes 한국어 문서 기반 corpus](2026-12-01-sqlite-retrieval-scale.md#corpus와-실행)의
1만·10만 행 문단 DB를 재사용했습니다. 원문은 각각 5,657,442와 55,714,498
byte입니다. 기술 문서의 명사·구·활용 질의와 영문 혼합 질의를 사용했습니다.
대표 질의의 실사용 분포를 추정할 검색 로그는 없습니다. 모든 실행의 문서,
원문·atom span, route 및 provenance가 Scan과 같았으며 양쪽 경로 모두 구조 검증
불완전이 0건이었습니다. 첫 반복을 제외한 5회 중앙값과 관측 최댓값을 비교했습니다.

| 질의 | Plan 노드/Contains | 1만 Indexed/Scan p50 ms | 10만 후보/결과 | 10만 후보 원문 byte | 10만 Indexed/Scan p50 ms | 10만 Indexed/Scan 최대 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 쿠버네티스 | 1/1 | 21.62 / 29.47 | 23,073 / 23,051 | 14,740,540 | 225.34 / 301.10 | 237.89 / 316.68 |
| 컨테이너 이미지 | 3/2 | 8.06 / 51.14 | 2,280 / 1,606 | 2,250,572 | 78.82 / 511.80 | 82.96 / 521.89 |
| 사용하다 | 54/53 | 68.44 / 81.96 | 31,249 / 31,209 | 19,399,090 | 702.25 / 833.64 | 719.23 / 876.19 |
| 만들다 | 151/150 | 7.19 / 32.52 | 2,881 / 2,872 | 2,479,200 | 63.96 / 327.54 | 64.25 / 334.13 |
| 리소스 관리 | 3/2 | 7.14 / 49.92 | 2,259 / 553 | 2,522,561 | 73.28 / 507.47 | 76.24 / 529.43 |
| 권한 확인하다 | 56/54 | 2.03 / 45.27 | 346 / 98 | 735,641 | 17.62 / 444.99 | 17.95 / 462.33 |
| API 서버 | 3/2 | 6.29 / 31.79 | 4,018 / 3,665 | 3,348,700 | 67.08 / 320.48 | 68.88 / 328.88 |
| 프로비저닝 | 1/1 | 2.62 / 13.77 | 2,070 / 1,629 | 1,670,660 | 22.99 / 136.70 | 23.48 / 146.98 |

10만 행 Indexed의 질의별 단계 중앙값 범위는 컴파일 0.026–0.159 ms,
후보 계획 0.002–0.035 ms, SQLite 계획 0.003–0.039 ms, SQL prepare 및 bind
0.036–0.041 ms, SQLite step 1.496–32.005 ms, row column access
1.086–32.341 ms, Smart 검증 14.891–633.907 ms, 수집 0.008–0.653 ms였습니다.
SQLite step에는 FTS 실행, table lookup과 결과 행 준비가 함께 들어갑니다.
공개 계획의 Contains 수는 matcher가 실행하는 내부 앵커 전체 수와 다를 수
있습니다. Peak RSS는 1만 행에서 68.48 MiB, 10만 행에서 102.53 MiB였고
두 경로의 동등성 대조를 위해 일치 결과를 메모리에 보존하는 비용을 포함합니다.
첫 `쿠버네티스` Indexed는 1만 행 27.30 ms, 10만 행 224.31 ms였습니다.
OS page cache를 비우지 않아 실제 disk cold-cache 비용은 알 수 없습니다.

1만 행 읽기 전용 동시 검색에서 Engine과 컴파일한 matcher를 공유하고 worker마다
연결 하나로 같은 8질의를 두 번 실행했습니다. 새 process 1회 워밍업 뒤 5회 중앙값입니다.

| 연결 | Indexed 질의/s | Scan 질의/s | Process peak RSS MiB |
| ---: | ---: | ---: | ---: |
| 1 | 64.99 | 24.62 | 67.06 |
| 2 | 111.07 | 44.06 | 69.86 |
| 4 | 176.58 | 76.98 | 76.05 |
| 8 | 306.76 | 135.79 | 88.13 |

처리량은 이 범위에서 증가했고 연결당 처리량은 낮아졌습니다. 다른 종류의 corpus,
write contention 및 제한된 tenant scope는 별도 측정이 필요합니다. Smart 검증 비용과
후보 비율이 질의에 따라 달라 기존 Indexed/Scan 선택을 유지합니다.

## PostgreSQL 루프백 조회

같은 원본으로 생성한 1,000행 문단 JSONL
(`5cc5e59757c93e5954987f4ba90b7e378f4fd8f2bcc0a75fb5ff3bfd89e3745c`)을
사용했습니다. 6개 질의와 네 전략에서 동일 WASM matcher의 직접 결과를 모두
보존했습니다. TCP loopback의 psql을 유지하고 fresh process 1회 워밍업 후
5회 중앙값을 집계했습니다. ID와 원문 byte는 psql text payload만 세며
DB 프로토콜 헤더, 요청 body와 실제 WAN RTT는 포함하지 않습니다.

| 질의 | Independent/16개/단일/Boolean 요청 수 | 후보 조회 중앙값 ms | 단일/Boolean ID byte | 원문 batch 수 / 원문 byte | 단일/Boolean 원문 조회 ms | 단일/Boolean Smart 검증 ms |
| --- | --- | --- | --- | --- | --- | --- |
| 쿠버네티스 | 1/1/1/1 | 2.51/1.97/1.86/2.18 | 1,488/984 | 1 / 151,268 | 2.14/2.25 | 5.88/5.25 |
| 컨테이너 이미지 | 2/1/1/1 | 3.90/3.02/2.92/2.54 | 1,176/61 | 1 / 13,344 | 0.60/0.57 | 1.17/1.14 |
| 사용하다 | 53/4/1/1 | 84.98/61.29/59.94/311.41 | 4,188/1,153 | 2 / 182,103 | 2.46/2.69 | 10.47/10.67 |
| 권한 확인하다 | 54/4/1/1 | 71.13/52.59/51.39/25.36 | 1,321/4 | 1 / 722 | 0.36/0.36 | 0.05/0.05 |
| API 서버 | 2/1/1/1 | 2.91/2.41/2.57/1.99 | 1,299/131 | 1 / 18,511 | 0.62/0.53 | 0.86/0.77 |
| 프로비저닝 | 1/1/1/1 | 1.48/1.42/1.33/1.67 | 53/35 | 1 / 6,215 | 0.40/0.39 | 0.18/0.17 |

단일 요청의 `사용하다`는 Boolean보다 ID를 많이 보냈지만 더 빨랐습니다.
`권한 확인하다`에서는 Boolean이 ID 전송과 시간을 모두 줄였습니다.
모든 전략의 최종 후보 원문은 같았습니다. 예를 들어 `사용하다`의 원문 182,103
byte는 psql에서 hex와 ID 구분자를 포함해 365,657 byte로 전달됐습니다.

## 재현

`KFIND_FULL_POS_LEXICON`, `KFIND_ENRICHED_PREDICATES`,
`KFIND_COMPONENT_RESOURCE`는 위 resource 파일의 절대 경로입니다.
`korean_docs`와 `db`는 기존 규모 실험의 원본과 DB이며, SQLite 파일 SHA-256은
1만 행 `f0b6a1ef29d1dc3cc14685c2188df249a6babf228e2a6cfdea562853b88f84b0`,
10만 행 `8e62151021df1034f26b571be8a0e85f3395718307311f92615f496e8b52865b`입니다.

```sh
cargo build --locked --release -p kfind-sqlite --features bundled --example smart_scale
/usr/bin/time -l target/release/examples/smart_scale "$db" \
  "$KFIND_FULL_POS_LEXICON" "$KFIND_ENRICHED_PREDICATES" "$KFIND_COMPONENT_RESOURCE" 6
# 동시 읽기에서는 위 명령의 6을 2로 바꾸고 worker 수 1, 2, 4, 8을 인자로 추가합니다.
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml --target-dir target
cd tools/morph-compare
python3 python/fetch_sources.py --manifest sources.json --output "$sources"
python3 python/dataset.py --manifest sources.json --sources "$sources" --output "$fixture" \
  --metadata "$metadata" --split test --query-mode untagged
/usr/bin/time -l ../../target/release/morph-benchmark-runner untagged "$profile" smart "$fixture" "$report"
/usr/bin/time -l ../../target/release/morph-benchmark-runner startup "$startup_profile" "$report"
cd ../..
node tools/retrieval-prototype/corpus.mjs "$korean_docs" 1000 medium > "$pg_corpus"
PGHOST=127.0.0.1 PGPORT="$port" node tools/retrieval-prototype/postgres-batch.mjs \
  packages/kfind/node/kfind.js "$psql" < "$pg_corpus"
```

품질 프로파일은 `embedded`, `full-pos`이고 초기화에는 `embedded-component`와
`full-pos-component`를 추가합니다. 품질 집계는 기존 `benchmark.py`의
`evaluate_kfind`, `quality_metrics` 및 `contract_quality_metrics`를 사용합니다.
