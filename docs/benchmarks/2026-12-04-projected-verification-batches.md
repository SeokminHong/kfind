# 논리적 줄 경계에서의 복구·정밀 검증

기준 `eead4608`과 후보 `287f3af7`을 Apple M1 Max, macOS 26.6.2,
Rust 1.97.0, Node.js 26.11.1에서 비교했습니다.
`cargo build --release --locked`와 [고정 리소스](2026-12-04-input-regions.md)를
사용했습니다. 입력은 물리적 줄 안에 `**권핟**을 검증했다. `를 반복한 Markdown입니다.

4 MiB에서 `n:권한 v:검증하다`를 `--text --fuzzy --precise --json`으로 검색했습니다.
빌드별 한 번 예열하고 교대로 다섯 번 실행했습니다. 두 빌드가 반환한
459,617,862바이트의 JSON Lines와 종료 상태가 일치했습니다.

| 지표 | 기준 중앙값 [최솟값, 최댓값] | 후보 중앙값 [최솟값, 최댓값] |
| --- | ---: | ---: |
| 최대 RSS (MiB) | 1,043.28 [1,042.27, 1,044.59] | 181.81 [181.50, 182.59] |
| 첫 출력 (ms) | 6,869.06 [6,786.98, 7,469.72] | 6,171.67 [6,133.88, 6,204.18] |
| 전체 시간 (ms) | 7,184.52 [7,090.98, 7,784.24] | 6,478.24 [6,439.95, 6,512.86] |

1·4 MiB에서 Fuzzy와 Fuzzy + Precise, 복합과 대안 질의를 조합한 별도 단회
대조 8건에서 JSON Lines 바이트와 상태가 일치했습니다. 후보의 count는 모두
일치 1줄과 상세 출력과 같은 진단을 반환했습니다. 위치 회귀는 논리 경계를 넘겨
나눈 4,000개 표현의 UTF-8 원문 조각을 직접 비교합니다.

검증 배치는 기존 논리적 줄 경계를 사용합니다. 표현 처리기는 파싱한 영역과 좌표 대응을
검증이 진행되는 동안 보유합니다. 4 MiB와 같이 표기 조각이 많은 영역의 추가 상주
메모리는 이 자료를 만드는 경로에 남아 있습니다.

[입력과 출력의 SHA-256 및 실행별 관측](assets/projected-verification-observations.json)

```sh
node docs/benchmarks/assets/projected-verification.mjs BASELINE CANDIDATE RESOURCE_DIR 1 1 4
KFIND_BENCH_DENSE_PRECISE=1 node docs/benchmarks/assets/projected-verification.mjs BASELINE CANDIDATE RESOURCE_DIR 5 4
cargo test --locked -p kfind-matcher --features robust advanced_projection_batches_keep_physical_fragments_across_sentences
```

## Auto의 원문·표현 병합

기준 `0d00dc4e`와 후보 `28d629c3`을 같은 환경과 고정 리소스로 빌드했습니다.
위의 4 MiB Markdown을 Auto에서 `--fuzzy --precise --json`과 같은 복합 질의로
검색했습니다. 각 빌드의 한 번 예열 후 다섯 번 측정한 중앙값 [최솟값, 최댓값]입니다.

| 지표 | 기준 | 후보 |
| --- | ---: | ---: |
| 최대 RSS (MiB) | 1,499.13 [1,250.98, 1,522.56] | 190.48 [189.63, 191.86] |
| 첫 출력 (ms) | 11,906.93 [11,297.52, 12,030.00] | 11,294.83 [10,911.37, 12,028.92] |
| 전체 시간 (ms) | 12,424.82 [11,739.30, 12,547.83] | 11,765.05 [11,354.43, 12,525.17] |

689,580,999바이트의 JSON Lines 출력과 종료 상태가 모두 일치했습니다. 후보의
count는 1줄을 반환하고 정상 완료했습니다. 위치 회귀는 단일·반복·대안 질의의
복구·정밀 정책별로 일치 순서, 원문 조각, 주 분석, 대안과 검증 상태를 대조합니다.
표현 처리기는 아직 파싱한 영역의 논리 텍스트와 좌표 대응을 보유합니다.

[입력과 출력의 SHA-256 및 실행별 관측](assets/auto-projected-verification-observations.json)

```sh
KFIND_BENCH_AUTO=1 KFIND_BENCH_DENSE_PRECISE=1 node docs/benchmarks/assets/projected-verification.mjs BASELINE CANDIDATE RESOURCE_DIR 5 4
cargo test --locked -p kfind-matcher --features robust,contextual-evidence auto_merges_windows_with_the_same_ranges_routes_and_evidence
```
