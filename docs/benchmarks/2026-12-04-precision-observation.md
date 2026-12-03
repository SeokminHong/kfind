# 정밀 검색과 상세 관찰 비용

기준은 `18e71e6b24c993cd2f627b5d1e4ce2627e07eeca`, 후보는
`a5c2b5499a060ff04a4b369198c142dcd3ab0f67`입니다. Apple M1 Max의 macOS
26.6.2(25G83), Node.js 26.11.1, Rust 1.97.0, wasm-pack 0.15.0에서 npm
core의 Node.js release 빌드를 비교했습니다. 기준 WASM은 감사 기준을 다시 빌드한
파일과 SHA-256이 같습니다. 양쪽에 같은 Full POS, compact component, 보강 용언,
문형 자료를 사용했습니다.

[측정 코드](assets/2026-12-04-precision-observation/measure.mjs)는 공개 npm API로
질의를 준비하고 Raw 검색을 반복합니다. 워밍업 1회 뒤 두 버전의 실행 순서를 바꿔
가며 5회 측정했습니다. 반환 범위와 순서, 질의 경로, 복구 여부, 검색 상태를 매회
비교했습니다. 4개 입력·정책 조합에서 모두 일치했고 검증 상태는 `complete`였습니다.
[회차별 값과 해시](assets/2026-12-04-precision-observation/observations.json)에
리소스, WASM, 원문, 반환값의 SHA-256을 기록했습니다.

| 작업 | 반환 수 | 기준 ms 중앙값 [최소, 최대] | 후보 ms 중앙값 [최소, 최대] | 중앙값 변화 |
| --- | ---: | ---: | ---: | ---: |
| Smart 기본 | 2,400 | 14.18 [13.67, 18.83] | 16.59 [13.31, 32.67] | +17.0% |
| Smart 상세 | 2,400 | 27.91 [26.62, 28.03] | 27.56 [26.36, 31.79] | −1.2% |
| Precise 기본 | 2,400 | 30.69 [30.20, 31.22] | 30.29 [30.14, 31.19] | −1.3% |
| Precise 상세 | 2,400 | 66.63 [63.07, 67.68] | 82.15 [79.77, 85.72] | +23.3% |
| Precise 복합 기본 | 1,200 | 29.25 [29.05, 29.79] | 29.25 [29.19, 30.79] | +0.0% |
| Precise 복합 상세 | 1,200 | 51.47 [50.32, 52.62] | 67.15 [66.25, 68.25] | +30.5% |
| Fuzzy+Precise 기본 | 1,800 | 62.05 [60.96, 62.18] | 60.16 [59.49, 60.38] | −3.0% |
| Fuzzy+Precise 상세 | 1,800 | 83.68 [83.37, 90.31] | 90.21 [88.42, 95.35] | +7.8% |

Smart 기본의 변동을 확인하기 위해 워밍업 10회로 같은 비교를 반복했습니다.
중앙값은 13.77→13.76 ms였습니다. Precise 상세는 워밍업을 늘려도 단일 62.25→78.90
ms, 복합 50.90→67.28 ms였습니다. 수용 판정 뒤 상세 관찰을 별도로 수행하는 경로에
문맥 분석 비용이 남아 있습니다.

```sh
node docs/benchmarks/assets/2026-12-04-precision-observation/measure.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE
KFIND_OBSERVATION_WARMUP=10 node docs/benchmarks/assets/2026-12-04-precision-observation/measure.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE
```
