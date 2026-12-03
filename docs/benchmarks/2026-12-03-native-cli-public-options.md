# 네이티브 CLI 공개 검색 옵션 검증

기준판 `f1378d333c3716d52740d007f342fd26943b707b`과 후보판
`dff0cdd7d334abd262f342e659b8b175d1beee1c`의 공개 옵션을 비교했습니다.
형태 모드, 파생형과 최대 간격의 정책은 Rust 및 JavaScript 검색 API와
네이티브 CLI의 같은 구현에서 결정합니다.

## 품질

75개 구조화 평가 입력에서 두 판의 전체 원문 범위 배열이 일치했습니다. 자연 원문은
기존 평가 계약에 따라 겹치는 일치와 정확 범위를 따로 셉니다. 계약 보정 검토는
0건이며 두 판의 raw와 contract-adjusted 수치는 같습니다.

| 분류 | 입력 | raw 및 contract-adjusted TP/FP/TN/FN | precision / recall / F1 | 정확 범위 |
| --- | ---: | ---: | ---: | ---: |
| 구조화 통제군 | 33 | 21/0/12/0 | 100.00 / 100.00 / 100.00% | 21 |
| 자연 원문 | 33 | 24/2/2/5 | 92.31 / 82.76 / 87.27% | 20 |
| Markdown 주석 | 9 | 6/0/3/0 | 100.00 / 100.00 / 100.00% | 6 |

별도로 Smart, Exact, Broad, 물리 Literal, Markdown, 주석, Fuzzy, Precise,
Fuzzy + Precise 그룹 질의의 네이티브 JSONL 전체를 대조했습니다.

## 성능

Apple M1 Max, macOS 26.6.2 (25G83), Rust 1.97.0, Node.js 26.11.1에서
`cargo build --locked --release -p kfind-cli --bin kfind`로 빌드했습니다. 워크로드마다
fresh process를 준비 1회와 교차 측정 5회 실행했습니다. 값은 중앙값 [최솟값, 최댓값]입니다.

| 워크로드 | 입력 바이트 | 기준 ms | 후보 ms | 시간 변화 | 기준 최대 RSS KiB | 후보 최대 RSS KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Raw count | 1,392,000 | 260.03 [258.33, 268.67] | 257.09 [256.38, 267.16] | −1.13% | 64,112 [64,064, 64,224] | 64,144 [64,112, 64,176] |
| Raw Fuzzy quiet | 144,000 | 52.24 [52.01, 52.78] | 52.83 [52.31, 54.51] | +1.13% | 64,944 [64,896, 65,120] | 64,944 [64,928, 64,976] |
| Raw Fuzzy count | 144,000 | 127.33 [126.62, 127.89] | 126.95 [126.54, 127.35] | −0.30% | 70,752 [70,608, 70,800] | 70,720 [70,624, 70,768] |
| 주석 count | 102,600 | 82.47 [82.24, 83.13] | 82.95 [82.33, 83.57] | +0.58% | 65,088 [65,040, 65,152] | 65,216 [65,008, 65,376] |

모든 워크로드에서 두 판의 출력과 종료 코드가 같았으며 시간 측정 범위가 겹쳤습니다.

## 재현

```sh
scripts/benchmark-run.sh run --name kfind-20-native-options-final -- \
  node docs/benchmarks/assets/2026-12-03-shared-search-program/measure.mjs \
  BASELINE_CLI CANDIDATE_CLI BASELINE_WASM_PACKAGE DATA_DIR
node tools/morph-compare/real_corpus/structured-search.mjs \
  BASELINE_CLI CANDIDATE_CLI VERIFIED_SOURCE_DIR quality-paired
```

기준·후보 바이너리 SHA-256은 각각
`7717f118f6caeb2ad50b888b8357b14e43ddf39fc9b0bbcb4c4385bc8cb4bcfc`,
`352a0174360838ceab1a3a4bf903773de11741c950d6b8abfc37ae50e42036cf`입니다.
리소스 해시는 [공통 검색 프로그램 검증](2026-12-03-shared-search-program.md)에 있으며
외부 원문 해시는 구조화 평가의 `tools/morph-compare/real_corpus/sources.json`에 있습니다.
