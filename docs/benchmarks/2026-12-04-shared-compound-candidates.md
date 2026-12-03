# 반복 질의 단위의 후보 배열 공유

기준은 `18e71e6b24c993cd2f627b5d1e4ce2627e07eeca`, 후보는
`91be570b78ac0b257171c3f48ec3a16bc6de9f89`입니다. Apple M1 Max의 macOS
26.6.2(25G83), Node.js 26.11.1, Rust 1.97.0, wasm-pack 0.15.0에서
Node.js release WASM을 비교했습니다. WASM SHA-256은 기준
`a4eb03e49d10bba26c2c401bb4e32392daaeed86fc312e6c784d1c776b2402b4`,
후보 `96f88d73a22b7f318f3aa7d7c362b28299e74ea2184e5680c88a82e6772bbecc`입니다.
[2.0 통합 검색 평가](2026-12-03-kfind-2.0-main-integration.md)와 같은 Full POS,
compact component 및 보강 용언을 사용했습니다.

## 준비한 매처의 실행 시간

같은 [복합 질의 평가](2026-12-03-compound-search.md)의 42개 작업을 두 빌드에서
실행했습니다. 42/42개에서 전체 검색과 첫 1개·16개 반환의 범위, 순서와 상태가
같았습니다. 두 빌드에 같은 자료를 주입한 이 비교에서는 통사 정밀 프로필로
측정했습니다. 아래 값은 워밍업 1회 뒤 5회 중앙값(ms)입니다.
[회차별 기록](assets/2026-12-04-shared-compound-candidates/observations.json)에는
입력 및 반환 해시와 각 작업의 준비 시간도 포함합니다.

| Fuzzy+Precise 작업 | 반환 수 | 첫 1개 ms | 첫 16개 ms | 전체 ms |
| --- | ---: | ---: | ---: | ---: |
| 반복 명사 1개, 밀집 | 280 | 0.69→0.69 | 0.71→0.70 | 1.13→1.13 |
| 반복 명사 24개, 밀집 | 280 | 18.77→13.14 (−30.0%) | 20.17→14.21 (−29.5%) | 49.54→37.75 (−23.8%) |
| 반복 명사 24개, 희소 | 2 | 0.57→0.52 | 1.00→0.91 | 0.99→0.91 |
| 괄호 대안 | 4,000 | 22.91→22.81 | 22.94→22.86 | 45.85→44.16 |
| 조사·용언 | 1,300 | 32.61→30.85 | 32.69→30.89 | 73.82→69.06 |

## 공개 npm 프로필의 메모리

공개 `createKfind`의 통사·문형 프로필로 밀집 입력을 검색했습니다. 구간별로
새 Node.js 프로세스 5개에서 워밍업과 측정을 각 1회 실행했습니다. 최대 RSS는
프로세스 전체를, WASM 크기는 측정 직후의 선형 메모리를 나타냅니다.
[회차별 메모리와 반환 해시](assets/2026-12-04-shared-compound-candidates/memory.json)
에 원본을 기록했습니다.

| 작업 | 시간 ms 중앙값 | 최대 RSS MiB 중앙값 | WASM MiB 중앙값 |
| --- | ---: | ---: | ---: |
| 2 atom 첫 1개 | 3.57→3.55 | 222.05→222.17 | 64.69→64.69 |
| 2 atom 전체 | 5.27→5.27 | 227.37→226.61 | 64.69→64.69 |
| 24 atom 첫 1개 | 22.06→17.66 | 244.03→232.62 | 74.38→66.00 |
| 24 atom 전체 | 55.15→42.57 | 278.09→267.66 | 74.38→66.00 |

```sh
node docs/benchmarks/assets/2026-12-03-compound-search/measure.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE RESOURCE_DIR
node docs/benchmarks/assets/2026-12-04-shared-compound-candidates/memory.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE
```
