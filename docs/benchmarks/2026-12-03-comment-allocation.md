# 연속 줄 주석의 논리 영역 메모리

기준은 `949db9f952bda23582406fcc1c1365c9cc0ca468`입니다. Apple M1 Max,
macOS 26.6.2, Node.js 26.11.1, Rust 1.97.0에서 기본 native release를 빌드하고
[같은 Full POS·성분·보강 용언 리소스](2026-12-03-default-resource-profile.md)를
사용했습니다. 첫 1회 워밍업 후 새 프로세스로 기준과 후보 순서를 교대하여 5회
측정했습니다. 시간과 `/usr/bin/time -l`의 최대 RSS 중앙값입니다.

```sh
scripts/benchmark-run.sh run --name kfind-20-comment-allocation -- \
  node docs/benchmarks/assets/2026-12-03-comment-allocation/measure.mjs \
  BASELINE/target/release/kfind target/release/kfind DATA_DIR BASELINE/specs/matching.md
```

| 입력 | 시간 ms 기준 → 후보 | RSS MiB 기준 → 후보 | 반환 줄 |
| --- | ---: | ---: | ---: |
| 밀집 주석 파일, 15.12 MB | 1947.11 → 1943.88 | 139.41 → 86.95 | 280,000 |
| 희소 주석 파일, 18.52 MB | 950.80 → 992.95 | 149.55 → 89.91 | 35 |
| 밀집 주석 stdin | 1861.25 → 1915.52 | 137.80 → 86.23 | 280,000 |
| 희소 주석 4개 병렬 | 1043.04 → 1089.16 | 425.31 → 211.98 | 파일당 35 |
| 저장소 기술 사양 | 59.38 → 58.47 | 65.50 → 65.42 | 131 |
| 밀집 Markdown stdin, 14.00 MB | 1763.14 → 1763.94 | 84.34 → 84.20 | 280,000 |

여섯 입력의 상세 JSONL 전체 해시가 일치했습니다. 논리 문장과 원문 좌표를
배치 단위로 구성하면서 주석 입력의 최대 RSS가 38–50% 줄었습니다. 희소 파일과
병렬 실행은 약 4.4%, 밀집 stdin은 2.9% 시간이 늘었습니다. 디코딩 원문은
파일마다 유지되며 안전한 분할점을 확인하는 데 원문을 한 차례 읽습니다.
