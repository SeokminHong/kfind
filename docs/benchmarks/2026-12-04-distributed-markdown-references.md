# 분산 참조 정의가 있는 Markdown의 메모리

줄에서 닫힌 단순 참조 링크와 빈 줄로 구분된 참조 정의가 있는 문서는 정의를 한 번 읽고 독립된 본문 배치에 공유한다. 참조 정의는 원래 문서 순서로 처리한다. 전체 파서와 배치 경로의 전체 JSONL 해시를 비교했다.

`18e71e6b24c993cd2f627b5d1e4ce2627e07eeca`와 이 보고서에 포함된 변경을 M1 Max, macOS 26.6.2, rustc 1.97.0 release, Node.js 26.11.1에서 비교했다. 두 바이너리는 동일한 Full POS, 성분 및 보강 용언 자료를 사용했다. 양쪽을 한 번씩 예열한 뒤 새 프로세스 5쌍에서 실행 순서를 교대로 바꿨다. 질의는 `--text --max-gap 8 'n:사용자 v:검증하다'`다.

| 입력 | 크기(바이트) | 반환 줄 | 경과 시간(ms) 기준 → 후보 | 최대 RSS(MiB) 기준 → 후보 |
| --- | ---: | ---: | ---: | ---: |
| 중간과 끝에 정의 | 10,960,036 | 205,000 | 1472.85 → 1434.48 | 382.88 → 83.67 |
| 끝에 정의 | 11,070,020 | 205,000 | 1398.61 → 1433.65 | 83.89 → 83.81 |

표는 중앙값이다. 분산 정의 입력에서 최대 RSS는 78.1% 줄었다. 끝에 정의가 모인 입력은 전체 경과 시간이 2.5% 늘었다. 여러 줄에 이어지는 정의나 배치의 독립성을 확인할 수 없는 블록은 전체 표현 영역으로 처리한다.

```sh
node docs/benchmarks/assets/2026-12-04-structured-regions/measure.mjs \
  BASELINE_RELEASE_BINARY CANDIDATE_RELEASE_BINARY RESOURCE_DIRECTORY references
```

[원래 측정값과 해시](assets/2026-12-04-structured-regions/references.json)
