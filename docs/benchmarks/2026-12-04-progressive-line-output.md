# 대형 단일 행의 검색, 열거와 출력

감사 기준은 `0a4aa954d91621dcea3350cd25ccf28a0b06ac8d`입니다.
측정 환경은 Apple M1 Max, macOS 26.6.2, Rust 1.97.0, Node.js 26.11.1입니다.
두 실행 파일은 `cargo build --release --locked -p kfind-cli`로 빌드하고 동일한
[고정 리소스](2026-12-04-input-regions.md)를 사용했습니다.
표의 RSS는 프로세스와 상주 사전을 포함한 최대 RSS입니다.
[입력 SHA-256, 종료 상태, 출력 해시와 실행별 관측](assets/progressive-line-output.json)

## 단일 행

| 조건 | 후보 코드 | 최대 RSS (MiB) | 첫 출력 (ms) | 전체 시간 (ms) |
| --- | --- | ---: | ---: | ---: |
| 256 MiB Raw 텍스트 | `5a62a226` | 475.98 → 64.38 | 308 → 337 | 2,207 → 2,169 |
| 256 MiB Auto 텍스트 | `5a62a226` | 326.27 → 64.97 | 5,012 → 666 | 6,836 → 2,493 |
| 256 MiB Raw JSON Lines | `5a62a226` | 476.20 → 64.58 | — | 560 → 688 |
| 8 MiB 밀집 Raw Precise JSON Lines | `90dc09c7` | 301.91 → 85.42 | 11,810 → 12,286 | 12,221 → 12,656 |
| 256 MiB Raw Pager | `98629ae2` | 1,248.73 → 64.69 | 10,502 → 1,182 | — |

Raw와 Auto 텍스트는 조건별로 한 번 측정했고 268,435,456바이트가 원문과
일치했습니다. Auto의 진단은 `presentation-limit`에서 정상 완료로 바뀌었습니다.
같은 Raw 원문을 `813e25c1`로 실행하며 최초 출력 시점의 할당을 추가로
관측했습니다. 최대 RSS는 66.97 MiB였고 관측된 가장 큰 개별 할당은
구성 요소 초기화의 37,322,752바이트였습니다. 이 스냅샷은 최초 출력 시점에
상주하는 할당을 보여줍니다. [할당 스택과 가상 메모리 관측](assets/progressive-line-allocations.json)
Raw JSON Lines와 Precise는 각 빌드를 예열한 뒤 순서를 번갈아 다섯 번 실행한
중앙값입니다. Raw JSON Lines는 1·4·16·64·256 MiB와 16 MiB 비 UTF-8
입력에서 전체 출력 해시가 일치했습니다. Pager는 크기별로 한 번 실행해
실제 75열×2행 터미널에서 첫 일치와 다음 화면의 마지막 일치를 확인했습니다.

![Raw JSON Lines와 Pager의 입력 크기별 최대 RSS](assets/progressive-line-rss.svg)

밀집 Precise는 삭제된 열거 상한을 포함해 116,508개 구를 출력했습니다.
233,016개 atom의 핵심·어절 범위를 반복 입력의 UTF-8 좌표와 대조했고
`verification-limit`와 종료 코드 2를 확인했습니다. 결과가 늘어 JSON Lines 출력은
160,713,398 → 279,427,186바이트였습니다.

Raw와 Auto의 일반·상세·JSON Lines에서 65,535·65,536·65,537·100,000·1,000,001개를
각각 확인했습니다. 일반 출력은 강조 범위, 상세 출력은 일치 인덱스 순서, JSON Lines는
모든 핵심·어절 범위와 순서를 확인했습니다. 1,000,001개에서 후보의 최대 RSS는 Raw
65.36–65.92 MiB, Auto 68.53–72.06 MiB였습니다.

## 정렬과 요약

대형 줄 파일 8개를 경로순 JSON Lines로 출력했습니다. 기준과 `90dc09c7`은 21개 레코드,
234,885,623바이트의 전체 해시가 일치했습니다. 각 중앙값은 빌드별 예열 뒤 다섯 번의
실행에서 계산했습니다.

| 작업자 | 최대 RSS (MiB) | 전체 시간 (ms) |
| ---: | ---: | ---: |
| 1 | 111.41 → 64.50 | 273 → 449 |
| 2 | 158.88 → 65.77 | 301 → 436 |
| 4 | 298.45 → 66.55 | 325 → 441 |
| 8 | 505.73 → 67.63 | 282 → 363 |

