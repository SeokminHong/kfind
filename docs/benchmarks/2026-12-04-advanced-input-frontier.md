# 복구·정밀 요약 검색의 후보 진행점

기준 main `87ceb8ea85e515284d5f414b32c56200ca8db273`과 후보 코드
`b4f123bde1d7a958124e1eb9d0602a448f4f4b59`를
`cargo build --locked --release -p kfind-cli`로 각각 빌드했습니다.
Apple M1 Max, macOS 26.6.2, Rust 1.97.0과
[고정 리소스](2026-12-04-input-regions.md)를 사용했습니다.

단일 행을 stdin으로 읽고 `--raw --fuzzy --precise --count`로 집계했습니다.
빌드마다 1회 예열한 뒤 순서를 번갈아 새 프로세스로 5회 측정했습니다.
아래 시간과 최대 RSS는 중앙값입니다. 모두 입력 전체를 읽었습니다.

| 질의 | 실제 읽기 (바이트) | 일치 줄 | 전체 시간 (ms) | 최대 RSS (MiB) |
| --- | ---: | ---: | ---: | ---: |
| `n:사용자` | 4,194,291 | 0 | 901.76 → 829.50 | 85.55 → 81.89 |
| `n:사용자` | 16,777,215 | 0 | 3,363.64 → 3,039.10 | 97.47 → 81.81 |
| `adj:아니다` | 4,194,300 | 1 | 1,951.02 → 1,883.63 | 197.28 → 85.00 |

[입력 해시와 실행별 관측](assets/2026-12-04-local-delimiters/advanced-frontier.json)

음성 원문을 268,435,440바이트 파일로 확대해 빌드마다 한 번 검사했습니다.
두 실행은 0줄과 종료 코드 1을 반환했습니다. 최대 RSS는 338.91 → 83.17 MiB,
전체 시간은 53,490.42 → 48,949.49 ms였습니다.

정상 명사·복구 용언·대안 질의를 NFC와 NFD에서 Fuzzy, Precise 및 두 기능의
조합으로 실행했습니다. 첫 읽기 경계의 앞뒤와 중간에 대상이 배치된 18개 조합에서
집계와 상세 JSON의 원문 범위 및 종료 코드가 일치했습니다.
복구 리소스가 부족한 경로에서는 진행점을 보류하고 뒤 입력을 함께 검사합니다.
[대용량과 경계 검증 관측](assets/2026-12-04-local-delimiters/advanced-frontier-audit.json)

## 재현

```sh
scripts/benchmark-run.sh run --name advanced-frontier -- \
  python3 docs/benchmarks/assets/2026-12-04-local-delimiters/advanced_frontier.py \
  BASELINE CANDIDATE RESOURCE_DIR
```

대용량 검증은 같은 17바이트 음성 원문을 268,435,440바이트까지 반복한 파일에서
실행합니다. stdin 위치 대신 읽은 원문의 파일 크기를 기록합니다.
