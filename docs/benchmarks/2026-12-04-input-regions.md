# 지역 입력 검색과 요약 작업 메모리

기준은 main `ef4894820090fcebee704810af93b9b4e54c771a`이며 후보 코드는
`f8f6d5f3e247f8b8b5f5fc3d35e51417fb91881c`입니다. Apple M1 Max, macOS
26.6.2, Rust 1.97.0, Node.js 26.11.1의 릴리스 빌드에서 고정된 Full POS,
Component, 보강 용언과 Predicate Frames를 사용했습니다. 성능은 빌드마다 한 번
예열한 뒤 실행 순서를 번갈아 가며 새 프로세스에서 다섯 번 측정한 중앙값입니다.
경과 시간에는 초기화부터 프로세스 종료까지 포함되며 최대 RSS는 `/usr/bin/time -l`로
측정했습니다.

| 리소스 파일 | SHA-256 |
| --- | --- |
| `lexicon.bin` | `83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0` |
| `morphology-component-compact.kfc` | `fb094e7244de83f88f76c1fa9e58491866048bb9d91c1ec6e1663c5c1e5bf1e4` |
| `predicates.enriched.tsv` | `c4e0a5923dcae8e6980a9d9c88413e173d22969e5b7ead5fd07fb73cdf653a03` |
| `krdict.kfpf` | `3416d1f17761dc0d8a5c8215dc0890257553b73abcefbd5af3959173f13b4e83` |

## 희소 단일 행

일치 한 곳을 끝에 배치한 파일에서 `n:사용자 v:검증하다`를 검색했습니다.
두 빌드는 Auto와 Raw에서 각각 한 줄을 집계하고 종료 코드 0을 반환했습니다.

| 입력 (MiB) | Auto 최대 RSS (MiB) | Auto 시간 (ms) | Raw 최대 RSS (MiB) | Raw 시간 (ms) |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 66.00 → 64.53 | 55.96 → 56.80 | 65.83 → 64.42 | 54.73 → 52.14 |
| 4 | 71.13 → 64.53 | 74.80 → 76.81 | 70.91 → 64.44 | 69.32 → 59.67 |
| 16 | 111.63 → 64.52 | 153.19 → 157.75 | 111.42 → 64.42 | 134.76 → 88.67 |
| 64 | 202.72 → 64.55 | 458.53 → 480.37 | 202.53 → 64.41 | 370.05 → 196.97 |
| 256 | 476.11 → 64.52 | 1,675.40 → 1,771.28 | 475.91 → 64.44 | 1,366.52 → 654.35 |

![희소 단일 행 Auto count의 최대 RSS](assets/2026-12-04-input-regions/single-line-rss-ko.svg)

여러 줄 대조의 256 MiB Auto는 1,849.38 → 1,686.38 ms, 64.56 → 64.70 MiB였으며
Raw는 581.62 → 599.57 ms, 64.22 → 64.53 MiB였습니다. 최대 RSS에는 프로세스와
공유 자료가 포함됩니다. 표의 단일 행은 질의와 표현으로 독립성을 확인할 수 있는 평문이며,
형태 검증이나 복합 질의의 상태가 경계를 넘어 이어지는 입력에서는 디코더가 구간을 보류합니다.

## 병렬과 조기 종료

일치가 끝에 있는 16 MiB 파일 여덟 개를 Auto count로 실행했습니다. 모든 행이 여덟 줄을
집계했습니다. 별도 연속 주석 입력 270,001줄에서 Comments count는 한 줄을 반환했고
159.09 → 156.14 ms, 76.63 → 65.27 MiB였습니다.

| 요청 작업자 | 최대 RSS (MiB) | 시간 (ms) |
| ---: | ---: | ---: |
| 1 | 446.70 → 64.63 | 1,559.17 → 943.03 |
| 2 | 224.36 → 64.94 | 810.51 → 496.58 |
| 4 | 384.52 → 65.44 | 452.83 → 281.45 |
| 8 | 695.83 → 66.36 | 267.46 → 169.10 |