256 MiB 여러 줄 평문과 단일 행의 Raw·Auto count는 기준과 후보 모두 최대 RSS
중앙값이 64.38–64.90 MiB였습니다. 임시 파일을 통해 원문과 직렬화 단위를
전달하는 후보는 Raw 256 MiB JSON Lines에서 전체 시간이 23%, 정렬 8작업자에서
28% 늘었습니다.

## 검색 범위와 남은 검증

| 평가 | 관측 |
| --- | --- |
| 고정 검색 12,408건 | 기준과 검색 범위, 원래 정답과 계약 보정 지표, 검증 미완료 건수 일치 |
| 독립 두벌식 2,622건 | 기준과 범위 및 채점 일치 |
| 공개 소스 자연 교정 66건 | 저장된 정책별 범위 해시 일치 |
| 복합 Markdown 46,001개 | 파일, stdin 및 Node WASM 메모리 입력의 UTF-8 범위와 조각 일치 |
| 지역 비교 5,040건 | 새 입력 조합에서 독립 지역의 UTF-8 범위와 조각 일치 |
| 상세 검색 36건 | 감사 기준과 Fuzzy·Precise·Fuzzy + Precise의 전체 JSON Lines 및 종료 상태 일치 |

[자료별 혼동 행렬, 지표와 반환 해시](assets/progressive-line-quality.json)

복합 Markdown 파일의 SHA-256은
`2557d9c02d9e1b77aa36c3c73859066b19deb7fbc8058486e262e035be03e232`입니다.
네 진입점의 범위와 조각 해시는 모두
`25388c183bdeba2b7ce529fc751248a8830556170d8a5a621d72beb72dd9e1dc`입니다.
새 지역 평가는 질의 10개, 앞 문맥 7개, 뒤 문맥 6개, 검색 정책 3개, 형식과 정규화 조합
4개로 구성했습니다. 결과 해시는 `d0575fb305b51faf1b2c493d7ddd396aa974b2dbdd3179d2aef27ccd9efcd189`입니다.
이전 지역 비교 기록에는 건수와 오류가 남아 있어 당시 사용한 정확한 입력 조합은 미확인입니다.

`813e25c1`의 Raw에서 복구를 포함한 1·4·16 MiB 밀집 단일 행을 단회 측정했습니다.
상세와 count는 네 질의·정책 조합에서 크기마다 진단과 종료 코드가 일치했습니다.
16 MiB 복합 Fuzzy + Precise의 최대 RSS는 상세 94.53 MiB,
count 89.44 MiB였습니다. 상세는 561,082,868바이트를 출력했고
첫 출력 14.82초, 전체 실행 15.26초가 걸렸습니다.
[NFC/NFD 및 Raw/Markdown 반환 비교와 개별 관측](assets/fuzzy-detail-observations.json)

이 비교에는 단계별 후보 빌드가 포함됩니다. 표현 경계를 아직 확정할 수 없는 디코더
구간, 일부 복구 상세 검색의 논리 영역별 후보 집합, 여러 줄 Raw Literal의 줄 버퍼에는
메모리 증가 가능성이 남아 있습니다. `813e25c1`에서 `<!-- 사용자가 설정을 저장했다. `로
시작하고 나머지를 `a`로 채운 단일 행을 `--text --count -- n:사용자 -`로
검색하면 16 → 64 MiB 입력에서 최대 RSS가 84.20 → 132.39 MiB로 증가했습니다.
두 실행은 일치 0줄과 `presentation-limit`를 반환했습니다. 4 MiB는 출력 대기열의 예산입니다. 입력,
검증 상태, 직접 전달 슬롯까지 포함한 공통 예산과 임시 I/O의 실측은 P1의 잔여 검증입니다.
최종 main의 단일 산출물에서 전체 행렬을 다시 측정해야 합니다.

## 희소 일치의 첫 순회 전달

기준 `813e25c1`, 후보 `3297d0cf`를 대조했습니다. Raw와 Auto의 희소 단일 행에서
후보는 줄바꿈을 읽기 전에 첫 일치 묶음을 순회 소비자에 전달합니다. 기준에서는
첫 레코드가 닫힌 전체 줄이었습니다. 재현은
`cargo test --locked -p kfind-search visitor_receives_a_sparse_match_before_the_physical_line_closes`를 사용합니다.

