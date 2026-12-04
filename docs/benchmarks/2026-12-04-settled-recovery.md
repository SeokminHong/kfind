# Raw Fuzzy + Precise의 검증 완료 위치

기준 코드 `9ea18e83186bf09386205bcfd33413aa6e4b0a36`과 후보 코드
`6b57253a65597771fb97804f5267b4c7698dee70`를 비교했습니다.
`cargo build --locked --release -p kfind-cli`로 빌드했고 Apple M1 Max,
macOS 26.6.2, Rust 1.97.0, Node.js 26.11.1과
[고정 리소스](2026-12-04-input-regions.md)를 사용했습니다.

줄바꿈 없는 [밀집 입력](2026-12-04-settled-precision.md)에서
`n:사용자 v:검증하다`를 `--raw --fuzzy --precise --count`로 실행했습니다.
각 빌드를 한 번 예열한 뒤 순서를 바꿔 다섯 번 실행했습니다. 두 빌드에서
일치 1줄, `verification-limit`과 종료 코드 2를 확인했습니다.

| 입력 (MiB) | 전체 시간 중앙값 (ms) | 최대 RSS 중앙값 (MiB) |
| ---: | ---: | ---: |
| 1 | 344.39 → 310.50 | 135.16 → 88.86 |
| 4 | 1,155.47 → 1,026.32 | 306.64 → 88.88 |
| 8 | 2,210.45 → 1,965.90 | 520.70 → 88.69 |
| 16 | 4,406.81 → 3,833.17 | 947.06 → 88.61 |

후보만 실행한 64 MiB와 256 MiB 단회 대조도 일치 1줄과 같은 진단을 반환했습니다.
64 MiB는 15,254.24 ms와 89.05 MiB, 256 MiB는 59,978.23 ms와
89.92 MiB였습니다. 수치는 공유 리소스와 프로세스 메모리를 포함한 최대 RSS입니다.

다른 후보에서 검증 한도에 도달한 뒤 `아니다면`을 `아니라면`으로 복구한
복합 질의의 줄 집계, 원문 범위, 상세 근거를 검증했습니다. UTF-8의 NFC·NFD
대조에서 양성 및 음성 네 입력을 각각 실행했고 기존 반환과 상태를 보존했습니다.

[1–16 MiB의 입력 해시와 개별 관측](assets/settled-recovery.json) ·
[64·256 MiB의 개별 관측](assets/settled-recovery-large.json)

## 전체 줄 출력의 할당 관측

256 MiB Raw 일반 출력의 첫 조각을 받은 뒤 파이프 읽기를 잠시 멈추고
`MallocStackLogging`을 켠 실행을 조사했습니다. 후보의 `MatchSink` 호출
스택에서 268,451,840바이트의 원문 레코드 할당이 살아 있었습니다.
성분 자원과 가장 큰 두 Full POS 할당은 각각 37,322,752바이트,
7,602,176바이트, 5,603,328바이트였습니다. 같은 시점의 `vmmap`은
물리 점유량 730.3 MiB와 할당기에서 비어 있다고 분류한 재할당 영역 364.5 MiB를
보고했습니다. 할당 영역은 살아 있는 Rust 객체의 크기와 별도로 집계됩니다.
[할당 관측과 원문 해시](assets/plain-line-allocations.json)

```sh
scripts/benchmark-run.sh run --name settled-recovery -- \
  node docs/benchmarks/assets/precise-candidate-stream.mjs BASELINE CANDIDATE RESOURCE_DIR settled-recovery
scripts/benchmark-run.sh run --name settled-recovery-large -- \
  node docs/benchmarks/assets/precise-candidate-stream.mjs BASELINE CANDIDATE RESOURCE_DIR settled-recovery-large
scripts/benchmark-run.sh run --name p1-plain-allocations -- \
  node docs/benchmarks/assets/plain-line-output-audit.mjs BASELINE CANDIDATE RESOURCE_DIR profile
```
