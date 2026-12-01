# DB 검색 통합의 npm 배포와 후보 조회

2026-12-01 macOS 26.6.2 arm64, Apple M1 Max, Rust 1.97.0, Node.js 26.11.1,
`node:sqlite` 3.53.4에서 측정했습니다. 기준은 `9c14f9e2`, 참조 예제는
`578420ce`의 FTS를 사용합니다. 기존 [Rust Untagged Smart 측정](2026-12-01-untagged-smart-retrieval.md)을
corpus 및 질의 기준선으로 사용했습니다. Node 자체 비교는 같은 Engine과 matcher를
쓰는 SQLite 스캔과 field별 FTS로 나눴습니다.

## 패키지와 리소스

같은 npm 패키지의 정적 asset에 full POS 4,374,674 byte를 추가했습니다.
전용 resource package는 전체 설치 용량을 줄일 수 있지만 버전 고정과 별도
의존성을 요구합니다. 기존 GitHub Release의 버전 고정 아카이브도 Rust 빌드 없이
사용할 수 있지만 별도 다운로드와 추출이 필요합니다. 호출자 호스팅은 배포
경로와 캐시 정책을 직접 제어할 수 있습니다. npm asset은 세 리소스를 한 버전으로
설치하는 일반 검색 경로에 적용합니다. 브라우저는 앱이 요청한 파일만 전송합니다.

| npm tarball | 압축 byte | 파일 합계 byte |
| --- | ---: | ---: |
| 기준 소스 빌드 1.1.0 | 13,446,285 | 42,526,354 |
| 1.2.0-rc.1 후보 | 15,139,572 | 46,906,226 |

압축 크기는 12.6% 증가했습니다. Vite 브라우저 산출물의 full POS와 component는
각각 4,374,674와 37,321,433 byte의 content-hashed 파일이었습니다.
별도 2,539,130 byte WASM은 형태 검색 코드를 담습니다. Vite 8과
`vite-plugin-wasm`에서 최적화된 번들을 실제 Chrome으로 열어 초기화, CandidatePlan
및 이모지 뒤 원문 span 강조를 확인했습니다. TypeScript 6.0.3 strict 검사도 통과했습니다.

별도 Node 소비자의 RC 초기화는 새 process 1회 워밍업 후 5회 중앙값으로,
asset 읽기 5.46 ms, `Kfind.withResources` 216.12 ms, peak RSS 196.16 MiB였습니다.
RSS에는 Node 런타임, asset byte와 WASM 메모리가 포함되며 실측 범위는
195.75–197.69 MiB였습니다. 읽기 시간은 OS page cache 조건입니다.
Component는 schema 5와 header `1.2.0-rc.1`, SHA-256
`dc8e5b15c8be4f31ac2671cfcd0205e801b5ecd16b97f8caef725370aace77c6`를 확인했습니다.
Full POS는 schema 1, SHA-256 `83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0`입니다.
RC는 1.1.0 component를 버전 오류로 거부했고 package에서 MIT, Apache-2.0,
CC BY-SA 2.0 KR 고지를 확인했습니다.

## SQLite 참조 예제

같은 doc ID 1–10,000과 1–100,000, 5,657,442와 55,714,498 원문 byte를 사용했습니다.
DB SHA-256 및 원본 corpus는 이전 보고서와 같습니다. 10만 DB의 설치·갱신 실험용
음수 ID 행은 제외했습니다. 모든 행을 body 검색 권한이 있는 하나의 tenant에
배치하고 인덱스를 메모리 SQLite에 구축했습니다. 1만 행은 동일 1.1.0 matcher,
10만 행은 RC를 설치해 실행했습니다.

아래 검색 시간은 워밍업 1회 뒤 같은 process에서 질의별 반복 5회의 중앙값입니다.
계획 변환, 바인딩, 원문 읽기와 WASM 검증, 일치 수집을 포함합니다. 같은 matcher의
문서, 원문·atom span과 provenance를 매번 대조했습니다.

| 사용자 질의 | 계획 노드 | FTS 식 byte | 1만 Scan / Indexed ms | 10만 후보 행 | 10만 Scan / Indexed ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| 쿠버네티스 | 1 | 19 | 70.79 / 44.60 | 23,073 | 673.84 / 428.24 |
| 컨테이너 이미지 | 3 | 45 | 90.48 / 11.90 | 2,280 | 845.39 / 109.66 |
| 사용하다 | 54 | 251 | 160.71 / 124.04 | 31,249 | 1,549.29 / 1,186.14 |
| 만들다 | 151 | 1,164 | 72.21 / 10.60 | 2,881 | 732.30 / 105.05 |
| 리소스 관리 | 3 | 39 | 88.51 / 9.98 | 2,259 | 850.97 / 98.33 |
| 권한 확인하다 | 56 | 271 | 77.90 / 2.18 | 346 | 736.75 / 21.48 |
| API 서버 | 3 | 27 | 63.02 / 11.45 | 4,018 | 612.46 / 114.20 |
| 프로비저닝 | 1 | 19 | 36.71 / 4.55 | 2,070 | 355.62 / 37.63 |

기존 Node 예제는 40노드를 넘는 `사용하다`, `만들다`, `권한 확인하다`를
스캔했습니다. 새 예제는 세 질의를 FTS로 실행했으며 10만 행의 계획 변환 중앙값은
0.077, 0.100, 0.043 ms였습니다. Rust의 기존 10만 행 Indexed 수치는 각각
702.25, 63.96, 17.62 ms였습니다. 런타임과 storage 구성이 달라 이 두 환경의
숫자 차이는 라이브러리 회귀로 해석하지 않습니다.

| 행 | 구축 초 | INSERT / UPDATE / DELETE ms | 전체 peak RSS MiB |
| ---: | ---: | ---: | ---: |
| 10,000 | 4.01 | 0.139 / 0.153 / 0.064 | 416.44 |
| 100,000 | 41.13 | 0.144 / 0.445 / 0.067 | 776.16 |

구축은 process당 1회이며 갱신은 워밍업 1회 후 5회의 중앙값입니다. RSS는 메모리
SQLite의 원문과 posting, 일치 결과 대조를 포함합니다. 디스크의 구축·동시 갱신
비용은 이 측정 범위 밖입니다. 별도의 같은 1만 행 탐색에서 입력 gram을 FTS
content에도 저장했을 때 RSS는 487.41 MiB였고, contentless 설정에서는 416.44 MiB였습니다.

## 재현

```sh
pnpm --dir packages/kfind run pack:check
npm pack ./packages/kfind --ignore-scripts
# 별도 소비자 프로젝트에 tarball과 두 측정 파일을 복사합니다.
npm install /path/to/kfind-kfind-VERSION.tgz
/usr/bin/time -l node measure-sqlite.mjs /path/to/10000.db 10000 6
/usr/bin/time -l node measure-sqlite.mjs /path/to/100000.db 100000 6
```

측정 파일은 `tools/retrieval-prototype/measure-sqlite.mjs`와 `sqlite-index.mjs`입니다.