256 MiB 전체 출력에서 두 빌드의 텍스트와 JSON Lines 출력 해시 및 종료 상태가
일치했습니다. 예열 후 단회 측정한 텍스트 첫 출력은 Raw 315 → 310 ms와 Auto
654 → 650 ms였습니다. 빌드별 한 번 예열하고 교대로 다섯 번 측정한 Raw JSON Lines의
전체 시간 중앙값은 686.23 → 685.34 ms, 최대 RSS는 64.39 → 64.42 MiB였습니다.

## 재현

`BASELINE`과 `CANDIDATE`는 각 revision의 실행 파일, `RESOURCE_DIR`은 같은
형태 리소스 디렉터리입니다. 파일별 크기, 반복 문자열과 출력 비교는 각 스크립트에
정의되어 있습니다.

```sh
node docs/benchmarks/assets/plain-line-output-audit.mjs BASELINE CANDIDATE RESOURCE_DIR progress
node docs/benchmarks/assets/plain-line-output-audit.mjs BASELINE CANDIDATE RESOURCE_DIR profile
node docs/benchmarks/assets/2026-12-04-local-markdown/scale.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/json-record-stream.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/dense-precision-json.mjs BASELINE CANDIDATE RESOURCE_DIR enumerate
node docs/benchmarks/assets/physical-line-enumeration.mjs CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/2026-12-04-output-handoff/measure.mjs BASELINE CANDIDATE RESOURCE_DIR wide
python3 docs/benchmarks/assets/pager-physical-line.py BASELINE RESOURCE_DIR 1 4 16 64 256
python3 docs/benchmarks/assets/pager-physical-line.py CANDIDATE RESOURCE_DIR 1 4 16 64 256
node docs/benchmarks/assets/2026-12-04-input-regions/reference-regions.mjs BASELINE CANDIDATE RESOURCE_DIR packages/kfind 0
node docs/benchmarks/assets/2026-12-04-input-regions/locality.mjs packages/kfind
node docs/benchmarks/assets/fuzzy-detail.mjs BASELINE CANDIDATE RESOURCE_DIR
```

고정 검색은 양쪽 revision에서 빌드한 `search-workload`로 같은 자료를 실행합니다.
말뭉치와 명령의 입력 형식은 [비교 도구 설명](../../tools/morph-compare/README.md)에
정의되어 있습니다. 자연 교정은 `docs/benchmarks/assets/2026-12-04-natural-git-evaluation/run.mjs`에
Node 패키지를 전달해 재현합니다.

```sh
python3 tools/morph-compare/workflows/run.py \
  --backend native-inflection-smart --backend native-frame --backend native-frame-fuzzy \
  --fixture canonical=CANONICAL --fixture query-matrix=QUERY_MATRIX --fixture robust=ROBUST \
  --intent tools/morph-compare/real_corpus/intent-tasks.tsv --runs 1 \
  --native SEARCH_WORKLOAD --output REPORT_DIRECTORY
```

## 너비 0인 문자를 포함한 페이저 행

기준 `eead4608`과 후보 `81d857e4`를 같은 작업공간 빌드 명령과 리소스로
대조했습니다. 실제 75열×25행 터미널에서 두 일치 사이에 폭이 0인 U+0301 결합
문자를 한 열에 반복해 배치했습니다. 결과가 한 화면에 들어가면 페이저가
화면을 닫은 뒤 최종 줄을 출력합니다. 각 조건은 한 번 실행했습니다.

| 결합 문자 원문 (MiB) | 최대 RSS (MiB) |
| ---: | ---: |
| 4 | 70.38 → 64.53 |
| 16 | 137.64 → 64.59 |
| 64 | 329.80 → 64.50 |
| 256 | — → 64.91 |

두 일치가 멀리 떨어진 256 MiB 입력은 75열×2행 터미널에서 앞뒤 화면의
일치와 원문을 확인했습니다. 후보의 첫 표시는 1.11초, 최대 RSS는 64.94 MiB였습니다.
[결합 문자와 화면 이동의 개별 관측](assets/pager-zero-width-observations.json)

```sh
python3 docs/benchmarks/assets/pager-zero-width.py BASELINE RESOURCE_DIR 4 16 64
python3 docs/benchmarks/assets/pager-zero-width.py CANDIDATE RESOURCE_DIR 4 16 64 256
```
