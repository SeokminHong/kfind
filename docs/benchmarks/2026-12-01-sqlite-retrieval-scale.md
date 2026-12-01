# SQLite 외부 원문 검색 규모와 계획 비용

기준 d864f6d0, 후보 d83a2109를 macOS 26.6.2 arm64, Apple M1 Max,
Rust·Cargo 1.97.0과 bundled SQLite 3.54.1 release에서 비교했습니다.
앵커 표현, 형태 matcher와 최종 결과 계약은 두 실행에서 같습니다.

## Corpus와 실행

[Kubernetes 한국어 문서 541개](https://github.com/kubernetes/website/tree/11ed97b8bc76e86d4b5ed330ad27df67ec2b2b8b/content/ko/docs)를
고정 revision에서 가져왔습니다. 원문은 [CC BY 4.0](https://github.com/kubernetes/website/blob/11ed97b8bc76e86d4b5ed330ad27df67ec2b2b8b/LICENSE)입니다.
줄·문단·전체 파일을 선택하고 큰 경우에는 순환 샘플링했습니다. 8행 중 1행은
NFD이고 문서 본문의 영문과 코드가 포함됩니다. 희소 질의에는 997행 간격으로
별도 고정 문자열을 삽입했습니다.

| 행 | 길이 | 원문 MiB | 원본 단위 수 | JSONL SHA-256 |
| ---: | --- | ---: | ---: | --- |
| 1,000 | 긴 파일 | 8.33 | 540 | `d6042ec91e050b4c424e528401422a3accbdd6eac4dbf2c1364d5fe421578da0` |
| 10,000 | 문단 | 5.40 | 12,646 | `4891603c6827efdf8a5794a8dddf6dca329a58ef94da6f2e4884c8c7d1371c85` |
| 100,000 | 문단 | 53.13 | 12,646 | `607b6353d9b2e6be46ca99b957bae661658031a9252985391616c19a6b2edf31` |
| 1,000,000 | 짧은 줄 | 115.79 | 27,037 | `3e47a9ab3d9797903a5810f84ac27af18b0681e3344fea61d6c6d7e8c17740c1` |

```sh
cargo build -p kfind-sqlite --example scale --example managed_measure --release --features bundled --locked
node tools/retrieval-prototype/corpus.mjs "$korean_docs" "$rows" "$size" |
  /usr/bin/time -l target/release/examples/scale build "$db"
target/release/examples/scale read "$db" 2 32
KFIND_SCALE_PHASE_COSTS=1 target/release/examples/scale read "$db" 2 1
target/release/examples/scale parallel "$db" "$workers" 4
KFIND_SCALE_MIXED=1 target/release/examples/scale parallel "$db" "$workers" 4
```

검색은 새 process와 SQLite 연결로 시작했습니다. 첫 질의는 SQLite 자체 page
cache에 데이터가 없을 수 있으나 OS page cache를 비우지 않았습니다. 최초 실행과
반복 실행을 구분했으며 물리 디스크 cold-cache 결과는 이 범위에 포함되지 않습니다.
1 GiB 원문은 구축·재구축용 파일과 journal의 공간을 확보할 수 있는 별도 환경이 필요합니다.

## 구축과 규모

아래 구축·rebuild·개별 변경은 규모별 1회 탐색 측정입니다. 후보 조회 정답 대조는
질의별 ID, 원문·atom span, route와 provenance를 포함했습니다.

| 행 | DB MiB | 추가 인덱스 MiB | 구축 / rebuild 초 | INSERT / UPDATE / DELETE ms | peak RSS MiB |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 15.06 | 6.13 | 1.66 / 1.64 | 1.03 / 0.74 / 1.11 | 14.14 |
| 10,000 | 14.60 | 8.32 | 1.86 / 1.88 | 0.96 / 0.91 / 0.61 | 12.33 |
| 100,000 | 125.90 | 63.66 | 19.74 / 20.15 | 2.46 / 1.17 / 0.70 | 12.92 |
| 1,000,000 | 342.63 | 197.03 | 57.77 / 56.46 | 2.38 / 1.24 / 1.24 | 11.61 |

100만 행 희소 질의의 반복 탐색은 CTE 1.70 ms, 직접 스캔 341.65 ms였습니다.
10만 행 문단에서 같은 질의는 CTE 0.20 ms, 스캔 98.04 ms였고, 흔한
`v:하다`는 CTE 2.388초, 스캔 2.255초였습니다.

## 같은 1만 행에서의 전략 비교

fresh process 워밍업 1회 뒤 다섯 process의 질의별 반복 실행 중앙값입니다.
후보 계획 생성, 희소도 조회를 포함한 백엔드 계획, SQL prepare, 행 조회, matcher,
결과 수집이 들어 있습니다. 비교의 `factor`는 동일하게 인코딩된 조건을 중복 제거한
실험이고, 제품 `adapter`는 단순한 경우 MATCH, 깊은 교대 그룹에서는 CTE를 사용합니다.

| 질의 | 스캔 | 제품 adapter | 첫 gram Boolean | 모든 gram | 처음·마지막 | 희소 1개 | 희소 2개 | factor |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 희소 literal | 9.862 | 0.045 | 0.049 | 0.297 | 0.064 | 0.460 | 0.473 | 0.048 |
| 쿠버네티스 | 19.404 | 9.690 | 9.659 | 10.038 | 9.964 | 10.188 | 10.304 | 9.710 |
| 다 | 29.248 | 31.078 | 31.027 | 30.508 | 30.686 | 30.984 | 30.570 | 30.132 |
| 하다 | 237.155 | 240.326 | 242.674 | 245.566 | 244.425 | 247.226 | 247.826 | 240.683 |
| 그룹 구 | 55.590 | 23.848 | 28.989 | 36.258 | 29.606 | 33.584 | 34.673 | 24.238 |
| API | 10.601 | 3.421 | 3.412 | 3.412 | 3.422 | 3.474 | 3.474 | 3.420 |

지연시간 단위는 ms입니다. 희소 gram은 FTS5 vocab을 질의마다 읽고 같은 질의의
통계 조회를 공유했습니다. 희소성 조회 비용과 후보 검증을 합친 결과가 여러 질의에서
더 비쌌습니다. 현재 포맷과 첫 gram을 유지하고, 중복 term 제거와 단일 Boolean을
채택했습니다. 그룹 구의 기준 → 후보 p50은 30.036 → 25.285 ms, p95는
55.677 → 31.933 ms였습니다. prepare 중앙값은 0.215 → 0.013 ms,
SQL은 2,346 → 132 byte, 바인딩은 17 → 2개, VM step은 535,181 → 24,003이었습니다.
희소 질의 p50은 0.054 → 0.049 ms였고 흔한 `v:하다`는 257.379 → 255.804 ms였습니다.
측정 간 상위 지연 변동이 커서 p50과 내부 실행량을 함께 판단했습니다.

`KFIND_SCALE_PHASE_COSTS`는 별도 warm SQL probe로 FTS만 실행한 시간,
FTS와 원문 조회, 복사한 원문에 대한 matcher 시간을 각각 기록합니다. 제품 그룹 구의
반복 probe는 1,845행과 1,749,089 byte를 읽었고 각각 0.686, 1.986, 20.162 ms였습니다.
직접 스캔은 10,000행을 읽어 matcher에 48.216 ms가 들었습니다. 이 probe는
행 사본을 사용하므로 streaming end-to-end 시간과 합산하지 않습니다.

범위를 312행으로 좁혔을 때 `v:하다`의 별도 반복 탐색은 직접 스캔 6.612 ms,
CTE 20.610 ms, factor 10.914 ms였고 같은 범위의 그룹 구는
2.739, 5.435, 2.523 ms였습니다. 같은 문서 수라도 범위와 질의마다 비용이 달라
보편적인 문서 비율 threshold를 채택할 근거가 부족합니다.

## 동시 읽기와 쓰기

기존 4,096행 `v:걷다` 테스트를 기준·후보 순서를 바꿔 fresh process 5회 측정했습니다.
4개 연결 검색 중앙값은 기존 CTE 인덱스 397.8 → 새 인덱스 471.5 queries/s였고
직접 스캔은 761.7 → 776.1 queries/s였습니다. 10,000행 `v:하다`의 진단 probe도
같은 9,553행을 회수하면서 FTS ID 조회가 CTE 11.911 → factor 3.323 ms로 줄었습니다.
단일 MATCH가 처리하는 posting 합집합과 SQL 임시 집합의 제거가 관측된 비용 차이입니다.
검증할 원문 대부분이 남아 있어 인덱스 전체 시간이 스캔보다 계속 길 수 있습니다.

100,000행 `v:하다`의 탐색 실행은 연결당 4회입니다. 값은 CTE / 단일 Boolean /
스캔 순서의 queries/s입니다. 혼합은 WAL에서 읽기와 동시에 질의와 일치하지
않는 문서 한 건을 반복 수정했습니다.

| 연결 | 읽기 전용 | 읽기·쓰기 혼합 |
| ---: | ---: | ---: |
| 1 | 0.42 / 0.44 / 0.44 | 0.41 / 0.43 / 0.44 |
| 2 | 0.75 / 0.78 / 0.79 | 0.74 / 0.78 / 0.76 |
| 4 | 1.36 / 1.41 / 1.43 | 1.38 / 1.42 / 1.51 |
| 8 | 2.27 / 2.42 / 2.52 | 2.53 / 2.52 / 2.42 |

4개 읽기 연결에서 SQLite `temp_store=MEMORY`를 강제한 CTE는 1.37 queries/s로
기본 설정 1.36과 가까웠습니다. 이 실행에서는 디스크 임시 저장을 주된 병목으로
지목할 증거가 없었습니다. 실행기에는 `KFIND_SCALE_TEMP_MEMORY`로 같은 조건을 설정할 수 있습니다.

기준 scale 실행기 SHA-256
`8679a6e59b13dcb584000d109014c3c2d02499b3cffb1dabb4ab0df6070a2880`,
후보 A/B 실행기
`e23e4b3357f1d61f7d57b12f286e2fb4ca286c615d6aec52d8abaa0cbce9dbba`,
전략·단계 probe 실행기
`dfaeb28fee3804f264ef903cb4dc0dd74a25692b2f8cf39f4340b8903933e902`입니다.
