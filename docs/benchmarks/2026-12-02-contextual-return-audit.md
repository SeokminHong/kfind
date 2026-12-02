# 자연 원문 검색의 반환별 분석

기준 revision은 `eed351b669f999a77890b4cbdd008d0a25e6be13`이다.
`82bbaa13ded2154ffc9213e975769151a9564b9f` 이후 변경 경로는
`.github/workflows/ci.yml` 하나다. 최신 revision에서 새로 빌드한
Rust 진단의 출력은 이전 빌드와 바이트 단위로 일치했다. 이전
Contextual WASM의 SHA-256은
`5e2a763493bf3bce01f6606115a0cac18bdb69cb15c0fd5368af0b1fa9a839c5`이며,
NFC 및 NFD의 Evidence와 Precision 총 400개 작업에서 원문 좌표를
환산한 결과가 Rust와 일치했다.

| 정책 | Raw TP/FP/TN/FN | Raw P/R/F1 % | 보정 TP/FP/TN/FN | 보정 P/R/F1 % |
| --- | --- | --- | --- | --- |
| Smart | 199/12/1/5 | 94.31/97.55/95.90 | 199/10/3/3 | 95.22/98.51/96.84 |
| Precision | 199/12/1/5 | 94.31/97.55/95.90 | 199/10/3/3 | 95.22/98.51/96.84 |

원천 검토는 9건이다. 허용 반환 2개와 고정 주석에 없는 반환
3개는 보정 혼동 행렬과 별도로 남는다.

## 한도와 근거

NFC의 한도 도달 74개는 모두 표적을 둘러싼 문장 범위를 검사할
때 발생했다. 정규화 스칼라 한도 53개와 원문 바이트 한도
21개에서 모두 국소 구조 생성이 시작되기 전에 중단했다. NFD의
분포는 각각 52개와 22개다. 해당 NFC 원천 문장 길이는 66~219
스칼라였다. 표적 시작 위치는 원천 문장 길이의 앞·가운데·뒤
3분의 1에 각각 21·26·27개 있었다.

| NFC 반환 | 전체 | 창 한도 | 형태 경로 관측 | 질의 표제어·품사 | 경쟁 표제어·품사 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 계약상 정답 | 199 | 67 | 132 | 97 | 64 |
| 계약상 추가 | 10 | 5 | 5 | 1 | 1 |
| 허용 | 2 | 0 | 2 | 1 | 0 |
| 미채점 | 3 | 2 | 1 | 0 | 0 |
| 전체 | 214 | 74 | 140 | 99 | 65 |

정답 가운데 경쟁 표제어·품사가 관측된 64개도 해당 경쟁이
검색 결과를 바꾸는 구조인지 별도 확인이 필요하다. 정상 정답
132개는 구조가 생성됐고, 그중 68개에는 식별된 경쟁 표제어가
없었다. 한도 도달 때에는 형태 후보 부족, 절 경계, 논항 귀속,
문형 지지를 개별 평가할 증거가 아직 없다.

## 계약상 추가 반환

| 작업·원천 ID | 질의·반환 | 원문 단서 | 현재 실행 경로 |
| --- | --- | --- | --- |
| 2 · train-s3034 | 내다 · 내구 | 법정 내구 연한 | 스칼라 한도 |
| 5 · train-s3103 | 서다 · 설 | 설 연휴가 길고 | 관형형과 명사 경로, 용언 표제어 미식별, 종결형 경쟁 정책 범위 밖 |
| 5 · train-s4385 | 서다 · 설 | 설 연휴 동안 | 스칼라 한도 |
| 6 · train-s2536 | 알다 · 안 | 안 나와요 | 관형형·부사·명사 경로, 용언 표제어 미식별, 종결형 경쟁 정책 범위 밖 |
| 8 · train-s3988 | 열다 · 연 | 연 1.1%의 완만한 상승 | 관형형·관형사·명사 경로, 용언 표제어 미식별, 종결형 경쟁 정책 범위 밖 |
| 9 · train-s3013 | 오다 · 올 | 올 1분기에도 | 스칼라 한도 |
| 10 · train-s2568 | 잇다 · 이어 | 이어 사안의 | 부사와 용언 경로, 경쟁 용언은 있으나 대상에 지지된 격 논항이 없음 |
| 11 · train-s3948 | 타다 · 타 | 타 e러닝 업체 | 스칼라 한도 |
| 11 · train-s2662 | 타다 · 타 | 타 지역보다 | 부사·관형사·명사 및 연결형·종결형 경로, 용언 표제어 미식별, 지지된 격 논항 없음 |
| 12 · train-s2619 | 하다 · 해 | 2010년 한 해 | 스칼라 한도 |

분석된 추가 반환 5개에서는 관측한 주격 또는 목적격 논항이
없었다. 절 사이 귀속 오류나 문형 레코드 누락이 이 5개의
결과를 직접 만들었다는 근거는 찾지 못했다. 현재 제외 정책은
종결형 용언과 목적격의 경쟁 문형을 요구한다. 이 자료의 기존
추가 반환 대부분은 명사·관형사·부사와 용언 사이의 경쟁이다.

## 재현

Apple M1 Max, macOS 26.6.2, Rust 1.97.0, Node.js 26.11.1에서
[미사용 GSD 다중 반환 평가](2026-12-02-contextual-gsd-multiple.md)의
고정 작업, 정답, 자원으로 실행했다. 원천 작업의 SHA-256은
`2770ba4031fa651cf1bcdfd6be1c84b57d34d071bc0c99910250f3d3dbdfa9df`다.
아래에서 `audit.jsonl`은 같은 생성기의 `audit` 출력이다.
타이밍은 진단 실행에서 질의별 WASM 상세 검색 한 번을 계측한
값이다. 같은 질의의 여러 반환에는 같은 비용이 표시되며 개별
형태 경로나 반환에 비용을 배분하지 않는다.

```sh
suite=tools/morph-compare/competition
cargo build --locked --release -p kfind-cli --features contextual-evidence --bin kfind-contextual-evidence
target/release/kfind-contextual-evidence "$full_pos" "$component" "$frames" \
  < "$out/jobs.jsonl" > "$out/native.jsonl"
node "$suite/run-contextual.cjs" "$wasm" "$full_pos" "$component" "$predicates" "$frames" \
  --verify-output-levels --measure-search < "$out/jobs.jsonl" \
  > "$out/wasm.jsonl" 2> "$out/timing.jsonl"
node "$suite/audit-contextual-returns.cjs" "$out/jobs.jsonl" "$out/audit.jsonl" \
  "$out/reviewed-gold.jsonl" "$out/wasm.jsonl" "$out/timing.jsonl" > "$out/returns.jsonl"
```
