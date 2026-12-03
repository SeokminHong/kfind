# 검색 엔진 통합 감사

기준은 `18e71e6b24c993cd2f627b5d1e4ce2627e07eeca`입니다. 이 기준에는 공통
Rust 검색 API, 진행 상태, 선택적 복구 상세, 독립 Markdown 배치와 원문 복합
질의의 조기 종료가 포함돼 있습니다. 아래 비교는 그 위에 추가한 검색 정책,
입력 탐색, JavaScript 자원 준비와 배포 변경을 함께 평가합니다.
검증 빌드의 제품 소스는 `a0527ea774e1cf3e6c5ab1ddcfa8402b3a5a6991`입니다.
Native runner에는 진행 사유를 기록하는 평가 출력도 적용했습니다.

## 검색 계약

검색 정책은 형태 후보와 필요한 자료를 질의 준비에서 결정합니다. 필수 문맥
검증이 검색 위치와 검증 상태를 결정하고, 상세 출력은 선택된 결과에 근거를
붙입니다. 같은 원문 범위에서는 표준 결과, 더 구체적인 조각 좌표와 안정적인
순서로 대표를 고릅니다. 일반 출력은 위치를 한 번 반환하고 상세 출력은 같은
위치의 추가 분석과 완료된 대안 경로를 포함합니다. 각기 다른 covering span은
유지합니다.

파일과 stdin에서 Auto는 독립 처리가 확인된 접두 구간부터 결과를 전달합니다.
Raw의 줄 스트리밍과 Auto·Text·Comments의 원문 좌표 투영은 같은 질의 계획을
사용합니다. Raw 상세 출력에도 대안 질의 경로가 포함됩니다. 단일 고급 검색의
줄 경계가 확인되면 복합 질의와 같은 구간 순회를 사용하고, 반복 atom은 검증된
후보 자료를 공유합니다.

[플랫폼 대조 도구](assets/2026-12-03-main-integration/platform-workloads.mjs)는
UTF-8·UTF-16, NFC·NFD, 원문과 불연속 표현 좌표, 단일·복합·반복·대안 질의,
Fuzzy·Precise, 자료 캐시의 로딩 순서, 상세 설정, 첫 결과·제한·전체·순회에서
일치 범위와 진행 상태를 비교합니다. Native CLI에서는 JSONL의 행 상대 좌표를
절대 UTF-8 좌표로 환산합니다. Native CLI, Node.js, Chrome에서 13개 사례의
근거를 대조했습니다. Chrome과 Node.js는 1,048,506바이트에서 14,169개 범위의
같은 해시를 냈습니다. 이 작업의 끝에 두 WASM 인스턴스가 보유한 선형 메모리는
각각 160 MiB였습니다.

## 고정 품질 평가

기존 Canonical, Query Matrix, Robust, User Intent의 질의별 반환 해시는 두
빌드에서 같았습니다. 각 칸은 TP/FP/TN/FN과 정밀도·재현율·F1(%)입니다. Canonical과
Query Matrix의 판정 단위는 질의·문서 쌍입니다. 정확 범위의 비교는 반환 해시와
아래 독립 평가로 확인했습니다.

| 평가 | 정책 | Raw | Contract-adjusted | 리뷰 | 검증 완료 |
| --- | --- | --- | --- | ---: | ---: |
| Canonical | Smart | 496/0/500/4 · 100.00/99.20/99.60 | 494/0/501/3 · 100.00/99.40/99.70 | 3 | 1,000/1,000 |
| Canonical | Fuzzy+Precise | 497/1/499/3 · 99.80/99.40/99.60 | 495/1/500/2 · 99.80/99.60/99.70 | 3 | 974/1,000 |
| Query Matrix | Smart | 1,290/3/1,299/12 · 99.77/99.08/99.42 | 1,288/2/1,302/8 · 99.84/99.38/99.61 | 25 | 2,604/2,604 |
| Query Matrix | Fuzzy+Precise | 1,291/5/1,297/11 · 99.61/99.16/99.38 | 1,289/4/1,300/7 · 99.69/99.46/99.58 | 25 | 2,534/2,604 |
| Robust | Smart | 199/0/250/51 · 100.00/79.60/88.64 | 199/0/250/51 · 100.00/79.60/88.64 | 0 | 500/500 |
| Robust | Fuzzy+Precise | 212/1/249/38 · 99.53/84.80/91.58 | 212/1/249/38 · 99.53/84.80/91.58 | 0 | 485/500 |
| User Intent | Smart | 29/2/1/0 · 93.55/100.00/96.67 | 29/2/1/0 · 93.55/100.00/96.67 | 0 | 32/32 |
| User Intent | Fuzzy+Precise | 29/2/1/0 · 93.55/100.00/96.67 | 29/2/1/0 · 93.55/100.00/96.67 | 0 | 32/32 |

