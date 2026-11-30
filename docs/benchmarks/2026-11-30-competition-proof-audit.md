# 경쟁 후보 배제 근거 감사

기준선은 `556c329a`다. `competing_analyses` 진입점의 직접 조건
77개를 조사 단위로 삼았다. 하위 분기 하나에 문법과 의미 근거가
섞여 있으면 해당 조건은 보강이 필요한 것으로 표시했다.
후보에서는 기존 조건 14개를 실행 경로에서 제거했다. 피수식어 조건
1개는 관측 결과만 남기며, 종결 어미 조건 1개는 위반 범위를 반환한다.
기존 방식으로 실행되는 61개에는 일부 분기만 정리한 조건이 포함된다.

| 대상 | 확인한 근거 | 후보 브랜치의 처리 |
| --- | --- | --- |
| 종결 어미 `ending.prospective-final` | 활용 경로가 실제로 소비한 종결 어미 뒤에 같은 어절의 문자가 남는다. 위반의 대상은 해당 활용 경로다. | 제약 식별자, 분석 범위와 남은 문자의 원문 범위로 판정한다. |
| `argument::has_invalid_conditional_copula` | 받침 명사 뒤 `-라면`은 생략형 지정사 경로로 성립할 수 없다. 그러나 이 함수가 제외하던 대상은 `-라면`을 소비하지 않은 명사 후보였다. | 어미 자체의 결합 검증을 재사용하고 다른 분절의 미판정은 보존한다. |
| `selection::has_incompatible_argument`와 `has_content_topic` | 식품, 체액, 소리, 자산, 사람, 동물, 내용 및 글자 등의 의미 부류가 경쟁 서술을 지지한다. 일반 명사 뜻이나 사전에 제시된 일부 문형으로 다른 서술의 불성립이나 생략 부재를 입증할 수 없다. | 호출부와 모듈을 제거했다. |
| `argument`의 `has_independent_entry_frame`, `has_clause_final_go_frame`, `has_counted_circuit_frame`, `has_late_schedule_frame`, `has_directive_with_origin_and_direction`, `has_volitional_clause` | 장소·방향·수량·일정 또는 말하는 사람의 범주로 경쟁 분석을 선택했다. 조사 결합이 확인돼도 그 체언의 통사적 귀속이 하나로 정해지지 않는다. | 강제 배제 분기를 제거했다. |
| `modifier::missing_nominal_head` | 인접한 피수식어가 검색되지 않은 사실로 관형 구성의 불성립을 판정했다. 사전 미등재, 인접하지 않은 성분과 생략은 배제할 수 없다. | 체언 또는 보조 용언이 확인된 범위를 증거로 기록한다. 부사와 관형 분석을 모두 뒷받침하는 국소 경로가 관측되면 모호성으로 기록하며, 피수식어를 찾지 못하면 미판정이다. |
| `partitive::rejects_counting_conflict` | 집합의 사람·장소 분류로 동형 후보를 제외하는 분기와, 단위를 명시한 수량 구조를 읽는 분기가 있다. | 의미 부류 분기를 제거했다. 단위가 확인되어도 동형 후보 배제에 충분한지는 추가 검토 대상이다. |
| `quantity::has_parenthesized_currency_modifier` | 괄호 양쪽의 통화 단위 차이로 수식어 읽기를 선택했다. 괄호 안에 명사와 가격을 나란히 적은 분절까지 배제하지 못한다. | 금액 전용 문맥 배제를 제거했다. |
| `nominal::has_repeated_organization_title`, `has_former_office_determiner`, `has_adnominal_instead_of_pronoun_topic`, `has_final_occurrence_nominalization` | 기관·직함 반복, 발생 주어, 겹문장의 성분 배치를 전제로 다른 가능성을 제외했다. 해당 단어의 뜻이나 경쟁 경로의 성립이 배제 근거였다. | 강제 배제 분기를 제거했다. |
| `nominal::has_short_negation_frame`, `has_competing_whole_nominal` | 발생 주어의 의미, 특정 소재와 후속 용언의 결합으로 후보를 제외하는 분기가 있었다. | 해당 분기를 제거했다. 의무·금지 구성과 합성어·한자 주석 관련 분기의 배제 근거는 별도 검토 대상이다. |
| `has_competing_property_adjective` | 특정 평가 형용사, 장소 및 인용 표기의 조합이 경쟁 분석을 지지했다. | 문맥 분기를 제거했다. 붙여 쓴 어절의 실제 품사·성분 범위는 구조 검증과 대조가 필요하다. |

