# 미사용 GSD 원문의 다중 반환 평가

GSD 2.18 train의 `train-s2500` 이후에서 기존 검증 TSV에
등장한 문장 ID를 제외했다. VV·VA와 어미로 분석된 독립 어절에서
두 문장 이상에 등장하는 100개의 질의를 골랐다. 동사 47개, 형용사
53개다. 서로 다른 문장의 원문을 줄바꿈으로 연결했고, 품사나
표제어가 다른 동형 어절이 있는 13작업에는 그 문장도 넣었다.
제품에는 질의, 품사, 원문, 정책을 전달했다.

## 전체 반환 범위

기준 69b6434e411612afaeeedc55b768d7518b80bcfa와 융합 과거형
표제어 후보를 추가한 실험을 비교했다. NFC와 NFD에서 값이 같았고
Native와 WASM의 400개 실행 결과를 좌표 변환 뒤 대조했다.

| 정책 | Raw TP / FP / TN / FN | Raw P / R / F1 % | 계약 보정 TP / FP / TN / FN | 보정 P / R / F1 % |
| --- | ---: | ---: | ---: | ---: |
| 기준 Smart·Evidence | 199 / 12 / 1 / 5 | 94.31 / 97.55 / 95.90 | 199 / 10 / 3 / 3 | 95.22 / 98.51 / 96.84 |
| 기준 Precision | 199 / 12 / 1 / 5 | 94.31 / 97.55 / 95.90 | 199 / 10 / 3 / 3 | 95.22 / 98.51 / 96.84 |
| 표제어 후보 실험 Evidence | 199 / 12 / 1 / 5 | 94.31 / 97.55 / 95.90 | 199 / 10 / 3 / 3 | 95.22 / 98.51 / 96.84 |
| 표제어 후보 실험 Precision | 199 / 12 / 1 / 5 | 94.31 / 97.55 / 95.90 | 199 / 10 / 3 / 3 | 95.22 / 98.51 / 96.84 |

동형 대조가 있는 13작업을 실행 전에 확인하고 9개 어절의
계약을 별도 기록했다. 보정에서는 두 허용 반환을 혼동 행렬에서
제외했다. 고정 주석에 없던 반환은 세 개였다. `내 돈`의
`내`와 `한 해`의 `한`은 각각 소유형과 수 관형사다.
`그린 그림이`의 `그림이`는 명사구다. 세 범위를 별도
기록했고 실행 후의 판단을 고정 채점에 반영하지 않았다.

정밀 모드의 추가 반환 감소와 정답 손실은 각 0개다. 표제어 실험은
214개 반환 가운데 질의 표제어와 일치하는 경로가 있는 반환을
96개에서 97개로 늘렸다. 이 자료는 자연 문장의 다중 반환을
재현하지만, 줄바꿈으로 연결한 서로 다른 원문이며 모든 양성
형태 표지를 별도로 수작업 검증하지는 않았다.

## 재현

원천은 [Universal Dependencies의 Korean GSD r2.18](https://github.com/UniversalDependencies/UD_Korean-GSD/tree/r2.18)
train이며 CC BY-SA 4.0이다. 원천 SHA-256은
`0bd96ceae934d1089ece599b8904b43b0074df75e41a8e07e4b72264337b39f8`이다.
작업과 정답은 `fad40853f4220df07ca3bbcd201a111de6fa571f`에서
실행 경로를 호출하기 전에 고정했다.

| 생성물 | SHA-256 |
| --- | --- |
| 작업 | `2770ba4031fa651cf1bcdfd6be1c84b57d34d071bc0c99910250f3d3dbdfa9df` |
| Raw 주석 | `7269eed21f810811d01523ba12e5a82a5f17d4797d0019ef30b51564aeb3f2f2` |
| 보정 주석 | `3efefad53993a91333d3ab08127db9fa0a6d61925f015872c8b90b7e38d9922d` |

```sh
suite=tools/morph-compare
prior=()
for file in "$suite"/*.tsv "$suite/competition"/*.tsv; do
  if [[ "$file" != */gsd-contextual-multiple-reviewed.tsv ]]; then prior+=("$file"); fi
done
for mode in jobs gold reviewed-gold; do
  node "$suite/competition/gsd-contextual-multiple.cjs" \
    "$gsd" "$mode" "${prior[@]}" > "$out/$mode.jsonl"
done
node "$suite/competition/run-contextual.cjs" \
  "$wasm" "$full_pos" "$component" "$predicates" "$frames" \
  < "$out/jobs.jsonl" > "$out/wasm.jsonl"
target/release/kfind-contextual-evidence "$full_pos" "$component" "$frames" \
  < "$out/jobs.jsonl" > "$out/native.jsonl"
for mode in gold reviewed-gold; do
  node "$suite/competition/score-contextual.cjs" \
    "$out/jobs.jsonl" "$out/native.jsonl" "$out/wasm.jsonl" "$out/$mode.jsonl"
done
```
