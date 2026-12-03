# 공개 기술 원문의 자연 교정 평가

공개 저장소 3곳의 교정 PR 8개에서 Git 병합 커밋과 첫 부모의 원문을 고정했습니다.
한국어 문서 7개와 실제 JavaScript 주석 파일 1개를 사용합니다. 교정 전·후 문서 각각에
양성 질의 8개와 음성 질의 3개를 적용합니다. 양성 지점 31개 중 교정 표적은 8개입니다.
[원문 커밋, SHA-256과 정답 바이트 범위](assets/2026-12-04-natural-git-evaluation/cases.json)
에 명시한 UTF-8 token 범위로 문서 전체를 평가합니다. [MDN 날짜 문서 교정](https://github.com/mdn/translated-content/pull/22399),
[React 코드 주석 교정](https://github.com/reactjs/ko.react.dev/pull/574),
[Kubernetes 용어 문서 교정](https://github.com/kubernetes/website/pull/53134)

기준 `18e71e6b24c993cd2f627b5d1e4ce2627e07eeca`와 비동기 리소스 후보
`d20129f2f1c6e79b32e75be8ab501f86615b92ac`의 공개 Node.js API를 비교했습니다.
동일한 Full POS, compact component, 보강 용언, 문형 자료를 사용했습니다.
두 빌드는 66개 반환 배열과 검증 상태가 모두 같았습니다.
[원문 범위별 관측](assets/2026-12-04-natural-git-evaluation/observations.jsonl)

## 표준 검색과 오류 복구

각 칸은 TP/FP/TN/FN과 정밀도·재현율·F1(%)입니다. 문서 지표는 문서에서 일치가
한 번 이상 나타났는지를 평가합니다. 정확 범위 지표에서 TN은 아무 범위도 반환하지
않은 음성 질의·문서 쌍입니다. Contract review 0건으로 raw와 contract-adjusted가
같습니다. 세 정책의 검증 완료율은 각각 22/22(100%)였습니다.

| 원문 · 정책 | 문서 raw = contract-adjusted | 정확 범위 raw = contract-adjusted |
| --- | --- | --- |
| 교정 후 · Smart, Fuzzy, Fuzzy+Precise 각각 | 8/0/3/0 · 100/100/100 | 31/0/3/0 · 100/100/100 |
| 교정 전 · Smart | 6/0/3/2 · 100/75.00/85.71 | 24/0/3/7 · 100/77.42/87.27 |
| 교정 전 · Fuzzy, Fuzzy+Precise 각각 | 8/0/3/0 · 100/100/100 | 28/0/3/3 · 100/90.32/94.92 |

두 복구 정책은 Smart의 FN 7개 중 4개를 복구했습니다(57.14%). 새 일치 4개가
모두 정확한 범위였으며 새 FN·FP와 부분 범위에서 정확 범위로의 전환은 각각 0개입니다.
교정 표적만의 micro 재현율은 5/8(62.50%), 유형별 macro 평균은 65.00%입니다.
자연 표기에서 관찰한 차이로 분류하며 물리 키 입력 과정은 확인할 수 없습니다.

| 관찰한 오류 유형 | 편집 표적 정확 범위 |
| --- | ---: |
| 음절 한 곳의 표기 차이 | 3/5 |
| 표적 다음 지정사 표기 | 1/1 |
| 여러 음절의 표기 차이 | 0/1 |
| 조사 이형태 | 1/1 |

남은 세 표적은 서로 다른 조건을 보여 줍니다.

- `따마다`의 질의 `n:때`는 한 음절 명사에서 바뀐 음절을 검사할 고정 표제어
  앵커가 없습니다. 현행 음절 복구 계획은 둘 이상의 음절을 가진 앵커에 이 분기를
  만듭니다. [MDN 자료 구조 교정](https://github.com/mdn/translated-content/pull/22421)
- `시단대`는 `n:시간대`로 복구됐습니다. 조사까지 있는 `시단대로`는
  `n:시단`에서 기존 명사와 조사 경로 전체를 반환했습니다. 같은 조건에서
  `시간태로`는 `n:시간대`로 복구됐습니다. [MDN 날짜 문서 교정](https://github.com/mdn/translated-content/pull/22399)
- `애플레키에션이`는 표제어의 세 음절에서 모음 차이가 있습니다. 현행 국소 편집
  한 번의 가설로는 세 위치를 함께 복원할 수 없습니다. [React 설치 문서 교정](https://github.com/reactjs/ko.react.dev/pull/953)

이 결과의 단위는 세 저장소의 교정 표적입니다. 키 순서 교환과 키 누락은
[독립 두벌식 평가](2026-12-03-dubeolsik-key-recovery.md)의 별도 표본으로 측정합니다.

```sh
node docs/benchmarks/assets/2026-12-04-natural-git-evaluation/run.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE
```
