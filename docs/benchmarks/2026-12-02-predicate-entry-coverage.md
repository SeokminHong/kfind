# 일반 활용의 표제어와 문형 조회

GSD 원문 보존 분할에서 독립 표제어 43개를 고정했다.
종결형 17개, 관형형 15개, 연결형 11개다. 표제어를 찾은 뒤
한국어기초사전에서 정답 품사의 문형을 조회했다. 정답 문형이
원천에 존재하는 43개 표본을 사용했다. 자료는 일반 활용의
분절·융합 사례를 검사하는 표적 표본이다.

| 표제어 근거 | 정답/추가/정답 누락 | 정답 문형 조회 | Smart 표적 전체 반환 정답/추가 |
| --- | ---: | ---: | ---: |
| 기존 모음 연결형 근거 | 0/0/43 | 0/43 | 0/0 |
| 직접 분리된 어간과 어미 | 19/24/24 | 19/43 | 19/17 |
| 원천 사전 전체 표면의 활용 표현 | 11/1/32 | 11/43 | 11/1 |
| 형태 경로의 접사 범위와 원천 활용 표현 | 10/9/33 | 10/43 | 10/5 |
| 네 근거를 합산 | 38/34/5 | 38/43 | 38/23 |
| 정답 표제어 지정 Smart | 43/0/0 | 43/43 | 43/0 |

개별 근거는 두 품사와 해당 경로의 끝 어미를 분리한다. 직접
어간 방식은 독립 어미와 원문상의 연속 범위가 있는 형태 경로를
사용한다. 접사 방식은 명사나 어근 뒤에 붙은 접사·어미 레코드의
정확한 원문 범위, 접사 품사, 마지막 어미가 원천 사전의 활용
표현과 일치할 때 그 접사의 표제어를 같은 경로에 연결한다.
전체 표면 방식은 같은 표면의 원천 활용형을 별도 대조한다.

추가 수치는 정답 외 후보의 관측 건수다. 실제 문장의 가능한
경쟁 해석도 포함되므로 오탐으로 간주하지 않는다. 식별 후보에
가능한 음성 전체 목록이 없어 TN의 모집단은 정의하지 않았다.
Raw와 계약 보정은 동일하며 검토 0건이다. 결과는 표제어
포함률과 문형 조회 가능률이며 선택 정확도는 별도 평가한다.

누락은 `거쳤다`, `나눴다`, `올렸다`, `탔다`, `알려지고`였다.
독립 어간·어미가 원문에서 맞닿아 있지 않거나 원천 활용 표현이
전체 표면을 포함하지 않았다. 정답 표제어를 지정한 Smart는
다섯 범위를 모두 반환했다. 문맥과 품사를 더해도 추가 후보가
23개 남아 이 근거를 단일 표제어 선택에 사용하지 않았다.

## 재현

GSD 주석과 동일한 원문을 `verify-local-structure`로 실행해
NFC의 경로를 입력한다. 아래 `inflexions`는 성분 자원을 만들 때
사용한 MeCab 원천 `Inflect.csv`다. SHA-256은
`ff9a82d6f97aa75b86f03c33e2d615486200d7433f1c86c2e33a8c18d647064c`다.
표제어 주석 SHA-256은
`e3412ca782f77bcee6b172580b5020ef862abb2676c549991ffb64b4a30708cc`다.

```sh
suite=tools/morph-compare/competition
corpus=tools/morph-compare/local-structure-gsd-source-reserve.tsv
cargo run --locked --release -p kfind-testkit --bin verify-local-structure -- \
  "$component" "$corpus" > "$observed"
python3 "$suite/predicate_entry_coverage.py" "$suite/predicate-entry-reserve.tsv" \
  "$corpus" "$observed" "$inflexions" "$frames" > "$candidate_lemmas"
node "$suite/predicate_entry_replay.cjs" "$wasm_dir" "$full_pos" "$component" \
  "$predicates" "$candidate_lemmas" > "$returns"
```

[모음 연결형 표제어 근거](2026-12-02-connective-lemma-evidence.md) ·
[GSD 원문의 주석과 범위](2026-12-02-local-structure-gsd-reserve.md) ·
[문형 자원](2026-12-02-contextual-competition-profiles.md)
