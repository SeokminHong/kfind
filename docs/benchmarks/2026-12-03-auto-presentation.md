# Auto의 표현 배치와 결과 제한

기준 검색 로직은 `d4de1044e379625c2e2d166f66b11875de9a969a`입니다. Apple
M1 Max, macOS 26.6.2, Rust 1.97.0에서 두 release 실행 파일이 같은 2.0 Full POS,
성분 자료 `fb094e7244de83f88f76c1fa9e58491866048bb9d91c1ec6e1663c5c1e5bf1e4`,
보강 용언과 문형을 읽습니다. 별도 프로세스 예열 1회 뒤 기준과 후보 순서를 교대해
5회 측정했습니다. 표에는 밀집 입력별 전체 소요 시간과 최대 RSS의 중앙값을 표시합니다.

| 입력 | 동작 | 시간 기준 → 후보(ms) | 최대 RSS 기준 → 후보(MiB) |
| --- | --- | ---: | ---: |
| Markdown 9.00 MB | count 180,000건 | 1759.806 → 1795.645 | 250.59 → 84.25 |
| Markdown 9.00 MB | quiet | 1566.202 → 138.593 | 250.80 → 79.48 |
| 줄 주석 9.72 MB | count 180,000건 | 1601.135 → 1694.216 | 251.94 → 84.38 |
| 줄 주석 9.72 MB | quiet | 1605.345 → 140.845 | 252.38 → 80.81 |

전체 개수 집계는 Markdown에서 2.0%, 줄 주석에서 5.8% 길어졌습니다. 최대 RSS는
두 입력에서 약 66% 줄었습니다. quiet는 후속 배치의 검증을 생략하며 전체 원문은
디코더에서 읽습니다. 5,000줄을 별도로 검색한 JSONL 결과는 두 버전에서 바이트 단위로
같았습니다. Rust 회귀 검사는 2,000줄 양쪽 형식에서 복구 편집의 원문 좌표와 첫 결과를
확인합니다.

```sh
scripts/benchmark-run.sh run --name auto-presentation -- \
  node docs/benchmarks/assets/2026-12-03-auto-presentation/measure.mjs \
  BASELINE_BINARY CANDIDATE_BINARY DATA_DIR
```

스크립트는 두 입력과 반환의 SHA-256 및 모든 관측값을 출력합니다.
