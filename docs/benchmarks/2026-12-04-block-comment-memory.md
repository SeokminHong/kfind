# 긴 블록 주석 본문의 작업 메모리

줄 단위 질의에서 블록 주석의 독립 문장 경계를 확인한 뒤, 여백이 제거된 본문과 좌표 매핑을 배치별로 만들고 사용한다. 중첩 구분자가 있는 경우 각 범위의 원문 위치를 유지한다.

M1 Max, macOS 26.6.2, rustc 1.97.0 release, Node.js 26.11.1에서 `18e71e6b24c993cd2f627b5d1e4ce2627e07eeca`와 이 변경을 비교했다. 사전, 성분 및 보강 용언 자료는 동일하다. 새 프로세스에서 `--comments --max-gap 8 'n:사용자 v:검증하다'`를 교대로 실행하고 예열 1회 뒤 5회 결과의 중앙값을 구했다. 입력별 전체 JSONL 해시와 220,000줄의 집계가 같았다.

| 입력 | 경과 시간(ms) 기준 → 후보 | 최대 RSS(MiB) 기준 → 후보 |
| --- | ---: | ---: |
| 블록 주석 여백, 10,560,006바이트 | 1386.28 → 1385.98 | 112.59 → 82.53 |
| 중첩된 구분자, 10,560,019바이트 | 1384.54 → 1375.36 | 96.77 → 82.78 |

다른 줄의 마크업이 현재 문장을 바꿀 수 있거나 문장 경계가 길게 나타나지 않는 구간은 전체 주석 영역으로 처리한다.

```sh
node docs/benchmarks/assets/2026-12-04-structured-regions/measure.mjs \
  BASELINE_RELEASE_BINARY CANDIDATE_RELEASE_BINARY RESOURCE_DIRECTORY comments
```

[원래 측정값과 해시](assets/2026-12-04-structured-regions/comments.json)
