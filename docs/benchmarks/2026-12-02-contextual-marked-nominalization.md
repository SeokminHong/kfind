# 격 표지가 붙은 명사화 절과 동형 명사

기준은 `87371da05e234aa1e9760b4fd188fda9aa87fb25`다.
격을 가진 명사화 절의 내부 논항과 동형 명사구를
함께 확인하기 위해 KAIST train에서 명사화 절 7개와 동형 명사구
10개를 추출하고 원문을 검토했다. 기존 명사화 대조에서 사용한
표제어군과 문서 ID를 제외했다.

명사화 절에는 원천 분석에서 주격 또는 목적격이 붙은 내부 논항과
별도의 상위 서술어가 있다. 명사구에는 관형사 또는 관형형 수식어가
있다. 양쪽 모두 격 표지가 붙은 전체 표적을 채점했다. 첫 분할은
`오기`, `흐름`, `주기`의 세 형태를 포함한다. 예를 들어
시간이 오기를 기다리는 원문과 오기로 강자가 됐다는 원문에서
`오다`의 반환을 대조한다. `흐르다`와 `주다`도 절 안의 논항과
명사구 수식을 각각 확인했다.
[KAIST 원천](https://github.com/UniversalDependencies/UD_Korean-Kaist/blob/r2.18/ko_kaist-ud-train.conllu) ·
[격 표지와 절 명사화 연구](https://www.kci.go.kr/kciportal/landing/article.kci?arti_id=ART002701383)

## 검색 결과

행렬은 TP/FP/TN/FN, 지표는 정밀도·재현율·F1의 백분율이다.
이 대조의 원래 평가에서 별도 검색 계약 검토가 필요한 위치는
0개여서 원래·계약 값이 같다.

| 검색 정책 | 원래·계약 행렬 | 원래·계약 P/R/F1 % |
| --- | ---: | ---: |
| Smart | 7/10/0/0 | 41.18/100.00/58.33 |
| Syntax Precision | 7/4/6/0 | 63.64/100.00/77.78 |
| Frame Precision | 7/4/6/0 | 63.64/100.00/77.78 |

16개 원문에서 17개 위치를 채점했다. 자동·명시 품사 및
NFC·NFD에서 결과가 같았고, 채점 범위 밖의 반환은 0개였다.
통사와 문형을 각각 사용한 128개 실행을 Rust와 WASM으로
대조했다. WASM의 경량·요약·상세 반환 범위도 각 정책 안에서
같았다.

## 형태 경로 복원의 효과

구성 실험은 명사형 전성 어미 뒤 조사 연쇄를 기존 조사 검증기로
확인했다. 복원된 경로에서 내부 논항과 상위 서술어의 연결은
미확정 상태로 관측했다. 예를 들어 `시간이 흐름에 따라`에서
`시간이`를 `흐르다`와 직접 잇는 후보가 생겼지만 `따라`에
붙는 후보도 남았다.

전성 어미 경로가 생기면 무조건 유보하던 첫 실험에서는 기존
확인 12개 중 네 음성 위치가 다시 반환됐다. 후속 실험에서는
어휘 용언이 구성한 명사화 절에 명사구의 직접 관형 수식을
그대로 부여하지 않고, 가능한 다른 내부 논항이나 왼쪽 성분의
역할을 확인했다. 이 방식은 한 위치를 되찾았지만 별도 대조
음성 5개를 다시 반환했다. 자동·명시 품사와 통사·문형 정책에서
차이는 같았다. 새 대조 17개에서 이 실험의 원래·계약 행렬은
7/9/1/0, 정밀도·재현율·F1은 43.75/100.00/60.87%였다.

관형형과 고유 명사 경로를 함께 가진 선행어, 관형형과 다른
용언 활용으로 모두 분석되는 선행어가 남았다. 내부 논항이
관측되지 않았다는 이유로 유효한 명사화 절을 배제할 수는 없다.
후속 실험의 선택 방식은 적용하지 않았다. 격이 붙은 명사화
경로를 관측하는 것과 그 경로가 실제 절을 구성한다고 판정하는
것에는 다른 근거가 필요하다.
[국립국어원 명사화 기능과 파생 명사의 대조](https://www.korean.go.kr/front/onlineQna/onlineQnaView.do?mn_id=90&pageIndex=1&qna_seq=327973)

## 재현

원천은 UD Korean-Kaist r2.18 train이며 SHA-256은
`6f99de7e21b8119022831afda52643dd8ff60ea386f2679c938dd7f652725d94`다.
작업 파일은 `5a03bed58c09a3b7d192de7e65dad2777ad1631dce77957f990850a22503c057`,
정답은 `c9612c764a05788f60a4b9894af1af478415229b36f51e8bc30fe9fe3220cc4f`다.
[원천 라이선스](https://github.com/UniversalDependencies/UD_Korean-Kaist/blob/r2.18/LICENSE.txt)

```sh
suite=tools/morph-compare/competition
node "$suite/contextual-marked-nominalization.cjs" "$kaist_train" \
  "$suite/contextual-nominalization-final.tsv" \
  "$suite/contextual-nominalization-reserve.tsv" > "$fixture"
node "$suite/contextual-reserve.cjs" jobs "$fixture" > "$jobs"
node "$suite/contextual-reserve.cjs" gold "$fixture" > "$gold"
```

[검색 실행 및 채점](../../tools/morph-compare/competition/README.md#실제-smart-반환의-문맥-실험)