## 남은 판정의 근거

다음 조건들은 같은 진입점에서 실행된다. 제약과 원문 위반 범위가
독립적으로 확인되기 전에는 정당화된 판정으로 집계하지 않는다.

- **논항과 절.** `lacks_purpose_clause_host`, `has_jiyo_object_frame`,
  `has_humble_transitive_frame`, `has_object_inside_adnominal_result`,
  `has_future_adnominal_instead_of_accusative`, `has_topic_before_independent_predicate`,
  `demonstrative::has_demonstrative_frame`. 한 문장 안에 있는 성분의
  소속, 이동 목적절이 걸리는 서술어와 생략을 개별 확인해야 한다.
- **수량과 정도.** `has_counted_unit_copula`, `has_spaced_dictionary_numeric_unit`,
  `has_elapsed_measure_frame`, `has_quantifying_adverb_frame`,
  `has_quantity_nominal_conflict`, `has_comparative_adverb_frame`,
  `has_quoted_name_instead_of_degree`, `has_object_before_han_and_final_copula`,
  `has_postnominal_count_frame`, `has_concessive_particle_frame`,
  `has_nominal_instead_of_future_adnominal`, `has_comparative_nominal_frame`.
  수량구의 성립과 같은 위치의 명사·용언 형태가 불가능하다는 근거를
  따로 확인해야 한다.
- **부정과 보조 용언.** `has_negative_connective_instead_of_future_question`,
  `has_incompatible_negative_auxiliary_host`, `has_ha_inflection_instead_of_noun`,
  `has_competing_state_auxiliary`, `has_completion_auxiliary_instead_of_pronoun`,
  `has_conflicting_honorific`. 보조 용언의 허용 문형은 어휘 고유 제약이다.
  다만 대상 경로 자체가 해당 보조 용언을 요구하는지, 독립 용언이
  같은 자리에 성립하는지 확인해야 한다.
- **수식과 소유·주제.** `has_nominal_head_after_alternating`,
  `has_nominal_head_instead_of_resultative_adnominal`,
  `has_adverb_between_argument_and_predicate`, `has_degree_adverb_in_predicate_frame`,
  `has_adverb_instead_of_inferred_nominalization`,
  `has_topic_instead_of_propositive_adnominal`, `has_pronoun_topic_instead_of_adnominal`,
  `has_copular_topic_instead_of_adverbial`. 수식이나 주제 읽기와 동형 후보의
  불성립을 따로 증명해야 한다.
- **연결·인용·종결.** `has_hago_predicate_frame`,
  `has_competing_iran_particle_analysis`, `lacks_contracted_quotative_head`,
  `has_adverb_instead_of_hao_final_u`, `has_competing_hao_connective`,
  `has_nominal_quotative_frame`, `has_whole_alternative_conjunction`,
  `overlaps_competing_ending`, `has_nominal_quotative_rera`,
  `has_competing_wa_analysis`, `has_sentence_initial_concessive_adverb`,
  `has_nominal_frame_for_volitional`, `has_nonpredicate_report_frame`.
  특히 인용 머리를 찾지 못한 경우와 토큰 안에서 결합 경계를 실제로
  위반한 경우를 분리해야 한다.
- **어절과 구성 성분.** `contraction.ha-gi`, `has_competing_nominal_with_gu`,
  `has_bound_nominal_prefix`, `has_bound_nominal_suffix`,
  `has_nominal_instead_of_deictic_contraction`, `has_fused_nominal_in_question`,
  `has_predicate_instead_of_inner_nominal`, `has_predicate_instead_of_inner_adverb`,
  `has_nama_proper_name_frame`, `has_nominal_interrogative_frame`,
  `has_derived_doeda_instead_of_independent_verb`, `has_competing_derived_predicate`.
  접사 이형태와 사전 정렬은 직접 근거로 사용할 수 있다. 더 긴 분석의
  존재와 분석 자원에서 특정 분절을 찾지 못한 경우는 따로 판단해야 한다.

