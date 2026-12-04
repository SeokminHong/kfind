# 출력 원문 범위의 임시 저장

기준 5232d34f47fc0f442d9f9e4fe08ecb4a393713d9와 후보
c79d42143f2b950514634d2a2b5e2cbc20f25910을 Apple M1 Max, macOS 26.6.2,
Rust 1.97.0, Node.js 26.11.1에서 비교했다. 두 실행 파일은
`cargo build --locked --release -p kfind-cli`로 만들었으며 [고정 리소스 네 종](2026-12-04-input-regions.md)을 사용했다.
최대 RSS는 `/usr/bin/time -l`로 측정했다.

## Raw JSON Lines

각 조건에서 한 번 예열하고 실행 순서를 번갈아 다섯 번 측정했다. 표의 값은
중앙값이다. 모든 실행에서 기준과 후보의 출력 길이, SHA-256 및 종료 코드 0이 일치했다.
16 MiB 비 UTF-8 대조의 원문 필드는 base64로 출력했다.

| 입력 | 기준 시간 (ms) | 후보 시간 (ms) | 기준 최대 RSS (MiB) | 후보 최대 RSS (MiB) |
| --- | ---: | ---: | ---: | ---: |
| 1 MiB | 71.78 | 72.89 | 66.97 | 66.02 |
| 4 MiB | 88.56 | 98.65 | 71.22 | 71.09 |
| 16 MiB | 124.46 | 145.27 | 127.81 | 111.64 |
| 64 MiB | 231.40 | 393.75 | 266.78 | 202.63 |
| 256 MiB | 508.78 | 579.59 | 732.33 | 476.27 |
| 16 MiB 비 UTF-8 | 81.80 | 86.54 | 127.81 | 111.69 |

256 MiB에서 최대 RSS는 35.0% 감소했고 경과 시간은 13.9% 증가했다.
임시 저장에 기록하거나 읽는 동안에도 검색기가 디코딩한 물리적 행을 보관하므로
최대 RSS는 입력 크기에 따라 늘어난다. 256 MiB의 초기 목표는 160 MiB다.

256 MiB 희소 단일 행의 색상 없는 텍스트 출력은 각 조건을 한 번 관측했다.
두 빌드의 출력은 모두 원문 SHA-256
`092d9b5a96cf93642113e587049c2b9899e235aca5596345f17fb753e4652672`와
같았다. Raw 최대 RSS는 732.25 → 475.91 MiB, Auto는 582.59 → 326.39 MiB였다.
Auto 전체 출력은 두 빌드 모두 `presentation-limit`와 종료 코드 2를 반환했다.

## 병렬 경로 정렬

가장 먼저 정렬되는 파일에는 일치가 없고, 나머지 일곱 파일은 각각 32 MiB
일치 줄과 앞뒤 문맥을 포함한다. 각 조건은 한 번 예열한 뒤 다섯 번 측정했다.
두 빌드와 모든 작업자 수에서 21개 레코드, 234,885,623바이트 출력 및
SHA-256 `c1d237dc28b88c3dd84f3c7d9c5535193482fcfa26ab773c8f5cc24b04f0d58a`가 일치했다.

| 작업자 | 기준 시간 (ms) | 후보 시간 (ms) | 기준 최대 RSS (MiB) | 후보 최대 RSS (MiB) |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 352.39 | 289.77 | 175.42 | 111.50 |
| 2 | 339.73 | 265.59 | 253.38 | 158.67 |
| 4 | 357.80 | 271.71 | 458.86 | 299.31 |
| 8 | 361.74 | 284.23 | 730.38 | 506.56 |

여덟 작업자의 최대 RSS는 30.6% 감소했다. 작업자별 검색 입력 버퍼의 크기는
공유 대기열 예산 밖에 있으므로 작업자 수에 따라 최대 RSS가 증가한다.

## 재현

```sh
node docs/benchmarks/assets/json-record-stream.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/plain-line-output-audit.mjs BASELINE CANDIDATE RESOURCE_DIR
node docs/benchmarks/assets/2026-12-04-output-handoff/measure.mjs BASELINE CANDIDATE RESOURCE_DIR wide
```

스크립트는 입력 구성과 각 조건의 SHA-256, 출력 해시, 개별 실행 시간을 출력한다.
