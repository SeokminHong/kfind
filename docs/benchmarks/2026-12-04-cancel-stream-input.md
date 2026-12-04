# 출력 취소와 입력 읽기

기준 코드는 `1d4dc76d079b94c697c639e98b973e48a14e653a`, 후보 코드는
`1c5e9850f72f36dded30d751574082fbfd8245e7`입니다. 두 빌드는
`cargo build --locked --release -p kfind-cli`로 만들었습니다. 환경은 Apple M1 Max,
macOS 26.6.2, Rust 1.97.0, Node.js 26.11.1이며
[지역 입력 측정과 같은 고정 리소스](2026-12-04-input-regions.md)를 썼습니다.

## 닫힌 출력 파이프

stdout의 읽는 쪽을 먼저 닫고 일치가 있는 첫 줄과 일치가 없는 256 MiB 접미부를
stdin으로 보냈습니다. 첫 64 KiB 블록을 보낸 뒤 첫 출력의 쓰기 오류를 처리하도록
100 ms를 기다렸습니다. 빌드마다 한 번 예열하고 순서를 교대해 다섯 번 실행한
중앙값입니다. 바이트 수는 부모 프로세스의 쓰기가 완료된 양입니다. 운영체제의
파이프 버퍼를 포함하며, 디코더가 실제로 읽은 바이트와는 차이가 있을 수 있습니다.
두 빌드 모두 진단 없이 코드 0으로 종료했습니다.

| 범위 | 입력 쓰기 완료량 (바이트) | 전체 시간 (ms) |
| --- | ---: | ---: |
| Raw | 268,435,478 → 65,558 | 706.38 → 149.99 |
| Auto | 268,435,478 → 196,630 | 3,623.62 → 151.96 |

별도 회귀 테스트는 실제 입력 읽기에서 취소를 알린 뒤 256 MiB 접미부가 읽히지
않음을 Raw와 Auto에서 확인합니다.

## 정상 전체 줄 출력

희소한 256 MiB 단일 행 파일에서 Raw와 Auto 모두 268,435,456바이트를 출력했고
각 범위의 기준과 후보 SHA-256이 일치했습니다. Raw는 코드 0, Auto는 두 실행에서
`presentation-limit`와 코드 2를 반환했습니다. 단회 관측이며 판정과 출력 보존을
확인하는 대조입니다. 최대 RSS는 Raw 732.16 → 732.50 MiB, Auto 582.39 →
582.94 MiB였습니다.

[취소 원시 관측과 해시](assets/cancel-stream-input.json) ·
[정상 출력 원시 관측과 해시](assets/cancel-stream-full-line.json)

```sh
node docs/benchmarks/assets/cancel-stream-input.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/plain-line-output-audit.mjs BASELINE CANDIDATE RESOURCE_DIR
```