리뷰 0건인 행은 두 지표가 같습니다. Canonical의 미완료 26건은 두 빌드에서
같았습니다. 동일 입력을 Node.js에서 다시 실행하면 26건 모두 Precise 단독에서
`verification-limit`이고 Fuzzy 단독에서는 완료로 나옵니다. 미완료 26건에서
상세 설정에 따른 검증 상태 차이는 0건입니다. 검색 상태에는 문맥 창 또는
격자 노드의 한도 도달이 같은 사유로 기록됩니다. Native의 정책 판정 직전에
사유를 기록한 별도 진단 빌드에서 이 26개 질의의 후보 28개는 모두 정규화 문맥 창
64 Unicode scalar 한도에 도달했습니다. [개별 후보의 사유](assets/2026-12-04-search-integration/native-limit-causes.json)

## 독립 품질 평가

[자연 Git 교정 평가](2026-12-04-natural-git-evaluation.md)는 MDN, React, Kubernetes의
한국어 기술 문서 7개와 실제 코드 주석 파일 1개를 교정 전후 버전으로 고정했습니다.
세 정책에서 22개씩 총 66개 문서·질의 쌍의 전체 범위 배열이 기준과 같습니다.
교정문은 세 정책 모두 31/31개 범위를 찾았습니다. 교정 전 Smart는 24/31,
Fuzzy와 Fuzzy+Precise는 각각 28/31로 FN 7개 중 4개를 복구했고 새 반환 정밀도는
4/4입니다. 새 FN과 FP는 각각 0개이고, 교정 표적은 5/8(62.50%), 유형별 macro는
65.00%입니다. 검증 완료는 66/66입니다. 원문의 교정 결과에서 오류 유형을 분류했습니다.

[독립 두벌식 평가](2026-12-03-dubeolsik-key-recovery.md)의 2,610개 정확 범위에서는
Fuzzy+Precise가 2,187개를 찾았습니다(83.79%, 유형별 macro 72.93%). Smart의 FN
2,595개 가운데 2,172개를 복구했습니다. 이 양성 표본의 정확 범위
TP/FP/TN/FN은 2,187/488/0/423, 정밀도·재현율·F1은 81.76/83.79/82.76%입니다.
유형별 macro 정밀도·재현율·F1은 82.72/72.93/76.68%입니다. 계약 보정은 0건입니다.
FP 486개는 Smart에서도 관찰한 부분 범위입니다. 새 FP는 2개이고, 새 FN은
0개입니다. 키 순서 교환은 24/54, 키 누락은 53/76입니다. 이 표본의 기준과
통합 빌드에서 반환과 검증 상태는 같습니다.

## Native 실행 비용

macOS 26.6.2, Apple M1 Max, Rust 1.97.0에서 동일한 Canonical 1,000개 입력과
자원을 사용했습니다. 기준과 후보를 교대로 fresh process에서 실행해 1회 예열한
뒤 5회 측정했습니다. 각 실행의 입력별 p50·p95·p99에서 실행 간 중앙값을 취했습니다.
아래 시간은 µs이며 RSS는 프로세스 최대값의 중앙값을 MiB로 표시합니다.

| 정책 | 준비된 검색 p50 / p95 / p99 | 일회성 p95 / p99 | 최대 RSS |
| --- | --- | --- | --- |
| Smart | 3.125 / 26.209 / 38.959 → 3.250 / 26.334 / 40.417 | 139.500 / 284.709 → 139.666 / 284.792 | 101.58 → 101.72 |
| Fuzzy+Precise | 13.292 / 103.083 / 1,832.375 → 12.625 / 85.417 / 141.916 | 927.375 / 4,318.375 → 931.125 / 2,220.750 | 387.00 → 383.59 |

