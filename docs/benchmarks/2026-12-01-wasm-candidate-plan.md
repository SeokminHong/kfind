# WASM 후보 계획 비용

기준 ba2bad8e97d41f80abc6bd9d09557a69dda73079와 후보
7759e6ef722097f6be80fa1af31bd2cb08cd1db3을 macOS 26.6.2 arm64, Apple M1 Max,
32 GiB에서 비교했다. Rust·Cargo 1.97.0과 wasm-pack 0.15.0으로 Node.js target을
release 빌드했고 Node.js 26.11.1에서 실행했다. Embedded profile, 경계 `any`와
정규화 `canonical`을 사용했다.

| 작업 | 기준 p50 / p95 µs | 후보 p50 / p95 µs | p95 증감 |
| --- | ---: | ---: | ---: |
| 그룹 질의 컴파일 | 56.208 / 81.042 | 56.167 / 80.625 | −0.51% |
| 원문 검증 및 결과 변환 | 20.250 / 22.917 | 20.292 / 22.833 | −0.37% |
| 후보 계획 생성 및 변환 | — | 64.583 / 68.292 | — |

컴파일과 원문 검증의 변동 범위는 각각 기준 p95 80.666–81.416 µs, 후보
78.625–80.958 µs와 기준 22.583–23.125 µs, 후보 22.084–23.125 µs였다.
기존 호출의 비용 차이는 이 측정의 변동 범위와 겹친다. 후보 계획 시간에는 Rust 계획
구성과 JavaScript 객체 변환이 포함되고 백엔드 실행은 제외된다.

압축 전 WASM binary는 2,520,216 byte에서 2,534,272 byte로 14,056 byte
증가했다(+0.56%). 순서대로 SHA-256은
`9a72f4b0ebfbdb91c242146daeb0248c9a19de8d21c30198bf4483b5740a6f86`,
`45ac219d59881ba48c4b71f3ad188f9dc0393b3b7310556bc1523499457ff151`이다.

```console
wasm-pack build crates/kfind-wasm --target nodejs --release --out-dir ../../target/nodejs --mode no-install -- --locked
node scripts/benchmark-wasm-retrieval.cjs "$binding"
```

같은 명령으로 별도 Cargo target에서 두 Git revision을 빌드했다. `binding`에는
각 build의 `kfind_wasm.js`를 지정한다. 기준·후보를 교대로 fresh process에서
워밍업 1회 뒤 5회 실행했다. 각 process의 workload는 500회 워밍업 후 2,000회
측정한 p50·p95를 반환하며 표에는 process 대표값의 중앙값을 기록했다.
질의, 원문, 기대 route는 runner에 고정했다. Runner SHA-256은
`fec82db91009f7c012185c914d301df3de4c5bddb177249c1e3ffd91d3564589`이다.
