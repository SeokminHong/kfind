# 보조 용언의 형태 출처와 상세 증거

기준은 `87371da05e234aa1e9760b4fd188fda9aa87fb25`,
후보는 `31f4449f2932a20fde181de81511c20136f71b5a`다.
상세 증거에서 보조 용언의 원문 어간과 실제 질의의 `VX` 출처가
일치하면 두 정보를 같은 대안에 연결했다. 독립 용언과 보조 용언
경로가 모두 가능한 어절의 대안은 함께 유지한다. 앞 용언이
선택한 논항과 문형의 귀속은 기존과 같다.

## 자연 원문 대조

KAIST r2.18 train과 KLUE-DP v1.1에서 어절 표면형이 같은
11쌍을 사용했다. 원천의 독립 용언과 보조 용언 태그 차이는
검색의 유효성을 곧바로 결정하지 않는다. 이 대조는 기존
반환의 보존과 형태 출처에 연결된 상세 증거를 검사한다.

명시 품사·NFC의 Smart 범위에서 11질의가 반환한 25위치 중
13위치의 상세 결과에 새 `VX` 표제어가 붙었다. 후보가
표시한 `VX` 대안은 17개였고 표제어는 `놓다`, `말다`,
`않다`, `만하다`, `드리다`였다. 통사 증거와 문형을 켠
증거에서 같은 위치였다. 어간 위치만 신뢰한 첫 실험에서
`드리는`에 잘못 붙었던 `드다`는 동일 표제어의 질의 출처를
요구한 후보에서 사라졌다. 원문에서 어간을 분리할 수 없는
융합 활용의 보조 용언 역할은 그대로 보존했다.

통사와 문형에서 각각 자동·명시 품사와 NFC·NFD를 조합한
88개 실행의 Rust·WASM 상세 결과를 비교했다. 경량·요약·상세의
범위와 기존 판정 상태가 모두 일치했다. Rust workspace
테스트 826개, 전체 기능·대상의 Clippy를 통과했다.

| 질의 | 원천 위치 |
| --- | --- |
| 놓다 | `klue-dp-v1_dev_00131_wikitree`, `klue-dp-v1_train_00292_wikitree` |
| 드리다 | `klue-dp-v1_dev_00657_wikitree`, `klue-dp-v1_train_01111_wikitree` |
| 말다 | `klue-dp-v1_train_01411_wikitree`, `klue-dp-v1_dev_00526_wikitree` |
| 만하다 | `klue-dp-v1_train_03228_wikitree`, `MH2_0180-s306` |
| 않다 | `MH2_0010-s110`, `MH2_0109-s13` |
| 만하다 | `klue-dp-v1_train_00228_wikitree`, `MH2_0195-s135` |
| 놓다 | `klue-dp-v1_dev_00692_wikitree`, `MH2_0190-s459` |
| 보이다 | `klue-dp-v1_dev_00798_wikitree`, `klue-dp-v1_train_04895_wikitree` |
| 드리다 | `klue-dp-v1_dev_00064_wikitree`, `klue-dp-v1_dev_00925_wikitree` |
| 말다 | `MH2_0182-s76`, `klue-dp-v1_train_07553_airbnb` |
| 법하다 | `klue-dp-v1_train_06178_airbnb`, `MH2_0180-s124` |

