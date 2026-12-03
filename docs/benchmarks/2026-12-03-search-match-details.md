# 검색 결과의 분석·복구 상세 비용

기준은 `f2ca5476fd81167879514eeace71848f86f37a16`의 검색 코드와 같은
npm 배포 프로파일이며 후보는 `39bee1566e92f2fae0aaf0191527f805eb40aa25`입니다.
Apple M1 Max, macOS 26.6.2, Node.js 26.11.1에서 [같은 기본 리소스](2026-12-03-default-resource-profile.md)를
사용했습니다. 스크립트가 각 입력과 SHA-256을 재현합니다.

```sh
scripts/benchmark-run.sh run --name kfind-20-search-details -- \
  node docs/benchmarks/assets/2026-12-03-search-match-details/measure.mjs \
  BASELINE/packages/kfind packages/kfind
```

Smart 4,000건, Fuzzy 400건, 마크업 주석의 Fuzzy+Precise 400건에서
기준, 후보 기본, 후보 상세의 좌표 및 완료 상태가 같았습니다. 후보 상세에서 형태
출처, 복구 표기 및 문맥 검증 근거를 확인했습니다. 네이티브 JSONL 테스트는 앞쪽 물리
줄과 이모지가 있는 원문에서 파일 기준 편집 범위를 확인합니다.

준비된 엔진과 매처에서 설정별 워밍업 1회 후 교대로 5회를 실행한 중앙값입니다.

| 입력 | 첫 결과 기준 / 후보 기본 / 후보 상세 ms | 전체 결과 기준 / 후보 기본 / 후보 상세 ms |
| --- | ---: | ---: |
| Raw Smart | 0.072 / 0.065 / 0.070 | 45.116 / 28.881 / 51.528 |
| Raw Fuzzy | 8.733 / 8.380 / 8.396 | 9.306 / 8.794 / 10.253 |
| 주석 Fuzzy+Precise | 0.181 / 0.160 / 0.161 | 55.531 / 53.822 / 55.321 |

기본 Smart 전체 반환은 36.0% 짧아졌습니다. 상세 반환은 물리적 편집과
형태 출처를 기록하며 밀집 Smart에서 51.5 ms였습니다. 고급 검증은 판정에 필요한
내부 분석을 수행한 뒤 상세 근거를 선택적으로 원문 좌표로 투영합니다.
