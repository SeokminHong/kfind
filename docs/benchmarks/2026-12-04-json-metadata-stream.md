# JSON Lines 분석 배열의 직렬화

기준 `e1d36dbf2f15cf196bde20f98d0da223e956b29c`와 후보
`ff354bf60c8aae761bbf6a406477a32a59a70ad7`를 비교했습니다. Apple M1 Max,
macOS 26.6.2, Rust 1.97.0, Node.js 26.11.1, `cargo build --locked --release -p kfind-cli`와
[고정 리소스](2026-12-04-input-regions.md)를 사용했습니다.

밀집 입력은 구두점 없이 `사용자가 입력을 검증했다 `를 반복하고, 복합 질의를
`--raw --precise --json`으로 검색했습니다. 기준을 두 번, 후보를 한 번 예열하고
순서를 교대로 다섯 번 실행했습니다. 모든 출력 길이, SHA-256, 첫 진단 및
종료 코드 2가 일치했습니다. 태그와 대안의 반환 순서, 대안이 없는 레코드의
필드 생략은 별도 CLI 테스트에서 확인했습니다.

| 밀집 입력 | 출력 바이트 | 전체 실행 중앙값 (ms) | 최대 RSS 중앙값 (MiB) |
| ---: | ---: | ---: | ---: |
| 1 MiB | 34,659,606 | 2,986.11 → 2,963.15 | 269.19 → 256.91 |
| 8 MiB | 160,713,398 | 22,783.31 → 22,615.23 | 1,270.75 → 1,233.45 |

희소 대조는 한 번 예열하고 순서를 교대로 다섯 번 실행했습니다. 두 빌드의
출력 길이와 SHA-256이 일치했습니다.

| 희소 입력 | 출력 바이트 | 전체 실행 중앙값 (ms) | 최대 RSS 중앙값 (MiB) |
| --- | ---: | ---: | ---: |
| 1 MiB UTF-8 | 1,311,137 | 52.77 → 54.62 | 67.22 → 67.72 |
| 16 MiB UTF-8 | 20,971,942 | 78.15 → 79.66 | 127.67 → 127.83 |
| 16 MiB 비 UTF-8 | 22,370,089 | 77.41 → 77.93 | 127.81 → 127.91 |
| 256 MiB UTF-8 | 335,544,752 | 486.27 → 486.46 | 732.36 → 732.38 |

출력기는 원문 레코드의 일치 자료를 빌려 배열 항목별로 직렬화합니다. 최대 RSS에는
직렬화 전에 검색기가 보관하는 원문, 후보 배열 및 검증 자료가 포함됩니다.
[검색과 출력의 통합 측정](2026-12-04-p1-output-audit.md)

[밀집 입력 원시 관측](assets/json-metadata-dense.json) ·
[희소 입력 원시 관측](assets/json-metadata-sparse.json)

```sh
node docs/benchmarks/assets/dense-precision-json.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/json-record-stream.mjs BASELINE CANDIDATE RESOURCE_DIR
```
