# 브라우저 검색 자료의 지연 적재

기준은 `18e71e6b24c993cd2f627b5d1e4ce2627e07eeca`, 후보는
`d20129f2f1c6e79b32e75be8ab501f86615b92ac`입니다. Apple M1 Max의 macOS
26.6.2(25G83), Node.js 26.11.1, Rust 1.97.0, wasm-pack 0.15.0, Vite 8.1.4,
Chrome 158.0.8127.89에서 측정했습니다. 브라우저 창은 1,280×720 CSS px,
DPR 1이며 로컬 HTTP는 압축을 적용하지 않았습니다. 양쪽에서 같은 [검색 자료
프로필](2026-12-04-precision-observation.md)을 썼습니다.

별도 컨텍스트에서 npm ES 모듈을 불러오고 엔진을 생성한 뒤 Literal, Exact,
Fuzzy+Precise 순서로 실행했습니다. 제품별 첫 실행을 워밍업으로 사용하고,
측정 5회마다 제품 실행 순서를 번갈아 바꿨습니다. 검색 정책별로 일치 개수와
복구 여부를 확인했습니다. [회차별 네트워크·작업 시간](assets/2026-12-04-async-search-resources/observations.json)에
실제 HTTP 전송량과 각 장기 작업의 시작 시각을 기록했습니다.

| 브라우저 작업 | 기준 ms 중앙값 [최소, 최대] | 후보 ms 중앙값 [최소, 최대] | 기준→후보 원본 다운로드 |
| --- | ---: | ---: | ---: |
| WASM 모듈 불러오기 | 22.1 [21.0, 23.3] | 21.2 [20.2, 21.7] | 6,531,468→6,538,458 B |
| 엔진 생성 | 51.1 [50.6, 53.2] | 18.6 [18.2, 18.7] | 43,420,761→0 B |
| 첫 Literal 검색 | 15.6 [15.2, 15.7] | 15.3 [14.9, 15.5] | 0→0 B |
| 첫 Exact 검색 | 49.1 [48.6, 49.6] | 59.1 [58.8, 59.8] | 0→4,418,224 B |
| 첫 Fuzzy+Precise 컴파일 | 170.2 [167.3, 173.2] | 279.7 [277.1, 282.1] | 0→39,002,537 B |
| 준비한 Fuzzy+Precise 첫 검색 | 12.5 [12.4, 12.8] | 12.2 [12.1, 12.3] | 0→0 B |
| Fuzzy+Precise 재컴파일 | 0.6 [0.5, 0.7] | 0.7 [0.6, 0.7] | 0→0 B |

엔진 생성과 첫 Literal까지의 중앙값 합계는 66.7→33.9 ms이며, 검색 자료
43.42 MB를 건너뜁니다. 첫 Exact까지는 Full POS와 보강 용언 4.42 MB를
받습니다. 첫 고급 질의의 지연에는 성분·문형 자료 전송과 검증이 포함됩니다.
전체 단계에서 가장 긴 메인 스레드 작업의 중앙값은 271→164 ms였습니다.
후보에서도 성분 자료 설치 중 161–165 ms 작업이 관측됐습니다.

Node.js에서는 npm tarball 설치 후 Literal을 자료 없이 실행하고, Exact 자료 누락과
재시도, 성분·문형 설치 전후, 준비한 매처와 일회성 검색의 결과를 검증했습니다.
브라우저 패키지에서는 두 질의가 동시에 요청한 자료를 한 번씩 읽는 것을 확인했습니다.

## 재현

[측정 페이지와 수집기](assets/2026-12-04-async-search-resources/)를 두 Vite
작업 폴더에 복사합니다. 각각 기준·후보 npm 패키지를 설치하고 저장소의
`scripts/fixtures/npm-spa/vite.config.mjs`로 빌드합니다. 기준은 `8134`,
후보는 `8135`에서 정적 HTTP로 제공한 뒤 격리한 Chrome에서 수집합니다.

```sh
playwright-cli -s=kfind-resource-benchmark open about:blank --browser chrome
playwright-cli -s=kfind-resource-benchmark run-code --filename docs/benchmarks/assets/2026-12-04-async-search-resources/collect.cjs
playwright-cli -s=kfind-resource-benchmark close
playwright-cli -s=kfind-resource-benchmark delete-data
```