![Canonical 준비된 Native 검색의 p95와 p99](assets/2026-12-04-search-integration/prepared-latency.svg)

[앵커 프로파일](2026-12-04-anchor-promotion.md)은 짧은 입력에서 검색 비용을
지배하던 자동자 생성을 확인했습니다. 입력 길이와 재사용이 큰 경로에서 자동자를
준비하도록 조건을 조정했습니다. [Auto 파일 스트리밍](2026-12-04-auto-file-streaming.md)의
16.2 MB 원문 중간 첫 결과는 파일 143.32→107.92 ms, stdin 140.57→104.71 ms였습니다.
같은 단위 변경에서 일반 텍스트 전체 개수 검색은 12.9% 느려졌고, 4개 파일 병렬
검색 최대 RSS는 174.84→65.44 MiB였습니다.

| 최악 입력의 메모리 확인 | 단위와 결과 |
| --- | --- |
| 분산 참조 Markdown 10.96 MB | 382.88→83.67 MiB, 205,000개 동일 범위 |
| 연속 블록 주석 10.56 MB | 112.59→82.53 MiB, 220,000개 동일 범위 |
| 8.2 MB 단일 행 파일 네 개 | 1,411.13→552.48 MiB, 각 파일의 원문 일치 유지 |
| 배치 불가 복합 마크업 6.54 MB | 원문 일치 1개 유지, 표현 일치 46,000개 생략, `presentation-limit` |

마지막 행에서는 완전한 표현 검색과 원문만 반환한 제한 검색의 결과 수가 다릅니다.
4 MiB는 Auto의 독립 분할을 증명하지 못한 Markdown 파서 호출 입력에 적용합니다.
디코딩 원문, 일부 구조의 정의 테이블, 반환된 모든 결과를 보존하는 소비자의 메모리는
입력·출력량에 따라 커집니다. 명시적 Text는 표현 전체를 요청합니다. 닫히지 않은 HTML
구간이나 문서 전역 파싱이 필요한 표현은 Raw의 줄 단위 지연 및 RSS와 다른 비용을 갖습니다.
[분산 참조](2026-12-04-distributed-markdown-references.md),
[블록 주석](2026-12-04-block-comment-memory.md),
[표현 처리 예산](2026-12-04-presentation-budget.md)

## Browser와 Node.js

Browser는 엔진 생성과 Literal의 형태 자료 다운로드를 0바이트로 줄였습니다.
첫 Exact와 Fuzzy+Precise의 질의 준비 시 각각 자료를 받으며, 이후 같은 자료의
요청과 검증은 공유됩니다. 동기 prepared search는 준비된 자료를 사용합니다.
Chrome 158.0.8127.89, 1280×720, DPR 1에서 브라우저 캐시가 비어 있는 세션으로
5쌍을 실행했습니다. 아래 시간은 각 관측의 중앙값입니다.

| 항목 | 기준 | 통합 빌드 |
| --- | ---: | ---: |
| Core WASM 원본 크기 | 6,531,468 B | 4,122,521 B |
| 엔진 생성 시 검색 자료 | 43,420,761 B | 0 B |
| 엔진 생성 | 52.6 ms | 18.2 ms |
| Literal 첫 검색 | 15.6 ms | 14.6 ms |
| Exact 첫 검색 | 48.7 ms | 59.7 ms |
| Fuzzy+Precise 첫 compile | 167.6 ms | 272.8 ms |
| 준비된 Fuzzy+Precise 검색 | 12.2 ms | 12.6 ms |
| 같은 고급 질의 재컴파일 | 0.6 ms | 0.6 ms |
| 관찰한 최장 main-thread task | 268 ms | 161 ms |

