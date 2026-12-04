# Precise의 밀집 후보 검증 메모리

기준 main `755a9cb239af3e1d90d747668a174e0e76bd3b99`과 후보 코드
`6671c8c5d30eea5468aa5c0f29d530c463e9a389`를 비교했습니다. 두 실행 파일은
`cargo build --locked --release -p kfind-cli`로 빌드했습니다. Apple M1 Max,
macOS 26.6.2, Rust 1.97.0, Node.js 26.11.1과
[고정 리소스](2026-12-04-input-regions.md)를 사용했습니다.

`사용자가 입력을 검증했다 `를 줄바꿈 없이 반복한 파일을 `--precise --count`로
검색했습니다. Raw와 Auto의 동일한 조건을 각각 비교했습니다. 빌드마다 새
프로세스에서 한 번 예열한 뒤 순서를 번갈아 다섯 번 측정했습니다. 모든 실행은
일치 한 줄, `verification-limit` 진단, 종료 코드 2를 반환했습니다.
8 MiB Raw 복합 질의는 [감사 기준](2026-12-04-advanced-input-frontier.md)의
후속 스트레스 입력과 SHA-256이 같습니다.

| 입력 (MiB) | 범위 | 질의 | 전체 시간 중앙값 (ms) | 최대 RSS 중앙값 (MiB) |
| ---: | --- | --- | ---: | ---: |
| 1 | Raw | 복합 | 297.94 → 297.26 | 133.66 → 83.70 |
| 4 | Raw | 복합 | 984.45 → 979.46 | 304.94 → 87.72 |
| 8 | Raw | 복합 | 1,902.66 → 1,896.33 | 518.88 → 91.73 |
| 16 | Raw | 복합 | 3,789.39 → 3,784.37 | 945.63 → 99.75 |
| 8 | Raw | 단일 | 2,141.27 → 2,045.23 | 410.95 → 91.39 |
| 8 | Auto | 복합 | 1,986.13 → 1,936.38 | 518.80 → 91.66 |

복합 질의는 `n:사용자 v:검증하다`, 단일 질의는 `v:검증하다`입니다.
복구가 꺼진 상태에서 단일 질의와 상세 근거가 없는 복합 질의의 표준 후보를
한 건씩 검증합니다. 검증 한도가 원문 진행을 보류한 경우에는 해당 줄의
디코딩된 원문이 다음 분석까지 남으므로 큰 입력에서 최대 RSS가 계속 증가합니다.
복구를 켠 검색과 상세 근거가 있는 복합 질의는 후보 배열을 사용합니다.

[입력 SHA-256과 개별 관측](assets/precise-candidate-stream.json)

```sh
scripts/benchmark-run.sh run --name precise-candidate-stream -- \
  node docs/benchmarks/assets/precise-candidate-stream.mjs BASELINE CANDIDATE RESOURCE_DIR
```
