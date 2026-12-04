# JSON Lines 원문 직렬화

기준 코드는 `755a9cb239af3e1d90d747668a174e0e76bd3b99`, 후보 코드는
`dab164efbeb47610b5da5d7344d189e0b318b970`입니다. Apple M1 Max, macOS
26.6.2, Rust 1.97.0, Node.js 26.11.1과 [고정 리소스](2026-12-04-input-regions.md)를
사용했습니다. 두 빌드는 `cargo build --locked --release -p kfind-cli`로 만들었습니다.

이스케이프가 필요한 문자와 한글 일치가 들어 있는 단일 행을 `--raw --json --column`으로
검색했습니다. 각 빌드를 한 번 예열하고 순서를 바꿔 새 프로세스에서 다섯 번 측정했습니다.
표의 시간과 최대 RSS는 중앙값입니다. 모든 실행에서 출력 길이와 SHA-256이 일치했습니다.

| 입력 | 출력 바이트 | 전체 시간 (ms) | 최대 RSS (MiB) |
| --- | ---: | ---: | ---: |
| 1 MiB UTF-8 | 1,311,137 | 52.09 → 52.40 | 68.52 → 66.97 |
| 16 MiB UTF-8 | 20,971,942 | 89.93 → 78.45 | 166.64 → 127.66 |
| 16 MiB 비 UTF-8 | 22,370,089 | 91.68 → 77.33 | 170.80 → 127.69 |
| 256 MiB UTF-8 | 335,544,752 | 650.76 → 494.44 | 1,055.63 → 732.17 |

출력기는 원문과 표면형을 참조하고, JSON 이스케이프와 base64 인코딩을 출력 중에 수행합니다.
검색기와 결과 레코드의 물리적 줄 보존 비용은 256 MiB 측정의 최대 RSS에 포함됩니다.
[입력 및 출력 해시와 실행별 관측](assets/json-record-stream.json)

```sh
scripts/benchmark-run.sh run --name json-record-stream -- \
  node docs/benchmarks/assets/json-record-stream.mjs BASELINE CANDIDATE RESOURCE_DIR
```
