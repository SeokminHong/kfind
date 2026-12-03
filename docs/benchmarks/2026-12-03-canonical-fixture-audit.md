# Canonical 평가 자료와 채점 검토

`d22c9746bbe05b21e118c722ece75d4905900b48`에서 UD Korean-Kaist r2.18 test를
원자료와 사전 검토 목록으로 다시 생성했다. 양성 500건과 음성 500건은 고유 원문
745문장에 해당한다. 양성은 434문장, 음성은 422문장을 사용했고 111문장이 양쪽에
있었다. 같은 JSONL의 양성·음성이 독립 문서에서 온 것으로 해석하면 틀린다.

생성기는 양성과 동일한 표제어·품사 쌍이 정렬된 형태소 주석에 없는 다른 문장을
찾는다. 음성 500건에 대한 전수 검색에서 양성의 원래 UTF-8 목표 문자열이 대응
음성의 어느 위치에라도 나타난 것은 3건이다. `그렇다`의 `그`, `사실로부터`의 `실로`,
`전망해야`의 `전`은 모두 더 긴 어형 내부에 있었다. 이 검사는 양성에 지정된 동일
표면을 찾으며, 어미가 달라진 경쟁 분석 전체를 계수하지 않는다. 같은 표면의 품사와
경계를 겨루는 독립 진단에는 [hard-negative 자료](../../tools/morph-compare/hard-negatives.jsonl)를
포함해야 한다. KSL의 500건도 같은 방식으로 센 결과 고유 문장 293개, 양성 187개,
음성 170개, 두 집합의 공통 64개였다. 두 평가의 단위는 문장 수가 아닌 검색 작업 수다.

## 고정 채점 재실행

CoNLL-U 정렬 결과에 대한 Raw와 기존 registry를 적용한 Contract-adjusted를 함께
기록했다. 검토 3건은 정렬 오류 재분류 1건과 비표준 입력 제외 2건이다. Raw 양성은
표적과 반환이 겹치는지, 음성은 문장 어디에서도 반환하지 않는지 확인했다. 변경된
정답이나 문법적 해석으로 Raw를 덮어쓰지 않았다.

| Native 설정    | Raw TP/FP/TN/FN · 정밀도/재현율/F1 (%) | Contract-adjusted TP/FP/TN/FN · 정밀도/재현율/F1 (%) |
| -------------- | -------------------------------------- | ---------------------------------------------------- |
| Embedded Any   | 490/7/493/10 · 98.59/98.00/98.29       | 487/8/493/10 · 98.38/97.99/98.19                     |
| Embedded Token | 395/0/500/105 · 100/79.00/88.27        | 393/0/501/104 · 100/79.07/88.31                      |
| Embedded Smart | 475/0/500/25 · 100/95.00/97.44         | 473/0/501/24 · 100/95.17/97.53                       |
| Full POS Any   | 500/7/493/0 · 98.62/100/99.30          | 497/8/493/0 · 98.42/100/99.20                        |
| Full POS Token | 405/0/500/95 · 100/81.00/89.50         | 403/0/501/94 · 100/81.09/89.56                       |
| Full POS Smart | 496/0/500/4 · 100/99.20/99.60          | 494/0/501/3 · 100/99.40/99.70                        |

형태 비교 스냅숏 `site-morphology.json`의 원본 보고서 revision은
`8421e161f961cfb32b3076ac1d466bdcb9352f73`이다. 이번에 다시 실행한 네 Any·Smart
설정의 품질 수치는 그 스냅숏과 같았다. 공개 벤치마크 개요의 Native 후보 정책 비교는
`55be7ba4`에서 측정한 별도 결과다.

Full POS Smart의 계약상 미적중 3건을 다시 읽었다. `둥그스름하게`의 `둥그스름`은
원자료의 명사 표기와 배포 어근 분류가 다르다. `진정한 의미`는 `진정하다`의
관형형으로 검색된다. 두 위치에서 형용사 질의는 완전한 활용형을 반환한다.
`쫓아가다보니`에는 띄어쓰기 오류가 있으며, 교정문에서 `쫓아가다`를 반환했다.
정답이나 계약 등록부에 변경을 가하지 않았다.
[파생 어근 분류](2026-12-01-derived-nominal-root-pos.md) ·
[국립국어원 보조 용언 띄어쓰기](https://www.korean.go.kr/front/mcfaq/mcfaqView.do?mcfaq_seq=6469&mn_id=62&pageIndex=1)

## 재현

Apple M1 Max와 macOS 26.6.2 (25G83), Rust 1.97.0 release, Python 3.14.8을
사용했다. 동일한 resource를 적용한 Native 채점이며 변경은 문서에 한정되어 실행
성능 비교는 생략했다. 원본 fixture는
`f5635cc0693db8fc017b6da71417e318fef1a7a743dd8d6934da447300937fd0`, 계약 적용 후
fixture는 `ad9efd9a90b317556f63aff7f8207f2ee8117bf650dda4702ec120cd97d7dd70`이다.
리소스는 [현행 기준선의 고정 파일](2026-12-03-enumerative-quotative.md#실행-성능)을 사용했다.

```sh
python3 tools/morph-compare/python/dataset.py --manifest tools/morph-compare/sources.json \
  --sources "$kaist" --output "$fixture" --metadata "$metadata"
python3 tools/morph-compare/python/apply_fixture_contract.py --cases "$fixture" \
  --metadata "$metadata" --reviews tools/morph-compare/quality-contract-reviews.tsv
export KFIND_FULL_POS_LEXICON="$full_pos" KFIND_COMPONENT_RESOURCE="$component"
export KFIND_ENRICHED_PREDICATES="$predicates"
"$runner" boundary "$profile" "$mode" "$fixture" "$result"
```