`ConstraintResolver`의 구조 그래프는 이미 지지·모호·불성립·검증 불가를
표현한다. 현재 `resolve_with_selection`은 그래프에서 지지를 못 찾은
경우에도 불성립을 반환한다. 지지 부재와 실제 형태 제약 위반을 분리하는
작업, 호출부에서 해당 상태에 적용하는 보존 정책은 미완료다. 삭제된
표제어별 분기가 사용하던 세 어휘 자료를 정리했다. 기존 compact 사전에서
읽을 수 있는 명사 분류와 공개 판정 API는 사용처와 형식 호환을 추가로
확인해야 한다.

## 검색 품질과 반환 범위

기준선 `556c329a`와 후보 `b2d52f41`을 동일한 71,941행에서 비교했다.
Smart는 106행에서 UTF-8 범위 137개를 추가했다. 고정 음성 23행에서
26개, 원문 GSD 양성 70행에서 92개, 교정 GSD 양성 13행에서 19개가
추가됐다. 사라진 범위는 0개다. Token과 Any는 각각 71,941행의 ID와
전체 반환 범위가 일치했다.

행렬은 TP, FP, TN, FN 순이다. 정밀도, 재현율, F1은 백분율이다.
계약 검토는 고정 음성 1,703행, 원문 GSD 1,248행, 교정 GSD 246행이다.
원래 정답, 계약 검토와 채점 코드를 유지했다. 모든 입력에서 FNc는 0건이다.

| 입력과 버전 | raw 행렬 / 정밀도, 재현율, F1 | 계약 행렬 / 정밀도, 재현율, F1 | FPc |
| --- | --- | --- | ---: |
| 고정 음성 기준선 | 0, 2,923, 50,385, 0 / 0, 0, 0 | 1,520, 1,272, 50,345, 0 / 54.44, 100, 70.50 | 1,276 |
| 고정 음성 후보 | 0, 2,946, 50,362, 0 / 0, 0, 0 | 1,520, 1,295, 50,322, 0 / 54.00, 100, 70.13 | 1,299 |
| 원문 GSD 기준선 | 8,215, 0, 0, 1,120 / 100, 88.00, 93.62 | 9,032, 0, 190, 0 / 100, 100, 100 | 2 |
| 원문 GSD 후보 | 8,274, 0, 0, 1,061 / 100, 88.63, 93.97 | 9,032, 55, 135, 0 / 99.39, 100, 99.70 | 72 |
| 교정 GSD 기준선 | 9,277, 0, 0, 21 / 100, 99.77, 99.89 | 9,278, 0, 20, 0 / 100, 100, 100 | 2 |
| 교정 GSD 후보 | 9,282, 0, 0, 16 / 100, 99.83, 99.91 | 9,278, 5, 15, 0 / 99.95, 100, 99.97 | 15 |

별도 구성 입력 39행에서 NFC·NFD의 전체 WASM 반환 범위 78개를
확인했다. 34개에서 기준선과 차이가 났다. 피수식어가 확인되는 관형형,
국소 분석에 피수식어가 없는 사례, 의미 부류·어순이 바뀐 논항, 조건형과
지정사 경계를 다뤘다. Workspace 테스트, Clippy, 포맷 검사를 통과했다.
`verify-gold`는 원래 기대값과 163행에서 달랐다. 예를 들어 `시장에서
쌀을 삽니다`에서 식품 명사만으로 `살다`를 배제할 수 없다. `국이
맛있어서 또 먹었다`에서 동사 `있다` 질의가 `[10, 19)`의 `있어서`를
반환하는 동작은 [내부 용언의 품사 계약](../../specs/matching.md)과
충돌한다. 사전 보강 자료가 `맛있` 전체와 `있` 구성 성분을 형용사로
선언한다. 이 경우에는 앞 명사가 별개 어절인 문장까지 함께 처리하던
기존 판정에서, 같은 어절 안의 정렬된 성분만 검증하는 일반 경로를
복구해야 한다. 기준선·후보 차이 전체의 계약 위반과 미판정 분류는
남아 있다.

## 성능과 크기

