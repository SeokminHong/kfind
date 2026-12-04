# 평문 접두부의 후보 진행점

기준 코드는 main `91fa57aa0a75f569c9681c8a573374ecb9aedde2`, 후보 코드는
`2ff8c54d8282534dd39e1d430db52a9cb210f4aa`입니다.
두 코드를 `cargo build --locked --release -p kfind-cli`로 빌드했습니다.
Apple M1 Max, macOS 26.6.2, Rust 1.97.0과
[고정 리소스](2026-12-04-input-regions.md)를 사용했습니다.

Auto는 토큰 검증에서 탈락하는 앵커가 반복되는 행을 `n:사용자`로 검색했습니다.
Text는 구두점 없는 `사용자가 입력을 검증했다 `가 반복되는 행을
`n:사용자 v:검증하다`로 검색했습니다. 실행마다 stdin에서 전체 입력을 읽었고,
일치 줄은 Auto 0개, Text 1개였습니다. 빌드마다 한 번 예열한 뒤 새 프로세스를
번갈아 다섯 번 실행했습니다. 표는 측정값의 중앙값입니다.

| 범위 | 실제 읽기 (바이트) | 전체 시간 (ms) | 최대 RSS (MiB) | 종료 코드 |
| --- | ---: | ---: | ---: | ---: |
| Auto | 16,777,215 | 2,400.98 → 2,073.38 | 84.30 → 62.88 | 1 → 1 |
| Auto | 33,554,430 | 4,748.60 → 4,103.01 | 100.33 → 62.94 | 1 → 1 |
| Text | 16,777,188 | 3,098.89 → 375.74 | 85.55 → 63.59 | 2 → 0 |
| Text | 33,554,412 | 6,191.51 → 694.44 | 101.61 → 63.56 | 2 → 0 |

Text의 기준 빌드는 표현 경계가 미확정임을 표시했습니다. 후보는 원문을 보존하는
평문 접두부를 확인한 뒤 문맥과 다음 후보를 검증할 겹침만 남겼습니다.
[입력 SHA-256과 실행별 관측](assets/2026-12-04-local-delimiters/identity-frontier.json)

평문 뒤에 일반 일치, 강조된 일치와 CRLF 문단이 이어지는 경우 상세 출력과
집계의 줄 수 및 완료 상태를 대조했습니다. 시작점이 앞 구간에 있는 탈락 후보를
되살리지 않고, 뒤 구간의 표현 일치도 보존했습니다. NUL로 중단된 마지막 행의
집계와 NUL 위치도 비교했습니다.

## 재현

```sh
scripts/benchmark-run.sh run --name plain-identity-frontier -- \
  python3 docs/benchmarks/assets/2026-12-04-local-delimiters/identity_frontier.py \
  BASELINE CANDIDATE RESOURCE_DIR
```
