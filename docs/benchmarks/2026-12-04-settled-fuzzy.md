# 긴 어절에서 복구 검증 한도와 원문 해제

기준 코드 `ea591dcc8d50bdd9c69103278695a26cd75a1a61`과 후보 코드
`65e13cbb833f83e815334daad21de70e98d3e5d8`를 비교했습니다. 두 빌드 모두
`cargo build --locked --release -p kfind-cli`를 사용했습니다. 환경은 Apple M1 Max,
macOS 26.6.2, Rust 1.97.0, Node.js 26.11.1이고 리소스는
[지역 입력 측정의 고정 리소스](2026-12-04-input-regions.md)와 같습니다.

`아니다면`에 `가` 256개와 스페이스를 붙인 781바이트 어절을 줄바꿈 없이
반복했습니다. 파일에서 `adj:아니다`를 `--fuzzy --count`로 검색했습니다.
Raw에는 `--raw`를 지정했습니다. 두 빌드의 일치 줄 수 0, `verification-limit`
진단과 종료 코드 2가 일치했습니다. 4·16 MiB는 빌드마다 한 번 예열한 뒤
순서를 번갈아 다섯 번 실행한 중앙값입니다. 64·256 MiB는 단회 관측입니다.

| 범위 | 입력 (MiB) | 전체 시간 (ms) | 최대 RSS (MiB) |
| --- | ---: | ---: | ---: |
| Raw | 4 | 384.03 → 250.04 | 67.09 → 65.69 |
| Raw | 16 | 1,398.33 → 840.96 | 86.81 → 66.08 |
| Raw | 64 | 5,458.71 → 3,162.85 | 134.69 → 65.95 |
| Raw | 256 | 21,472.00 → 13,040.07 | 326.77 → 65.97 |
| Auto | 16 | 1,430.70 → 1,138.96 | 86.88 → 65.92 |
| Auto | 64 | 5,688.09 → 4,387.83 | 135.00 → 66.06 |

Raw, Auto, Text에서 복구 앵커가 있는 평문 접두부의 진행점을 확인했습니다.
별도 CLI 대조는 접미부의 Markdown과 NUL, UTF-8 및 UTF-16LE BOM, Fuzzy
선택 여부를 조합한 48개 실행의 줄 집계와 종료 코드, 진단을 비교했습니다.

[Raw 관측과 입력 해시](assets/settled-fuzzy.json) ·
[Auto 관측과 입력 해시](assets/settled-fuzzy-auto.json)

```sh
scripts/benchmark-run.sh run --name fuzzy-window-frontier -- \
  node docs/benchmarks/assets/precise-candidate-stream.mjs BASELINE CANDIDATE RESOURCE_DIR settled-fuzzy
scripts/benchmark-run.sh run --name fuzzy-window-frontier-auto -- \
  node docs/benchmarks/assets/precise-candidate-stream.mjs BASELINE CANDIDATE RESOURCE_DIR settled-fuzzy-auto
```
