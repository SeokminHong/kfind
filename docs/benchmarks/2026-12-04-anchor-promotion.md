# 다수 앵커 질의의 자동자 초기화

Canonical 1,000건을 실행한 Native 호출 스택에서 902개 검색 샘플 중 202개가 복구 앵커 자동자 초기화 경로에 있었다. 복구 앵커가 많으면 짧은 문장 한두 개만으로도 기존 검색 비용 기준에 도달했다. 자동자 생성 비용도 앵커 수에 따라 늘어나므로 앵커 수가 큰 계획에서는 실제 입력을 일정량 처리한 뒤 자동자를 구성하고, 그 전에는 같은 앵커를 직접 검색한다.

기준은 `fa15f7891b56338a5524ca986c559ad488b81505`의 코드다. M1 Max, macOS 26.6.2, rustc 1.97.0 release에서 같은 사전과 문형 자료를 사용했다. 예열 1회 후 새로운 프로세스 5쌍에서 실행 순서를 교대로 바꿨다. 각 프로세스에서 먼저 1,000개를 한 번씩 컴파일하고 검색했다. 같은 매처를 두 번째 검색에 재사용했다.

| 정책 | 컴파일 p95(µs) 기준 → 후보 | 준비된 p50(µs) 기준 → 후보 | 준비된 p95(µs) 기준 → 후보 | 준비된 p99(µs) 기준 → 후보 |
| --- | ---: | ---: | ---: | ---: |
| Smart | 128.8 → 129.3 | 3.33 → 3.38 | 28.79 → 29.04 | 43.42 → 42.67 |
| Fuzzy+Precise 문형 | 871.3 → 906.6 | 12.96 → 14.21 | 104.00 → 91.38 | 1820.42 → 146.88 |

고급 검색 p99는 91.9% 줄고 중앙값은 9.6% 늘었다. 최대 RSS 중앙값은 Smart 101.44→101.50 MiB, 고급 385.78→383.69 MiB였다. 각 정책의 전체 UTF-8 반환 및 검증 상태의 해시가 같았다. 고급 검색은 양쪽 모두 974/1,000건에서 검증을 완료했다. 준비된 지연 시간에는 첫 컴파일과 자원 초기화를 포함하지 않는다. 표준 Canonical의 겹침 채점과 계약 검토는 [원래 통합 보고서](2026-12-03-kfind-2.0-main-integration.md#품질)의 조건을 사용한다.

```sh
node docs/benchmarks/assets/2026-12-04-search-integration/canonical.mjs \
  docs/benchmarks/assets/2026-12-03-main-integration/observations.tar.gz \
  RESOURCE_DIRECTORY BASELINE_SEARCH_WORKLOAD CANDIDATE_SEARCH_WORKLOAD
```

[원래 측정값과 리소스 해시](assets/2026-12-04-search-integration/anchor-promotion.json)
