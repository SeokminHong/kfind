# npm CLI 공개 옵션 정리 검증

기준판은 `870d35c47955d09bf01c64e4dfbddddeaf152c1c`, 후보판은
`f72cb844279b2f775979fa8d4cf73dfe33e52ee7`입니다. npm CLI가 모든 일반 질의를
공개 검색 프로그램으로 컴파일하도록 기존 옵션 분기를 정리했습니다.

Apple M1 Max, macOS 26.6.2 (25G83), Node.js 26.11.1에서 stdin을 넣어 JSONL을
받았습니다. 준비 1회 후 fresh process 5회를 두 판 사이에서 교차 실행했습니다.
시간은 프로세스 시작부터 전체 출력 수신까지이며, 중앙값 [최솟값, 최댓값]을
기록했습니다. 네 워크로드 모두 전체 JSONL이 바이트 단위로 일치했습니다.

| 워크로드 | 입력 바이트 | JSONL 레코드 | 기준 ms | 후보 ms | 중앙값 변화 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Exact NFC/NFD | 37,376 | 1,024 | 260.82 [254.02, 265.89] | 254.46 [253.53, 257.67] | −2.44% |
| Broad | 19,200 | 256 | 395.94 [394.86, 400.64] | 396.25 [395.01, 401.98] | +0.08% |
| Markdown에서 물리 Literal | 21,000 | 500 | 244.56 [243.44, 256.08] | 244.64 [243.80, 260.01] | +0.03% |
| 주석 Fuzzy + Precise | 2,816 | 64 | 419.26 [417.60, 433.34] | 422.13 [419.40, 430.21] | +0.69% |

두 판의 관측 범위는 모두 겹쳤습니다. 재현 스크립트가 입력과 출력 전체의 해시를
기록합니다. 같은 WASM(`5bcf199ea8a8867de4d60309b2363eb6f1bdb47ae3729f56a00e2126d012ba6f`)과
동일한 번들 리소스를 사용했습니다. 기본 Full POS와 component 해시는 각각
`83dbefd455b04d9e8a00e059f34711ec6e31cfb9dcf4f48a72f27c12654a94d0`,
`272834e6dde1719ead389f7d0e7fe606961b41cbbe8945120e9bd965dfe1af01`입니다.

```sh
scripts/benchmark-run.sh run --name kfind-20-npm-options-final -- \
  node docs/benchmarks/assets/2026-12-03-npm-cli-public-options/measure.mjs \
  BASELINE_NPM_BIN CANDIDATE_NPM_BIN
```
