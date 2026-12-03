# 공통 검색 프로그램 검증

기준판은 `870d35c47955d09bf01c64e4dfbddddeaf152c1c`, 후보판은
`9c08a9a31de2038aa9be3ba8bfb7030b11085fd1`입니다. 형태 검색과 고급 검색을
동일 프로그램에서 컴파일하고 Rust, WASM, 네이티브 파일 검색에서 실행했습니다.

## 반환 확인

Smart NFC/NFD, Exact, Broad, 물리 Literal, Markdown, 주석, Fuzzy NFC/NFD,
Precise, Fuzzy와 Precise를 함께 적용한 그룹 질의에서 네이티브 JSONL 전체가 기준판과
일치했습니다. WASM UTF-16 좌표를 UTF-8로 변환한 뒤 같은 아홉 입력의 양성 atom
17개에서 core·token 범위, 불연속 조각, 분석 인덱스, 활용 규칙 배열을 네이티브와
비교했습니다. 플랫폼별 표제어 직렬화와 문형 자원이 필요한 사례는 이 비교 범위 밖입니다.
입력과 반환 해시는 재현 스크립트가 출력합니다.

## 실행 비용

Apple M1 Max, macOS 26.6.2 (25G83), Rust 1.97.0, Node.js 26.11.1에서
두 바이너리를 `cargo build --locked --release -p kfind-cli --bin kfind`로
빌드했습니다. 워크로드마다 fresh process로 교차 실행하며 준비 1회 후 5회를
측정했습니다. 표의 값은 중앙값 [최솟값, 최댓값]입니다. RSS는 `/usr/bin/time -l`의
최대 resident set을 KiB로 환산했습니다.

| 워크로드 | 입력 바이트 | 기준 ms | 후보 ms | 중앙값 변화 | 기준 RSS KiB | 후보 RSS KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Raw count | 1,392,000 | 259.46 [250.72, 264.88] | 258.35 [254.81, 262.58] | −0.43% | 64,288 [64,288, 64,480] | 64,176 [64,096, 64,304] |
| Raw Fuzzy quiet | 144,000 | 51.85 [51.49, 52.44] | 51.85 [51.14, 52.65] | 0.00% | 65,040 [64,896, 65,088] | 64,848 [64,640, 64,864] |
| Raw Fuzzy count | 144,000 | 124.82 [123.14, 128.86] | 127.08 [122.94, 127.42] | +1.81% | 70,576 [70,512, 70,704] | 70,432 [70,304, 70,768] |
| 주석 count | 102,600 | 79.79 [79.41, 82.67] | 79.79 [78.99, 82.75] | 0.00% | 65,168 [65,152, 65,360] | 64,960 [64,944, 65,120] |

네 워크로드 모두 출력과 종료 코드가 일치했습니다. 시간 측정 범위는 모두 겹쳤고,
Fuzzy count의 후보 중앙값은 1.81% 높았습니다.

## 재현

`DATA_DIR`에는 Full POS, compact component와 확장 용언을 둡니다. 두 플랫폼이
Syntax의 같은 자원을 사용하도록 문형 파일을 제외했습니다.

```sh
scripts/benchmark-run.sh run --name kfind-20-shared-program-final -- \
  node docs/benchmarks/assets/2026-12-03-shared-search-program/measure.mjs \
  BASELINE_CLI CANDIDATE_CLI WASM_PACKAGE DATA_DIR
```

| 파일 | SHA-256 |
| --- | --- |
| 기준 바이너리 | `f193536464a947c199d7d18a074be5ca07074c8f9bdaceda9b0e5ee9a67fcdf1` |
| 후보 바이너리 | `866fbb47527f5d2a5d1fbfa85bddeae970458f8c5457f09b993883f8dc3e7db4` |
| 후보 WASM | `c59fe5a8e225b8fa73b4819a820c51300f139ee1ac810dc32cf18774a8b5bd94` |
| `lexicon.bin` | `83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0` |
| `morphology-component-compact.kfc` | `272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01` |
| `predicates.enriched.tsv` | `c4e0a5923dcae8e6980a9d9c88413e173d22969e5b7ead5fd07fb73cdf653a03` |