두 문장을 줄바꿈으로 이어 각 질의를 실행했다. 명시 품사는
`만하다`와 `법하다`에 형용사, 나머지에 동사를 사용했다.
[KAIST 원천](https://github.com/UniversalDependencies/UD_Korean-Kaist/blob/r2.18/ko_kaist-ud-train.conllu) ·
[KLUE 원천](https://github.com/KLUE-benchmark/KLUE/tree/3efd98708a40ff49251fddde35453f8fbb11f536/klue_benchmark/klue-dp-v1.1) ·
[상세 검색 실행](../../tools/morph-compare/competition/README.md#실제-smart-반환의-문맥-실험)

## 실행 비용

Apple M1 Max, macOS 26.6.2 (25G83), Rust 1.97.0,
Node 26.11.1, wasm-pack 0.15.0에서 같은 `release` 설정을
사용했다. 비반복과 반복 128 KiB에서 `않다`를 검색했다. 첫
프로세스는 워밍업으로 제외했다. 이후 독립 프로세스 5개에서
첫 호출을 따로 기록하고 정상 호출 21회의 p50·p95를 구했다.
프로세스별 값을 모아 중앙값을 계산했다. 기준·후보의 실행
순서는 회차마다 바꿨다.

| 비반복 128 KiB | 기준 → 후보 p50 ms | 기준 → 후보 p95 ms | p95 증감 |
| --- | ---: | ---: | ---: |
| Rust 경량 Frame | 1.915 → 1.921 | 1.952 → 1.965 | +0.67% |
| Rust 상세 | 3.597 → 3.622 | 3.936 → 3.698 | −6.06% |
| WASM 경량 Frame | 4.956 → 5.412 | 5.691 → 6.315 | +10.95% |
| WASM 상세 | 6.388 → 6.989 | 9.849 → 10.361 | +5.19% |

| 반복 128 KiB | 기준 → 후보 p50 ms | 기준 → 후보 p95 ms | p95 증감 |
| --- | ---: | ---: | ---: |
| Rust 경량 Frame | 77.877 → 77.299 | 79.296 → 79.272 | −0.03% |
| Rust 상세 | 117.466 → 120.802 | 120.725 → 123.201 | +2.05% |
| WASM 경량 Frame | 104.491 → 104.565 | 106.744 → 106.867 | +0.12% |
| WASM 상세 | 159.758 → 165.047 | 168.026 → 172.395 | +2.60% |

양쪽 빌드가 비반복 원문에서 37개, 반복 원문에서 4,680개를
반환했다. 반복 원문의 최대 RSS 중앙값은 상세 Rust에서
94.16 → 94.80 MiB, 상세 WASM에서 375.17 → 393.50 MiB였다.
후보 WASM 상세의 프로세스별 p95는 169.508–372.253 ms였다.

비반복 128 KiB의 두 번째 회차에서 경량 Frame p95는
Rust 1.919 → 1.894 ms, WASM 5.642 → 5.534 ms였다.
상세 p95는 Rust 3.522 → 3.641 ms, WASM 9.507 →
9.547 ms였다. 비반복 WASM 경량의 첫 회차 증가는
두 번째 회차에서 재현되지 않았다.

Contextual WASM은 2,728,602 B에서 2,728,526 B로 줄었다.
비반복 원문의 SHA-256은
`36b59cbb05c9e0b129c040d37a9a3153adcffb8068afa3648288a6297fa69ec1`,
반복 원문은
`ff5d8a220d40483424530799d411e6b50f564a17fa6611210c5fe8e9da41defa`다.
`mode`에 `match-only`와 `evidence`를 각각 지정했다.

```sh
node -e '
const line = "사과를 먹지 않았다. 원고를 읽지 않았다.\n";
process.stdout.write(line.repeat(Math.floor(131072 / Buffer.byteLength(line))));
' > "$repeat"
suite=tools/morph-compare/competition
cargo build --locked --release -p kfind --features contextual-evidence
rustc --edition 2024 -O -L dependency=target/release/deps \
  --extern kfind=target/release/libkfind.rlib "$suite/measure-contextual.rs" -o "$native"
/usr/bin/time -l "$native" "$input" "$full_pos" "$component" "$predicates" "$frames" "$mode" 않다
/usr/bin/time -l node "$suite/measure-contextual.cjs" \
  "$input" "$wasm" "$full_pos" "$component" "$predicates" "$frames" "$mode" 않다
```

[비반복 원문 생성](2026-12-02-contextual-output-levels.md#입력과-재현)