첫 Exact가 새로 받는 자료는 4,418,224바이트이며, 이어서 첫 고급 질의가 받는
자료는 39,002,537바이트입니다. 지연 적재로 처음 사용하는 고급 기능의 준비 비용이
늘었습니다. 같은 빌드의 npm 압축 파일은 14,943,195바이트이고 설치된 파일은
47,676,705바이트입니다. Node와 Browser에 동일한 Core 바이너리를 배포합니다.
표현 파서 호출 공유가 WASM 감소를 설명하며 실험한 LTO 변경의 크기 효과는
관측되지 않았습니다. [WASM 호출 분석](2026-12-04-markdown-dispatch.md),
[비동기 자원 측정](2026-12-04-async-search-resources.md),
[배포 구성](2026-12-04-wasm-distribution.md)

배포 모듈에서 code section은 5,739,869→3,277,417바이트이고 data section은
782,944→835,826바이트입니다. 함수 본문은 2,796→2,786개이고 가장 큰 본문은
168,860→168,672바이트였습니다. 감소량은 주로 여러 함수 본문에 분산돼 있습니다.
배포 파일에는 함수 이름 섹션이 없으므로 관측 자료의 내부 인덱스를 함수 이름으로
해석하면 안 됩니다. 연구용 Contextual 바인딩의 공개 export는 Core에 포함되지
않습니다. Core의 Precise 경로는 공통 형태·문맥 자료를 사용합니다.

## 재현 자료

[기준 통합 보고서](2026-12-03-kfind-2.0-main-integration.md)의 `observations.tar.gz`에
들어 있는 고정 fixture를 사용했습니다. 아래 명령의 두 Native runner는 각 revision에서
`tools/morph-compare/runner/Cargo.toml`의 `search-workload`를 릴리스 빌드한 결과입니다.
자원 SHA-256, 입력 해시, 개별 시행, 출력 해시는 관측 자료에 있습니다.
[원본 관측](assets/2026-12-04-search-integration/observations.tar.gz)의 SHA-256은
`63e8a928ee0e9f2bba1b92caf896207a3516c5a8ec891e89817b4889ae5215d7`입니다.

| 산출물 | 기준 SHA-256 | 검증 빌드 SHA-256 |
| --- | --- | --- |
| Native CLI | `886f00f583ecdd2c6fc4b541b479fcead2da5d3b3a7fe5d419768e0200fc693a` | `2fd39a5e81443649dbb795741617742583e6acf509c0c93859910092d42e645c` |
| Core WASM | `a4eb03e49d10bba26c2c401bb4e32392daaeed86fc312e6c784d1c776b2402b4` | `445e406e86286b55aa91d48da2137707cd46488f7f67b175a3dd47617e4fd1b1` |

```sh
shared=docs/benchmarks/assets/2026-12-03-main-integration
audit=docs/benchmarks/assets/2026-12-04-search-integration
scripts/benchmark-run.sh run --name search-integration-canonical -- node \
  "$audit/canonical.mjs" "$shared/observations.tar.gz" RESOURCE_DIR BASELINE_RUNNER CANDIDATE_RUNNER
node "$audit/prepared-chart.mjs" CANONICAL_OBSERVATIONS "$audit/prepared-latency.svg"
node "$audit/prepared-chart.mjs" CANONICAL_OBSERVATIONS "$audit/prepared-latency-en.svg" en
node "$shared/platform-node.mjs" PACKAGE NATIVE RESOURCE_DIR BROWSER_REPORT
```

브라우저 수집은 [비동기 자원 측정의 수집기](assets/2026-12-04-async-search-resources/)를
기준 포트 8134와 후보 포트 8137로 실행했습니다. 원본에는 구간별 HTTP 전송량,
디코딩된 자원 바이트와 개별 장기 작업을 담았습니다.
WASM 함수별 관측은 Binaryen 117의
`wasm-opt WASM_BINARY --all-features --metrics --func-metrics`로 수집했습니다.

미완료 원인을 다시 확인하려면 진단 빌드의 `contextual_precision_with_status`
정책 콜백에서 `VerificationLimit` 관측의 `ContextualUnavailable` 값을
`kfind-audit-limit ` 접두어와 Rust `Debug` 형식으로 stderr에 기록합니다.
계측은 측정용 릴리스 빌드와 분리했습니다.

```sh
node "$audit/native-limit-causes.mjs" DIAGNOSTIC_RUNNER canonical.jsonl \
  verification-causes-final.json RESOURCE_DIR
```