Apple M1 Max, macOS 26.6.2 (25G83), Rust·Cargo 1.97.0과 Python
3.14.8에서 Smart full-pos release를 비교했다. 입력과 리소스는
[관형 분석 보고서의 SHA-256](2026-11-30-nominal-modifier-head.md#성능)과
같다. 입력마다 양쪽을 교대로 실행했다. 새 프로세스 예열 1회 후
각각 5회 측정했고 p95는 최근접 순위로 구했다. 표는 중앙값
[최솟값, 최댓값]이다.

| 입력과 버전 | 초기화 ms | cases/s | p95 ms | 최고 RSS KiB |
| --- | ---: | ---: | ---: | ---: |
| 고정 음성 기준선 | 60.951 [60.856, 61.091] | 19,857.3 [19,558.5, 19,949.1] | 0.1232 [0.1222, 0.1261] | 131,408 [131,360, 131,680] |
| 고정 음성 후보 | 61.529 [61.394, 63.438] | 19,852.6 [19,752.3, 20,010.5] | 0.1240 [0.1222, 0.1241] | 130,864 [130,800, 131,280] |
| 원문 GSD 기준선 | 60.906 [60.847, 61.075] | 29,130.7 [29,045.7, 29,343.6] | 0.0734 [0.0724, 0.0739] | 83,936 [83,888, 84,096] |
| 원문 GSD 후보 | 61.699 [61.595, 62.152] | 29,320.3 [28,282.6, 29,448.4] | 0.0734 [0.0732, 0.0754] | 83,680 [83,648, 84,208] |
| 교정 GSD 기준선 | 61.136 [60.744, 63.318] | 28,783.9 [27,583.4, 29,500.3] | 0.0739 [0.0722, 0.0764] | 84,176 [84,032, 85,008] |
| 교정 GSD 후보 | 61.673 [61.586, 63.547] | 28,903.2 [27,388.8, 29,604.6] | 0.0738 [0.0718, 0.0767] | 83,920 [83,776, 84,112] |

처리량과 p95 중앙값은 고정 음성 −0.02%와 +0.65%, 원문 GSD
+0.65%와 0.00%, 교정 GSD +0.41%와 −0.14%였다. 세 입력 모두
처리량과 p95의 반복 범위는 겹쳤다. 초기화 중앙값은 0.88~1.30%
증가했고, 고정 음성과 원문 GSD에서 반복 범위가 분리됐다.
최고 RSS 중앙값은 세 입력 순으로 544, 256, 256 KiB 감소했다.
wasm-pack 0.15.0의 Node release 기본 WASM은 3,108,081 B에서
3,053,579 B로 54,502 B(1.75%) 줄었다.

```sh
CARGO_TARGET_DIR="$runner_target" cargo build --locked --release \
  --manifest-path tools/morph-compare/runner/Cargo.toml
scripts/benchmark-run.sh run --name "competition-proof-clean-baseline-$split" -- \
  python3 tools/morph-compare/measure-smart.py "$fixture" "$output" \
  --baseline "$old_runner" 556c329a "$full_pos" "$component" "$predicates" \
  --candidate "$new_runner" b2d52f41 "$full_pos" "$component" "$predicates"
wasm-pack build crates/kfind-wasm --target nodejs --out-dir "$wasm_dir" \
  --out-name kfind --release
```

## 후속 후보 확인

`65bb9c22`에서 graph 근거 부재를 `NoPatternEvidence`로 분리했다.
요청 형태의 근거를 찾지 못한 경우에는 새 일치를 만들지 않는다.
노드 한도 초과와 유효하지 않은 범위는 기존처럼 검색 검증 오류로
보고한다. 근거를 수집한 뒤 `StructureSelection`이 근거를 걸러 내는
경로에는 위반 범위와 적용 제약의 검증이 남아 있다.

지시어의 의미와 앞뒤 표현으로 `이들·이에·이를`의 명사 분석을
제외하던 분기, 절 첫머리에서 접속 부사 분석이 있다는 이유로 용언을
제외하던 분기, 다음 어절에서 피수식어를 찾지 못한 지정사 인용 관형형
분기를 후속 후보에서 제거했다. 일반 명사의 직무와 지시·허용의 의미,
절의 위치, 국소 구간에서 근거를 찾지 못한 사실은 각각 해당 경로의
문법적 불성립을 입증하지 못한다.

`ud_morphology_cases.tsv`의 4,596행에서 `b2d52f41`과 후속 WASM의
Smart 전체 UTF-8 범위를 비교했다. 44행에서 범위가 추가됐다. 지시어
관련 36행, 지정사 인용형 5행, 절 첫 용언 3행이다. 별도 8문장을
NFC·NFD로 비교했다. `하지만 끝까지 하지는 못했다`는 문맥에 따라
생략된 목적어를 공유하는 양보절로 성립하므로 `[0, 9)`와 기존의
`[20, 29)`가 함께 남았다. `아픈 이에 약을 발랐다` 같은 명사 용례의
유효 범위를 보존했다. Workspace 테스트는 통과했다. 증가한 gold 범위의
계약 검토와 전체 코퍼스 재측정은 후속 후보의 검증 항목으로 남았다.

같은 어절에서 사전이 명사로 시작하는 합성 어간과 그 뒤의 정확한
용언 성분을 표시하면, 완결 어미 경로까지 확인한 뒤 선언의 품사를
적용했다. 같은 범위의 다른 품사·합성 경로와 노드 한도의 미판정을
보존한다. 판정에는 `DeclaredCompoundPredicatePos`와 원문의 합성
어간 범위를 기록한다.

후속 WASM과 이 변경을 `ud_morphology_cases.tsv`의 4,596행에서
비교했다. `regression.attested-property-compound.verb-contrast`의
동사 `있다` 범위 `[10, 19)`만 제거됐다. 별도 8문장의 NFC·NFD에서
`맛있어서`와 `멋있어서`의 동사 내부 범위만 제거됐고, 형용사 범위와
보조 용언 `넣어있어서`가 보존됐다. 현재 compact 리소스에서 같은
정렬 근거를 얻지 못한 `재미있어서`는 이번 검증식으로 판정하지 못했다.

### 후속 후보 품질과 성능

`556c329a`와 `6f4917ab`의 동일 고정 입력 71,941행을 비교했다.
Smart 전체 범위는 118행에서 155개가 추가됐고, 제거된 범위는 없다.
고정 음성에서 29행 32개, 원문 GSD에서 73행 98개, 교정 GSD에서
16행 25개가 추가됐다. Token과 Any의 71,941행은 각각 기준선과
전체 반환 범위가 일치했다. 채점 코드와 원래 정답, 계약 검토를 유지했다.
세 입력 모두 FNc 0건이다. 기준선의 품질 수치는 위 표와 같다.

| 입력 | raw 행렬 / 정밀도, 재현율, F1 | 계약 행렬 / 정밀도, 재현율, F1 | FPc |
| --- | --- | --- | ---: |
| 고정 음성 | 0, 2,952, 50,356, 0 / 0, 0, 0 | 1,520, 1,301, 50,316, 0 / 53.88, 100, 70.03 | 1,305 |
| 원문 GSD | 8,277, 0, 0, 1,058 / 100, 88.67, 93.99 | 9,032, 58, 132, 0 / 99.36, 100, 99.68 | 75 |
| 교정 GSD | 9,285, 0, 0, 13 / 100, 99.86, 99.93 | 9,278, 8, 12, 0 / 99.91, 100, 99.96 | 18 |

기존 `verify-gold`는 204행에서 달랐다. UD 형태 회귀 160행,
추측 종결 3행, `-서야` 7행, `-ㅁ세` 7행, `-다오` 7행,
`-지요` 16행, 겸양형 4행이다. 이 수는 개별 gold 기대값과의
차이이며, 범위 단위 FPc와 별도로 집계했다.

동일 환경, 입력·리소스, fresh process 예열 1회와 측정 5회를
사용했다. 위 명령에서 실행 이름과 후보 revision을 각각
`competition-proof-followup-$split`, `6f4917ab`로 지정했다.
표는 중앙값 [최솟값, 최댓값]이다.

| 입력과 버전 | 초기화 ms | cases/s | p95 ms | 최고 RSS KiB |
| --- | ---: | ---: | ---: | ---: |
| 고정 음성 기준선 | 61.565 [60.934, 62.747] | 19,673.6 [19,390.7, 19,839.0] | 0.1250 [0.1237, 0.1267] | 131,344 [131,056, 131,536] |
| 고정 음성 후보 | 61.842 [61.802, 63.532] | 19,551.4 [16,392.8, 19,980.9] | 0.1250 [0.1219, 0.1411] | 131,296 [130,928, 131,504] |
| 원문 GSD 기준선 | 61.116 [61.012, 61.392] | 29,273.2 [28,656.4, 29,304.2] | 0.0730 [0.0726, 0.0755] | 83,968 [83,776, 84,320] |
| 원문 GSD 후보 | 61.706 [61.612, 61.816] | 29,157.6 [28,704.1, 29,564.4] | 0.0740 [0.0727, 0.0745] | 83,808 [83,728, 83,984] |
| 교정 GSD 기준선 | 61.153 [60.972, 61.318] | 29,165.5 [28,348.5, 29,432.0] | 0.0733 [0.0718, 0.0765] | 84,432 [84,224, 84,544] |
| 교정 GSD 후보 | 61.853 [61.605, 62.753] | 29,613.6 [28,932.3, 29,772.6] | 0.0722 [0.0715, 0.0734] | 83,920 [83,824, 84,016] |

처리량과 p95 중앙값은 고정 음성 −0.62%와 0.00%, 원문 GSD
−0.39%와 +1.37%, 교정 GSD +1.54%와 −1.50%였다. 세 입력에서
처리량과 p95 반복 범위는 각각 겹쳤다. 초기화는 0.45~1.14%
증가했다. 최고 RSS 중앙값은 48, 160, 512 KiB 줄었다. 기본 Node
WASM은 3,108,081 B에서 3,043,064 B로 65,017 B(2.09%) 줄었다.

## 수량과 비교 구문의 배제 검토

수량·기간·비교에 따른 직접 조건 12개를 제거했다. 이 진입점에서
기존 방식으로 실행하는 조건은 46개다. 아래 표는 제거한 조건을
형태 검증과 문맥 추정의 근거에 따라 분류한 결과다.

| 분류 | 조건 | 확인 결과 |
| --- | --- | --- |
| 결합 선호 | `has_comparative_adverb_frame`, `has_quoted_name_instead_of_degree`, `has_quantifying_adverb_frame` | 비교 대상, 인용 속 이름, 수량이 경쟁 부사의 해석을 지지한다. 같은 범위의 체언·부사 결합을 각각 반증하지 못한다. |
| 결합 선호와 불충분한 근거 | `rejects_counting_conflict`, `has_postnominal_count_frame`, `has_concessive_particle_frame` | 단위·어림 접사·부분 집합 구조와 의미로 제한한 구매·허용 서술이 한 판정에 섞였다. 수량구가 확인되어도 용언의 종결·연결·관형형, 지정사의 가정형, 성분 생략이 별도로 성립할 수 있다. |
| 불충분한 근거 | `has_counted_unit_copula`, `has_spaced_dictionary_numeric_unit`, `has_elapsed_measure_frame`, `has_quantity_nominal_conflict` | 기존 단위·지정사·조사 검증기는 수량 후보의 형태를 확인한다. 앞 수사, 단위의 등재, 기간 표시, 더 긴 경쟁 체언은 원래 후보가 실제로 소비한 형태 제약의 위반을 확정하지 않는다. |
| 불충분한 근거 | `has_object_before_han_and_final_copula`, `has_nominal_instead_of_future_adnominal` | 앞 목적어가 인접 관형절에 귀속된다는 가정이 필요하다. 대명사 목적격이나 일정 명사가 성립해도 앞뒤 성분을 다른 절에 귀속하거나 생략할 수 있다. |

조사 이형태, 수와 단위의 범위, 지정사 결합, 총수 표제어의 단위 성분을
확인하는 경로는 유지했다. `두 시간 정도 울었다`에서는 기간 명사구를
서술어의 부가어로 두고 `정`과 보조사 `도`를 주어로 해석할 수 있다.
같은 제품 경로의 `세 시간 정도 앓았다`, 쉼표 대조군 및 명사·부사
동형을 포함한 14문장을 NFC와 NFD에서 비교했다. `개수는 두 개다`의
명사 `개`는 `[0, 3)`, `[14, 17)`의 두 범위를 유지했다.

`6f4917ab`과 이 변경의 Smart WASM 전체 반환 범위를 형태 회귀
4,596행에서 비교했다. 150행에서 UTF-8 범위 174개가 추가됐고,
사라진 범위는 0개다. native `verify-gold`는 기존 기대값과 364행에서
달랐다. UD 형태 308행, 기간·수량 부사 각 5행, 추측 종결 3행,
`-서야`, `-ㅁ세`, `-다오` 각 7행, `-지요` 18행, 겸양형 4행이다.
gold fixture, 평가 정답과 계약 검토는 유지했다.

### 수량과 비교 구문 후보 품질과 성능

`556c329a`와 `ed1da729`를 고정 입력 71,941행에서 비교했다.
Smart 결과에 185행의 UTF-8 범위 227개가 추가됐다. 고정 음성
85행 89개, 원문 GSD 78행 105개, 교정 GSD 22행 33개다.
제거된 범위는 0개다. 기준선 품질 수치는 앞의 표와 같다.

| 입력 | raw 행렬 / 정밀도, 재현율, F1 | 계약 행렬 / 정밀도, 재현율, F1 | FPc | FNc |
| --- | --- | --- | ---: | ---: |
| 고정 음성 | 0, 3,002, 50,306, 0 / 0, 0, 0 | 1,520, 1,351, 50,266, 0 / 52.94, 100, 69.23 | 1,356 | 0 |
| 원문 GSD | 8,279, 0, 0, 1,056 / 100, 88.69, 94.00 | 9,032, 60, 130, 0 / 99.34, 100, 99.67 | 79 | 0 |
| 교정 GSD | 9,288, 0, 0, 10 / 100, 99.89, 99.95 | 9,278, 11, 9, 0 / 99.88, 100, 99.94 | 23 | 0 |

동일 환경과 리소스에서 입력마다 새 프로세스를 예열 1회, 각 버전을
5회 실행했다. 위 명령에서 실행 이름을 `competition-proof-numeric-$split`,
후보를 `ed1da729`로 지정했다. 표는 중앙값 [최솟값, 최댓값]이다.

| 입력과 버전 | 초기화 ms | cases/s | p95 ms | 최고 RSS KiB |
| --- | ---: | ---: | ---: | ---: |
| 고정 음성 기준선 | 62.624 [62.289, 63.699] | 19,655.6 [19,128.9, 19,824.4] | 0.1243 [0.1225, 0.1288] | 131,648 [131,344, 132,352] |
| 고정 음성 후보 | 62.959 [62.394, 65.422] | 19,865.4 [19,183.7, 19,987.7] | 0.1244 [0.1227, 0.1281] | 131,392 [131,328, 131,456] |
| 원문 GSD 기준선 | 61.773 [61.153, 63.662] | 29,053.4 [27,272.2, 29,262.5] | 0.0741 [0.0730, 0.0779] | 84,016 [83,808, 84,400] |
| 원문 GSD 후보 | 62.923 [61.731, 64.425] | 29,387.6 [26,516.4, 29,705.8] | 0.0748 [0.0719, 0.0794] | 83,888 [83,824, 84,192] |
| 교정 GSD 기준선 | 61.361 [61.099, 61.364] | 29,313.8 [29,266.5, 29,371.4] | 0.0726 [0.0721, 0.0727] | 84,192 [83,984, 84,256] |
| 교정 GSD 후보 | 62.026 [61.851, 62.500] | 29,892.3 [29,575.4, 30,023.7] | 0.0717 [0.0709, 0.0717] | 83,952 [83,920, 83,968] |

처리량과 p95 중앙값은 고정 음성 +1.07%와 +0.08%, 원문 GSD
+1.15%와 +0.94%, 교정 GSD +1.97%와 −1.24%였다. 교정 GSD는
초기화와 처리량, p95의 반복 범위가 분리됐다. 초기화 중앙값은
0.53~1.86% 늘었고 최고 RSS 중앙값은 128~256 KiB 줄었다.
기본 Node WASM은 3,108,081 B에서 2,996,025 B로 112,056 B 줄었다.
