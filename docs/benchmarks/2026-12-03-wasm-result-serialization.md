# WASM 분석 출처의 직렬화 비용

WASM이 반환하는 JavaScript 객체에 표제어, 규칙 경로와 복합 질의 경로를 담을 때
Rust의 일치 결과와 질의 계획에서 값을 빌려 직렬화한다. 범위 투영과 객체의 필드 순서는
같은 실행 경로에서 처리한다.

## 위키백과 원문 95,744 bytes

기준 `7e7188439c5c060b54f08854ad764d2b9c387d86`, 후보
`6fda0b6ee934e06ed05ac1758efe5e80c29a055a`를 Apple M1 Max, RAM 32 GiB,
macOS 26.6.2 (25G83), Rust·Cargo 1.97.0, wasm-pack 0.15.0 및 wasm-bindgen
0.2.126에서 비교했다. Core WASM의 Embedded 엔진을 사용했다. 원문은 한국어 위키백과
2026-12-01 덤프에서 예산 100 KiB까지 읽은 전체 문서의 원문이다.

Node 26.11.1은 `하다`를 Any에서 질의해 837개 범위를 반환했다. 양쪽 실행본을 새
프로세스로 교대 실행하고 한 번 예열한 뒤 각각 5회를 집계했다. 각 프로세스는 첫
컴파일·검색 뒤 같은 matcher로 299회 검색했다. 표는 프로세스별 p50과 p95의 중앙값이다.

| 측정 | 기준 p50 / p95 ms | 후보 p50 / p95 ms |
| --- | --- | --- |
| WASM 검색과 JS 객체 반환 | 5.005 / 5.886 | 4.760 / 5.453 |
| 실행기의 UTF-8 범위 환산 포함 | 5.262 / 6.195 | 5.044 / 5.810 |

Node에서 검색과 객체 반환이 다섯 교대 쌍 모두에서 빨라졌다. p50 중앙값은 4.9% 줄었다.
Chrome 158.0.8127.89와 Playwright 1.65.2는 동일한 원문에서 `보다`를 검색해 33개 범위를
반환했다. main thread와 Worker 모두 p50 0.9 ms, p95 1.1 ms였다. 초기화 직후와 검색 뒤의
WASM 선형 메모리는 양쪽 모두 각각 3,211,264와 3,801,088 bytes였다. 원시에 fetch, compile,
instantiate, 첫 질의, 초기화와 Worker 왕복을 별도로 기록했다.

| Core WASM 크기 | 기준 bytes | 후보 bytes |
| --- | --- | --- |
| 원본 | 2,558,128 | 2,557,416 |
| gzip `-9` | 892,498 | 891,127 |
| Brotli `-q 11` | 652,739 | 652,063 |

두 빌드의 Node와 Chrome 반환 범위가 실행별로 일치했다. Node에서 용언 출처, 묶음 복합
질의, 보충 평면 이모지와 결합 문자를 NFC·NFD로 검증했다. 전체 `findAll`, `findAllLimit`,
`findAllWithDiagnostics`, `findAt`의 반환값과 surrogate 경계 오류가 일치했다. 상세 JSON의
SHA-256은 `0dd12f0ab4e22c401d434a99d5513aebbd68326c4c099e11c01afd0bea3f7c78`다.
[Node 원시 관측](assets/performance-20-wasm-output-node.jsonl.gz),
[Chrome 기준 관측](assets/performance-20-wasm-output-chrome-baseline.json.gz),
[Chrome 후보 관측](assets/performance-20-wasm-output-chrome-candidate.json.gz)

## 재현

```sh
wasm-pack build crates/kfind-wasm --target nodejs --out-dir "$node" \
  --out-name kfind --release -- --locked --no-default-features
wasm-pack build crates/kfind-wasm --target web --out-dir "$web" \
  --out-name kfind --release -- --locked --no-default-features
scripts/benchmark-run.sh run --name wasm-node-output -- \
  /usr/bin/time -l node tools/morph-compare/workflows/node_worker.mjs \
  kfind "$node/kfind.js" < "$workload" > "$results" 2> "$time_log"
scripts/benchmark-run.sh run --name wasm-chrome-output -- \
  node tools/morph-compare/workflows/browser.mjs "$playwright" "$web" "$text" "$report"
```

- 원문 SHA-256 `6953045c4533971cc972a800a932bf76d32688670132ab0530be5c284b884daa`
- Node 입력 SHA-256 `752569a6ab7780de3d14a67d6ac67ba4fde44d878b3ed0c19190f2152c1e2c11`
- Web WASM 기준 SHA-256 `ebe9dc02d01d294c2910f7e769f144a4e1238e2147327cc2c92892af0b24932f`
- Web WASM 후보 SHA-256 `f1d3c40786758d5f2f2c7eaefd1e45515a0b01b34638d9e4816c4b080357945f`
