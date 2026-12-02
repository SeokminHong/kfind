# 반복 어절의 복구 검증 비용

기준은 자모 복구 두 규칙이 들어간 `6b4fd383`, 후보는 `e36ae392`다.
복구 과정의 형태 검증은 같은 질의와 같은 편집 후 입력에서 재사용할 수 있다.
동일한 정규화 어절이 다른 원문 위치에서 다시 나타나면 편집 후 입력별 형태
결과를 재사용한다. 원문의 정규화 좌표와 편집 기록은 각 위치에서 계산한다.
원문 어절이 바뀌면 결과를 해제한다. 검색 호출이 끝나면 수명도 끝난다.

원문이 이미 NFC인 분석 창은 호출 원문을 참조한다. NFD 창은 정규화 문자열과
원문 대응 경계를 유지한다. 통사·문형 판정은 해당 위치의 인접 어절에서 실행한다.

## 원문 결과와 형태 검증

`아니다면`이 세 번 나오는 예에서 편집 검증 요청은 30회였고, 이 중
12회가 이미 계산한 형태 검증을 사용했다. 첫 원문에서 여러 앵커와 규칙이
`아니라면`을 만들고, 다른 편집 후보도 각 위치에서 같은 순서로 생겼다.
편집별 전체 반환을 보존하면서 반복 형태 분석 비용을 줄였다.

고정 KSL 500행, 기존 보류 33행, GSD 348행, 기존 자연 train/dev 42행,
통제 27행, hard-negative 45행 및 자모 독립 보류 10행을 비교했다.
전체 1,005행의 반환 범위와 복구 근거가 기준과 같았다. 고정 KSL
겹침 행렬은 212/1/249/38이며 정밀도/재현율/F1은 99.53/84.80/91.58%다.
계약 검토는 0건이며 원본과 계약 값이 같다.
이 비교의 복구 FN, 신규 FN과 신규 FP는 모두 0건이다.

## 실행 시간과 메모리

Apple M1 Max, macOS 26.6.2, Rust 1.97.0 release, Node 26.11.1,
wasm-pack 0.15.0, Chrome 158에서 실행했다. 각 바이너리를 교대 실행하며
예열 1회 후 5회 측정했다. 시간과 메모리의 대표값은 중앙값 [최소, 최대]다.
RSS는 프로세스 최대값, WASM 메모리는 인스턴스의 선형 메모리다.

| Rust 고정 KSL 500행 | 기준선 | 후보 |
| --- | ---: | ---: |
| 초기화 ms | 66.97 [62.90, 115.43] | 66.84 [62.41, 86.34] |
| 처리량 행/s | 7,287 [4,728, 7,372] | 7,057 [6,710, 7,628] |
| 사례별 p95 ms | .439 [.430, .700] | .450 [.423, .464] |
| 최대 RSS MiB | 65.94 [65.64, 66.30] | 65.83 [65.67, 66.14] |

고정 KSL에서 처리량 중앙값은 −3.2%, p95 중앙값은 +2.5%다. 실행 범위가
겹친다. 복구 검증 요청은 각 실행 216회였다. 서로 다른 입력이 섞인 고정
평가의 비용과 같은 어절이 반복되는 입력 비용을 각각 확인했다.

| 소비자·입력 | 기준선 시간 | 후보 시간 | 기준선 → 후보 메모리 중앙값 |
| --- | ---: | ---: | ---: |
| CLI · 2 MiB 반복 표준 | .25 [.25, .42]초 | .25 [.24, .29]초 | RSS 11.83→11.81 MiB |
| CLI · 2 MiB 반복 비표준 | 1.11 [1.08, 1.20]초 | .57 [.55, .62]초 | RSS 14.20→14.41 MiB |
| Node · 128 KiB 반복 표준 | 20.53 [20.21, 50.06] ms | 20.19 [19.82, 34.20] ms | WASM 40.56→40.63 MiB |
| Node · 128 KiB 반복 비표준 | 107.67 [100.58, 164.07] ms | 52.54 [50.97, 107.26] ms | WASM 41.75→41.81 MiB |
| Chrome · 128 KiB 반복 표준 | 19.10 [19.00, 19.30] ms | 19.20 [18.70, 185.90] ms | WASM 40.56→40.63 MiB |
| Chrome · 128 KiB 반복 비표준 | 104.80 [104.40, 105.50] ms | 53.20 [52.00, 411.20] ms | WASM 41.75→41.81 MiB |

Node와 Chrome 시간은 프로세스 또는 인스턴스마다 첫 조회 이후 21회의
최근접 순위 p95다. Chrome은 1200×859 CSS px, DPR 2인 탭에서 검증했고
후보에 긴 지연의 이상치가 관측됐다. Node의 표준 입력 최대 RSS 중앙값은
225.98→225.89 MiB, 비표준은 227.11→231.72 MiB였다.
2 MiB CLI 네 조건은 각각 55,188건, 128 KiB WASM은 각각 3,449건을 반환했다.
Node와 Chrome에서 NFC·NFD 복구 범위를 확인했다. Chrome은 일반·Syntax·Frame
세 메서드에서 원문 편집과 형태 core까지 대조했다.

Contextual + Robust WASM은 Node와 Chrome 각각 2,776,836→2,827,714 B다.
Robust CLI는 5,861,776→5,931,472 B다. 두 선택 기능을 끈 Core WASM은
2,555,933 B 및 SHA-256 `b67e96f295160734a49a6afb0dd753c11885182d1daf1fcdc13937273bac4327`가 유지됐다.

## 재현

2 MiB 반복 표준의 SHA-256은
`0aa470216785641d48661131048c99ad7cf16331eff72460916f859e565a6416`,
비표준은 `b437ecdd88b91761d3915cf850eb2543e74862454b2f8d3c029dcfa8f23cf6a8`다.
Chrome·Node 입력과 리소스는 [자모 복구 비교](2026-12-02-trailing-jamo-recall.md#재현)와 같다.
CLI는 내장 자원, Rust runner와 WASM은 보고서에 지정된 전체 자원으로 실행했다.

```sh
cargo build --locked --release -p kfind-cli --features robust,contextual-evidence --bin kfind-robust
/usr/bin/time -l target/release/kfind-robust 아니다 "$input_2m" --policy exploratory --pos adjective --count
/usr/bin/time -l "$runner" robustness full-pos exploratory "$ksl500" "$results"
node tools/morph-compare/recovery/measure-wasm.cjs "$wasm/kfind.js" "$input_128k" 아니다 adjective exploratory canonical
```

Chrome에서 같은 WASM을 `--target web`으로 빌드해 로컬
`browser-coda/`, `browser-cache/`에 배치하고
`measure-wasm-web.html?baseline=coda&candidate=cache`를 열었다.
