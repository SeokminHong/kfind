# 전체 문서 평가의 호격 조사와 여격 축약

2026-12-03. 최초 기준 `f2f9c28d`, 조사 변경 직전 `7a49f82313cdde5f63b795d7c447a89c19afdb06`,
후보 `a61920de63b8a712beba31ce92f03d8c83fa5b74`.

## 원문과 채점

기존 제품 평가에 쓰지 않은 문학, 박물관 해설, 기술 문서에서 본문 167문단, 50,473바이트를
추출했다. 질의·문서 16쌍과 원문 정답 111개 범위를 지정한 뒤 검색을 실행했다. 정답이 없는
세 쌍도 문서 전체를 검색했다.

- 문학 [메밀꽃 필 무렵](https://ko.wikisource.org/w/index.php?oldid=426852)
  100문단. 소설의 1936년 표기와 발화를 포함한다.
- 국립중앙박물관 [월인석보 권20](https://www.museum.go.kr/MUSEUM/contents/M0501000000.do?relicRecommendId=623200&schM=view)
  10문단. 소장품 설명과 문단 안의 캡션을 포함한다.
- Rust 한국어 책 [소유권이 뭔가요?](https://github.com/rust-kr/doc.rust-kr.org/blob/cbbea2ca830cb0c090651111b3a18f5d5beabace/src/ch04-01-what-is-ownership.md)
  57문단. 코드 블록을 제외한 산문을 사용한다.

Raw는 잠근 정답, Reviewed는 원문 재검토 결과다. Raw와 Reviewed의 범위는 같았다.
Contract-adjusted는 명사형 `걸음`·`웃음`과 사전에 등록된 같은 품사의 `울리다` 경로에
6개 범위를 추가한다. 사용자 의도는 세 쌍으로 별도 주석했다. `걷다`에서 휘장·전을
걷는 두 범위를 빼고 `건너다`에는 실제로 이동하는 `건너간다`를 더한다. 프로그래밍 문서에서는
`사용하다`로 표현한 행위를 찾는다. 이 세 쌍의 정답 범위는 36개다.

## 표준 검색과 복구

TP·FP·FN은 전체 문서의 정확 UTF-8 범위 집계다. 정확 범위의 음성 전체 크기가 정의되지
않으므로 TN은 별도 음성 질의·문서 쌍에서 센다. 첫 두 기준의 명시 품사와 무품사 Smart 결과,
그리고 후보의 두 결과는 각각 일치했다.

| 실행 | Raw 및 Reviewed TP / FP / FN | 정밀도 / 재현율 / F1 | Contract-adjusted TP / FP / FN | 정밀도 / 재현율 / F1 | TN |
| --- | ---: | ---: | ---: | ---: | ---: |
| 최초 Smart | 109 / 15 / 2 | 87.90 / 98.20 / 92.77 | 115 / 9 / 2 | 92.74 / 98.29 / 95.44 | 3 |
| 변경 직전 Smart | 109 / 14 / 2 | 88.62 / 98.20 / 93.16 | 115 / 8 / 2 | 93.50 / 98.29 / 95.83 | 3 |
| 후보 Smart | 111 / 12 / 0 | 90.24 / 100 / 94.87 | 117 / 6 / 0 | 95.12 / 100 / 97.50 | 3 |
| 최초 Exploratory | 109 / 43 / 2 | 71.71 / 98.20 / 82.89 | 115 / 37 / 2 | 75.66 / 98.29 / 85.50 | 2 |
| 후보 Exploratory | 111 / 39 / 0 | 74.00 / 100 / 85.06 | 117 / 33 / 0 | 78.00 / 100 / 87.64 | 2 |

`나귀야`와 `나귀에겐`은 질의와 앵커를 통과했지만 조사 규칙에 해당 끝부분이 없어 각각
`나귀`, `나귀에`를 반환했다. 후보는 두 어절 전체를 반환한다. 호격의 받침 조건,
복수 표지 뒤 호격, 여격과 주제 보조사의 전이·축약을 독립적으로 검사했다.
호격이 용언 명사형에 붙어 `남아`를 `나다`로 열거나 이미 확인된 대명사·지정사 분석
`뭐야`의 대명사 범위를 확장하는 경로는 차단했다. 근거는 국립국어원의
[호격 조사 문답](https://www.korean.go.kr/front/onlineQna/onlineQnaView.do?mn_id=216&qna_seq=305780)과
[한국어 조사 결합 연구](https://oak.go.kr/repository/journal/19886/NRF029_2014_n57_223.pdf#page=12)다.

고정 UD 5,035행의 명시 품사 반환 범위는 동일하다. 무품사 검색의 변경 1건은
`이야기했다`에서 대명사 `이`를 제거한 음성 개선이다. 문서 감사에서 보정 후 남은 범위는
`기울어졌다`의 내부 `울어졌다` 1건, `건너간다` 1건, `당나귀` 내부 3건과 `나귀새끼` 내부
1건이다. `건너간다`는 동작을 찾는 사용자 의도에 포함된다. User Intent에서 Smart는 두 기준과
후보 모두 36 TP / 4 FP / 0 FN, 정밀도 90.00%, 재현율 100%, F1 94.74%다. 두
Exploratory 실행은 36 TP / 15 FP / 0 FN, 정밀도 70.59%, 재현율 100%, F1 82.76%였다.

후보 Exploratory는 표준 Smart에 27개 범위를 더 반환했다. 이 표준 원문에서 신규
복구 정밀도는 0/27이다. 예를 들어 `울다`에 `웃었다`가 포함되고 `작동하다`에 `동작할`이
포함된다. 자연 키 오류의 양성 분모에는 이 표준 원문을 사용하지 않는다.
[두벌식 오류 ablation](2026-12-03-dubeolsik-key-recovery.md)과
[지역 종결형](2026-12-03-regional-polite-ending.md)은 각각 자연 오류 원문을 평가한다.
이 세 문서는 수정에 사용한 뒤 회귀군으로 전환했다.

## 재현과 실행 비용

소스는 위 링크에서 내려받아 `buckwheat.html`, `museum.html`, `ownership.md`로 저장한다.
추출 본문의 SHA-256은 생성기가 확인한다. Raw 및 Reviewed JSONL의 SHA-256은
`c2b7ba0c22e5b1412af013ce641087707e3fcb8e69a34df13dfa1d9cef3dd107`, 계약 보정은
`20cf80a91c93dd3f70b0ed26c6e39a17c8a90f9975590636673d8492d5568271`, 사용자 의도는
`861a640e720377ecafddd73e4866c9088a28bc474e743c96f1903542ad7ec5d8`이다. 고정 UD
JSONL의 SHA-256은 `cc93f8adb2f9b640927bcb4d0fe01b9a23d76c5f720f6229c23064dbfd05008f`다.

```sh
python3 tools/morph-compare/real_corpus/natural_particle_survey.py "$sources" --scoring raw > "$cases"
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml
"$runner" boundary full-pos smart "$cases" "$explicit"
"$runner" untagged full-pos smart "$cases" "$smart"
"$runner" robustness full-pos exploratory "$cases" "$exploratory"
scripts/benchmark-run.sh run --name vocative-dative -- \
  python3 tools/morph-compare/measure-smart.py "$input" "$output" \
  --baseline "$baseline_runner" 7a49f823 "$full_pos" "$component" "$predicates" \
  --candidate "$candidate_runner" a61920de "$full_pos" "$component" "$predicates"
```

Apple M1 Max, macOS 26.6.2 (25G83), Rust 1.97.0 release, Python 3.14.8.
양쪽 Full POS·성분 리소스와 확장 사전은
[동일한 배포 자원](2026-12-03-report-concessive-document-audit.md#성능과-재현)을 사용했다.
각 프로세스는 예열 1회 후 순서를 교대로 5회 측정했다. 값은 중앙값 [최소, 최대]다.

| 입력·실행 | 초기화 ms | 건/s | p95 ms | 최고 RSS KiB |
| --- | ---: | ---: | ---: | ---: |
| UD 기준 | 62.053 [61.440, 62.476] | 20,185.0 [20,025.7, 20,264.8] | 0.1290 [0.1279, 0.1303] | 74,128 [74,000, 74,176] |
| UD 후보 | 62.172 [61.615, 62.740] | 20,013.2 [19,854.7, 20,378.8] | 0.1283 [0.1273, 0.1294] | 74,272 [74,016, 74,512] |
| 문서 기준 | 61.575 [61.305, 62.731] | 2,716.8 [2,673.8, 2,731.6] | 1.0268 [1.0218, 1.0527] | 64,448 [64,240, 64,496] |
| 문서 후보 | 61.469 [61.382, 61.948] | 2,715.5 [2,623.6, 2,723.6] | 1.0393 [1.0318, 1.0873] | 64,512 [64,304, 64,608] |

고정 UD 처리량 중앙값은 −0.85%, p95는 −0.54%다. 문서 중 더 느린 후보 집계는
p95 +1.22%이고 반복 측정 범위가 겹친다.
