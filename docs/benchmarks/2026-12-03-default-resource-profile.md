# 기본 형태·문형 리소스 프로파일

기준은 `442d50f32489b30dbf8f3ac417daac41b6aab0be`, 제품 후보는
`726e4149f714edc614be42409ccbe286b95ccbaf`입니다. Apple M1 Max, macOS
26.6.2, Node.js 26.11.1, Rust 1.97.0에서 각 revision의 배포 설정으로 빌드했습니다.
공통 좌표 검증은 Full POS, compact component, 보강 용언, 문형이 있는 동일 리소스로
수행했습니다. 리소스 SHA-256은 각각
`83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0`,
`272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01`,
`c4e0a5923dcae8e6980a9d9c88413e173d22969e5b7ead5fd07fb73cdf653a03`,
`3416d1f17761dc0d8a5c8215dc0890257553b73abcefbd5af3959173f13b4e83`입니다.

```sh
scripts/benchmark-run.sh run --name kfind-20-default-resource-profile -- \
  node docs/benchmarks/assets/2026-12-03-default-resource-profile/measure.mjs \
  BASELINE/packages/kfind packages/kfind BASELINE/target/release/kfind DATA_DIR
```

스크립트는 원문과 비교한 반환 범위 배열의 SHA-256을 저장합니다. Literal, NFC/NFD Exact,
Broad, Smart, Precise, 주석에서의 복합·대안 Fuzzy+Precise 6개 원문의 9개 atom에서
콜드 엔진과 사전 검색한 엔진의 전체 결과가 같았습니다. 재컴파일·준비된 matcher 반복 결과도
같았습니다. UTF-8로 환산한 WASM atom core, token, 불연속 조각 전체가 Native CLI와
일치했습니다. Precise를 요청한 두 입력은 `syntax-and-frames`로 보고했습니다. 설치한 npm
패키지의 Vite 빌드도 Chrome에서 주석 복구 결과 `아니다면`을 표시했습니다.

Node.js 성능 측정은 버전별 기본 프로파일을 사용했습니다. 짝마다 프로세스를 새로 실행하고
실행 순서를 교대로 바꿨습니다. 첫 1회를 워밍업으로 제외한 5회의 중앙값입니다. 반복 검색
수치는 각 프로세스의 연속 25회 평균을 요약한 값입니다.

| 단계 | 기준 ms | 후보 ms |
| --- | ---: | ---: |
| 엔진 생성 | 23.624 | 23.452 |
| Literal 컴파일 / 첫 검색 | 3.610 / 12.245 | 3.569 / 12.318 |
| Exact 컴파일 / 첫 검색 | 3.062 / 2.750 | 44.370 / 2.712 |
| Broad 컴파일 / 첫 검색 | 151.228 / 0.322 | 150.112 / 0.314 |
| Smart 컴파일 / 첫 검색 | 0.124 / 2.736 | 0.130 / 2.732 |
| Precise 컴파일 / 첫 검색 | 0.549 / 2.084 | 18.452 / 9.092 |
| Fuzzy+Precise 컴파일 / 첫 검색 | 6.029 / 14.135 | 5.830 / 9.057 |

첫 Exact 컴파일에서 Full POS를 적재합니다. 첫 Precise 컴파일에는 문형 적재가 포함됩니다.
반복 검색은 Literal 0.013→0.012 ms, Exact 0.077→0.078 ms, Broad 0.011→0.011 ms,
Smart 0.026→0.026 ms, Precise 0.043→0.086 ms, Fuzzy+Precise 0.346→0.544 ms였습니다.
여섯 질의를 모두 실행한 프로세스의 최대 RSS 중앙값은 230.7→259.4 MiB였습니다.
WASM 원본은 3,389,284→3,402,939바이트, 문형 파일은 1,681,104바이트입니다.
