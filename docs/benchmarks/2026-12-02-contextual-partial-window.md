# 긴 원문의 표적 중심 부분 창

기준 `eed351b669f999a77890b4cbdd008d0a25e6be13`과 후보
`3bca52c3193b92c6477182336264c62009394e1b`를 비교했다.
표적 어절부터 인접 어절을 양쪽으로 추가하며 정규화 후 문장 분석
예산을 지켰다. 문장 전체가 한도에 드는 경우에는 같은 문장
분석을 사용했다. 분석한 원문 범위를 상세와 요약에 기록했다.

## 자연 원문 100작업

| NFC Evidence | 기준 | 부분 창 |
| --- | ---: | ---: |
| 전체 반환 | 214 | 214 |
| 창 한도로 근거를 반환하지 못함 | 74 | 0 |
| 부분 분석 범위를 반환함 | 0 | 74 |
| 표제어 후보 | 112 | 163 |
| 질의와 같은 표제어·품사 | 99 | 144 |
| 경쟁 표제어·품사 | 65 | 89 |
| 관측 격에 맞는 문형 | 36 | 58 |

부분 분석 74개 중 표제어를 찾은 반환은 51개, 관측 격이
문형에 기록된 반환은 22개, 미확정 관형절 후보가 있는 반환은
31개였다. 이 74개의 정밀 제외는 유보됐다. 기존에 누락된
근거는 복원됐으며, 정밀 판정 유보 건수는 그대로다.
NFD에서도 같은 74곳에 근거를 반환했다. Rust·WASM의 결과와
원문 범위는 NFC·NFD Evidence 및 Precision 총 400개에서
일치했다. WASM의 상세, 요약 및 기본 결과를 함께 대조했다.

| 정책 | Raw TP/FP/TN/FN | Raw P/R/F1 % | 보정 TP/FP/TN/FN | 보정 P/R/F1 % |
| --- | --- | --- | --- | --- |
| 기준 Smart·Precision | 199/12/1/5 | 94.31/97.55/95.90 | 199/10/3/3 | 95.22/98.51/96.84 |
| 후보 Smart·Precision | 199/12/1/5 | 94.31/97.55/95.90 | 199/10/3/3 | 95.22/98.51/96.84 |

정답 검토 9건은 이전과 동일하다. Robust 500행과 모의 복구
32개 실행에서 기존 결과의 범위, 판정 및 Rust·WASM 동등성을
확인했다. Robust의 TP/FP/TN/FN은 199/0/250/51이며 원래
채점과 계약 보정은 같다. 정밀도·재현율·F1은
100.00·79.60·88.64%다.

## 128 KiB 실행 비용

Apple M1 Max, macOS 26.6.2, Rust 1.97.0 release, Node.js
26.11.1, wasm-pack 0.15.0이다. 조합마다 새 프로세스에서
예열 1회와 실측 5회를 실행했다. 두 빌드의 실행 순서를
회차마다 교대했다. 각 프로세스의 첫 전체 반환 이후 21회에서
최근접 순위 p95를 계산했다. 표는 5회 p95의 중앙값 [최소, 최대]
이며 단위는 ms다. 반복은 5,824개, 비반복은 245개를 반환했다.

| 입력 | 실행 | 모드 | 기준 p95 | 후보 p95 | 중앙값 변화 |
| --- | --- | --- | ---: | ---: | ---: |
| 반복 | Rust | Smart | 38.638 [38.272, 62.047] | 39.242 [38.545, 63.379] | +1.56% |
| 반복 | WASM | Smart | 68.232 [67.754, 68.785] | 68.949 [67.740, 72.689] | +1.05% |
| 반복 | Rust | Evidence | 62.029 [60.646, 62.283] | 60.804 [59.859, 65.731] | −1.97% |
| 반복 | WASM | Evidence | 112.771 [111.974, 113.326] | 111.903 [111.356, 113.707] | −0.77% |
| 반복 | Rust | Precision 기본 결과 | 39.178 [37.616, 41.520] | 38.976 [38.496, 40.328] | −0.52% |
| 반복 | WASM | Precision 기본 결과 | 68.797 [67.753, 208.464] | 67.263 [66.137, 68.703] | −2.23% |
| 비반복 | Rust | Smart | 14.916 [13.895, 15.689] | 14.503 [14.134, 15.787] | −2.77% |
| 비반복 | WASM | Smart | 22.799 [22.582, 23.309] | 22.504 [22.259, 23.832] | −1.29% |
| 비반복 | Rust | Evidence | 23.034 [21.662, 23.652] | 31.340 [31.111, 33.518] | +36.06% |
| 비반복 | WASM | Evidence | 33.317 [32.904, 33.462] | 40.658 [39.220, 43.712] | +22.03% |
| 비반복 | Rust | Precision 기본 결과 | 20.890 [19.213, 28.533] | 20.926 [19.038, 27.604] | +0.17% |
| 비반복 | WASM | Precision 기본 결과 | 30.449 [28.735, 33.376] | 30.922 [28.399, 33.575] | +1.55% |

비반복 Evidence의 분석·직렬화 작업량은 기존에 분석을 중단하던
반환에 근거를 제공하면서 늘었다. 첫 전체 반환 중앙값은
Rust 24.549→33.475 ms, WASM 86.623→106.263 ms였다.
최대 RSS 중앙값은 Rust 85.594→85.688 MiB,
WASM 279.141→290.422 MiB였다. 이 실행의 엔진·문형 초기화
중앙값은 Rust 43.174·10.962→43.248·10.932 ms,
WASM 221.872·16.535→220.433·16.539 ms였다.
같은 부분 창을 여는 요약 및 문형 없는 통사의 성능은 별도로
측정하지 않았다.

## 재현

품질 입력과 성능 입력은 [자연 원문 다중 반환 평가](2026-12-02-contextual-gsd-multiple.md)와
[반환 수준별 비용](2026-12-02-contextual-output-levels.md)의
SHA-256을 따른다. 반복 128 KiB는 `먹다`로, 비반복
128 KiB는 `하다`로 검색한다. 공통 자원은
`data/generated/*.sha256`의 고정 파일이며,
Contextual WASM은 2,700,379→2,705,715 B였다. 후보 파일의
SHA-256은
`572e2491123b23ca415997ba37edae60019ebe7f92ea3855dc6d4b4c5ebfa494`다.

```sh
suite=tools/morph-compare/competition
cargo build --locked --release -p kfind -p kfind-cli --features contextual-evidence
wasm-pack build crates/kfind-wasm --target nodejs --out-dir "$wasm" --out-name kfind --release -- --locked --features contextual-evidence
rustc --edition 2024 -O -L dependency=target/release/deps \
  --extern kfind=target/release/libkfind.rlib "$suite/measure-contextual.rs" -o "$native"
/usr/bin/time -l "$native" "$text" "$full_pos" "$component" "$predicates" "$frames" "$mode" "$query"
/usr/bin/time -l node "$suite/measure-contextual.cjs" \
  "$text" "$wasm" "$full_pos" "$component" "$predicates" "$frames" "$mode" "$query"
```

성능 실행의 모드는 `smart`, `evidence`, `match-only`다.
