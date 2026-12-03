# 연속 주석 조용한 검색의 조기 종료

기준은 `442d50f32489b30dbf8f3ac417daac41b6aab0be`, 제품 후보는
`fa8dfbe042ed61be8cde42bd11bc8f0bfdb721ef`입니다. Apple M1 Max, macOS
26.6.2, Rust 1.97.0 native release, Node.js 26.11.1에서 같은 lexicon, compact
component, 보강 용언 데이터를 사용했습니다.

```sh
scripts/benchmark-run.sh run --name kfind-20-comment-quiet -- \
  node docs/benchmarks/assets/2026-12-03-comment-quiet/measure.mjs \
  BASELINE/target/release/kfind target/release/kfind DATA_DIR
```

스크립트가 입력·해시를 재현하고 각 실행의 종료 코드와 빈 stdout을 검사합니다.
16,320,054바이트 파일은 320,000개의 줄 주석과 하나의 마크업 표현으로 구성했습니다.
파일과 stdin 중간 입력은 같은 원문이며 SHA-256은
`0407a55b7b0c004035fa39eea1e2dc2d36ac62b146a63f2f2d8b07d19c8e8cc2`입니다.
새 프로세스 1회 워밍업 후 기준과 후보 순서를 교대하여 5회 측정했습니다. 경과 시간과
`/usr/bin/time -l`의 최대 RSS 중앙값입니다.

| 입력 | 시간 ms 기준 → 후보 | 최대 RSS MiB 기준 → 후보 |
| --- | ---: | ---: |
| 중간 일치 파일 | 184.45 → 140.91 | 137.28 → 65.08 |
| 중간 일치 stdin | 189.62 → 142.79 | 134.97 → 63.72 |
| 첫 줄 일치 | 123.70 → 53.03 | 132.84 → 65.25 |
| 일치 없음 | 214.08 → 226.91 | 129.92 → 64.42 |
| 주석처럼 보이는 문자열 리터럴 | 52.16 → 53.07 | 63.83 → 63.31 |

일치 없는 긴 입력의 전체 탐색은 6.0% 길어졌고 최대 RSS는 50.4% 감소했습니다.
회귀 테스트에서 중간 일치 뒤의 reader 호출은 오류를 내도록 구성했습니다. 일치를 찾은 실행이
성공해 뒷부분을 읽기 전에 멈추는 동작을 확인했습니다. 블록 주석과 여러 줄에 걸치는 마크업은
문맥을 보존하는 기존 영역 탐색을 사용합니다.