16 MiB stdin Auto quiet에서 시작 일치는 107.07 → 52.05 ms, 중간 일치는
110.80 → 105.81 ms, 끝 일치는 114.31 → 157.30 ms였습니다. 일치가 없는
stdin은 103.49 → 156.78 ms였습니다. stdin의 종료 코드는 양쪽에서 같았습니다.
파일의 시작과 중간 일치는 기준에 표현 제한 상태가 있어 종료 코드가 2 → 0으로 달랐습니다.
모든 위치는 count 대조에서 같은 일치 줄 수를 확인했습니다. UTF-8과 UTF-16의 단일
행 검사는 실제 읽기 커서가 입력의 절반에 도달하기 전에 중간 일치를 확정했고, 전체
레코드 경로와 count가 동일한 두 물리적 줄을 반환했습니다.

## 복합 Markdown과 품질

할 일·인용·참조 링크의 6,544,706바이트 원문에서 핵심, 어절과 조각의 절대 UTF-8 범위
46,001개를 파일과 stdin 양쪽에서 확인했습니다. 모두 [전체 파서 대조의 범위](2026-12-04-local-markdown.md)와
같았습니다. 검색 범위와 별도로 표현 완료 상태는 두 입력 모두 종료 코드 2에서 0으로
바뀌었습니다. 파일 count 시간은 1,010.39 → 1,106.88 ms이고 최대 RSS는 74.13 → 69.14 MiB였습니다.
stdin에서는 1,006.94 → 1,083.50 ms, 71.44 → 65.64 MiB였습니다.

| 복합 Markdown | Raw TP/FP/TN/FN | 정밀도·재현율·F1 | Contract-adjusted TP/FP/TN/FN | 정밀도·재현율·F1 |
| --- | --- | --- | --- | --- |
| 기준 | 46,001 / 0 / 0 / 0 | 100 / 100 / 100% | 46,001 / 0 / 0 / 0 | 100 / 100 / 100% |
| 후보 | 46,001 / 0 / 0 / 0 | 100 / 100 / 100% | 46,001 / 0 / 0 / 0 | 100 / 100 / 100% |

전체 파서 범위를 기준으로 한 양성 대조이며 계약 재분류는 0건입니다. Canonical,
Query Matrix, Robust와 User Intent의 Smart 및 Fuzzy+Precise 합계 8,272건, 독립
두벌식 2,610건과 정상 입력 12건, 자연 교정의 세 정책 합계 66건에서 반환 배열과
채점 지표가 같았습니다. 자연 교정에는 세 저장소의 원문 전체를 사용했습니다.
[고정·두벌식·자연 교정의 점수와 반환 해시](assets/2026-12-04-input-regions/quality.json)

## 재현 자료

아래 명령의 각 빌드는 같은 릴리스 설정의 CLI입니다. 입력 생성 규칙과 SHA-256, 실행별 RSS,
시간과 종료 상태는 [입력 크기](assets/2026-12-04-input-regions/scaling.json),
[병렬·주석·quiet](assets/2026-12-04-input-regions/parallel.json),
[복합 Markdown](assets/2026-12-04-input-regions/references.json)에 보존합니다.

```sh
node docs/benchmarks/assets/2026-12-04-local-markdown/scale.mjs BASELINE CANDIDATE RESOURCES
node docs/benchmarks/assets/2026-12-04-input-regions/parallel-summary.mjs BASELINE CANDIDATE RESOURCES
node docs/benchmarks/assets/2026-12-04-input-regions/reference-regions.mjs BASELINE CANDIDATE RESOURCES
```

이 행렬은 희소 요약 검색의 입력 구간 및 작업자별 효과를 측정합니다. 밀집한 긴 행과 문맥·상세
출력, 정렬 대기열을 포함하는 전체 작업 메모리 예산은 별도 측정 범위입니다.
