# 정밀 검증의 선택적 해석 반환

기준 검색 로직은 `d4de1044e379625c2e2d166f66b11875de9a969a`입니다. 두 빌드는
동일한 2.0 성분 자료(`fb094e7244de83f88f76c1fa9e58491866048bb9d91c1ec6e1663c5c1e5bf1e4`),
Full POS, 보강 용언과 문형을 사용했습니다. Apple M1 Max, macOS 26.6.2,
Node.js 26.11.1의 배포 설정에서 측정했습니다.

```sh
scripts/benchmark-run.sh run --name precision-details -- \
  node docs/benchmarks/assets/2026-12-03-precision-details/measure.mjs \
  BASELINE_PACKAGE CANDIDATE_PACKAGE
```

입력은 마크다운 11,520바이트입니다. SHA-256은
`d307a05ba6d21ba7df3ea7e1c7695390e8f35ec6f9e949591d18ff4bf68797d5`입니다.
`v:보내다`를 Precise와 Text로 실행했습니다. 워밍업 1회 뒤 호출 순서를 교대하여
각 5회 측정했습니다.

| 실행 | 반환 건수 | 중앙값(ms) | 최솟값–최댓값(ms) |
| --- | ---: | ---: | ---: |
| 기준 간결 반환 | 480 | 8.240 | 7.976–9.594 |
| 후보 간결 반환 | 480 | 7.687 | 7.484–19.420 |
| 후보 상세 반환 | 480 | 15.524 | 14.197–20.314 |

간결 반환 배열과 상태는 두 빌드에서 같았고, 상세 반환의 일치 범위 480개도
동일했습니다. Markdown 강조로 분리된 목적어 조각을 이어 읽으면 `책을`입니다.
상세 반환에는 후보 해석과 원문 좌표를 투영하는 비용이 포함됩니다.
