# 같은 원문 범위를 반환한 질의 경로

41,000 UTF-8바이트의 반복 원문과 일반 구, 같은 원문 범위를 반환하는 두 구 대안의 결과를 비교했다. 기본과 상세 검색 모두 2,000개 대표 결과와 같은 완료 상태를 반환했다. 대안 상세 후보에서는 별도로 완료된 질의 경로 1,000개를 추가로 제공했다. 비교한 통합 소스의 Git 트리는 기준 `40ae89e7d620cad70074c9a5d5a2fa74ade60592`, 후보 `7fa7313acc39bd673c0bc997cd7b1b3f830ebc73`이다. 후보의 검색 경로 변경은 `9b1aa0434d10556bf326f5fc77b0e1bd91a8ae2c`이며 통합에서는 공통 배치 코드에 맞춰 import를 적용했다.

M1 Max, macOS 26.6.2, Node.js 26.11.1, Rust 1.97.0, wasm-pack 0.15.0에서 같은 Core WASM 빌드와 사전 자료를 사용했다. 예열 1회 후 순서를 교대로 바꿔 5회 실행했다. 표는 중앙값이다.

| 질의 · 정책 · 출력 | 기준(ms) | 후보(ms) |
| --- | ---: | ---: |
| 일반 구 · Smart · 기본 | 16.78 | 18.66 |
| 일반 구 · Smart · 상세 | 36.92 | 37.54 |
| 일반 구 · Fuzzy+Precise · 기본 | 19.92 | 20.32 |
| 일반 구 · Fuzzy+Precise · 상세 | 103.63 | 105.89 |
| 대안 구 · Smart · 기본 | 23.03 | 23.07 |
| 대안 구 · Smart · 상세 | 45.50 | 55.96 |
| 대안 구 · Fuzzy+Precise · 기본 | 20.80 | 20.83 |
| 대안 구 · Fuzzy+Precise · 상세 | 104.90 | 126.83 |

일반 구의 기본 출력은 이 조건에서 11.2% 느렸다. 이 작업만 따로 실행해 프로세스마다 20번 예열한 뒤 5번 측정했고, 3개 프로세스의 중앙값을 집계하면 15.10→15.34 ms였다. 대안 구의 추가 시간은 상세 결과가 반환하는 질의 경로를 포함한다. Core WASM은 4,058,921→4,122,521바이트였다.

```sh
node docs/benchmarks/assets/2026-12-04-completed-query-routes/measure.mjs \
  BASELINE_NODE_WASM CANDIDATE_NODE_WASM RESOURCE_DIRECTORY
node docs/benchmarks/assets/2026-12-04-completed-query-routes/measure.mjs \
  BASELINE_NODE_WASM CANDIDATE_NODE_WASM RESOURCE_DIRECTORY 20 phrase-smart-basic
```

[원래 측정값](assets/2026-12-04-completed-query-routes/observations.json) · [예열 대조](assets/2026-12-04-completed-query-routes/warmed.jsonl)

## Raw CLI의 상세 경로

기준 `4745883832b06a2a6f2c2f0f897796bc0b5dde31`과 후보
`af6fa9d9`의 릴리스 CLI에 stdin으로 같은 4,000줄을 입력했습니다.
예열 1회 후 5회 측정한 중앙값은 135.90→137.76 ms입니다. 대표 반환 4,000개의
해시는 같으며 후보는 상세 대안 경로 2,000개를 추가로 반환합니다.
[Raw 측정값](assets/2026-12-04-completed-query-routes/raw-stream.json)

```sh
scripts/benchmark-run.sh run --name kfind-raw-route-output -- node \
  docs/benchmarks/assets/2026-12-04-completed-query-routes/raw-stream.mjs \
  RESOURCE_DIRECTORY BASELINE_CLI CANDIDATE_CLI
```
