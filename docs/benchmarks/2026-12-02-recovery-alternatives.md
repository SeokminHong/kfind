# 동일 원문 범위의 대안 복구

기준 구현은 `8421e161`이다. 복구 형태 검증을 통과한 대안 중 분석 창
전체와 반환 범위가 같고, 한 위치를 서로 다른 편집 문자열이 지지하는
사례를 추출했다. 고정 KSL 500에서 5곳, 보류 KSL 33에서 1곳, GSD 대조
348에서 1곳이었다.

| 문장 ID | UTF-8 원문 | 분석 문자열 |
| --- | ---: | --- |
| KH-C200008-14-6730 | 179..191 | 부풀려는, 부풀리는 |
| KH-C200014-6-7022 | 34..43 | 죽고고, 죽이고 |
| KH-B100026-18-3114 | 96..102 | 쉬다, 쉰다 |
| KH-C200003-4-6513 | 55..61 | 놓아, 놓여 |
| KH-B200010-4-3642 | 106..115 | 되찾게, 되찾네, 되찾아 |
| KH-B200066-32-2-14 | 55..64 | 생겨다, 생겼다 |
| gsd:test-s282 | 77..95 | 불친절한다는, 불친절하자는 |

각 대안을 같은 원문의 해당 어절에 한 번씩 넣고 표준 Smart, Syntax, Frame
검색을 실행했다. 15개 대안의 전체 범위가 세 경로에서 모두 유지됐다.
이 결과는 검색기의 형태·정밀 판정 결과다. 어느 교정이 저자의 의도였는지를
채점하거나 독립 복구 품질의 정답으로 사용하지 않는다. 같은 원문 범위를
여러 분석이 지원할 때 이 사례에서 관측한 정밀 판정 결과에는
대표 교정을 선택할 근거가 없었다.

## 재현

`trace` 결과와 입력은 [기준선 감사](2026-12-02-recall-first-audit.md#재현)의
고정 KSL, 보류 KSL 및 GSD를 사용했다. 아래 생성과 조회를 세 입력에 적용한다.

```sh
node tools/morph-compare/recovery/replay-alternatives.mjs "$fixture" "$trace" > "$replayed"
"$runner" robustness full-pos off "$replayed" "$smart"
"$runner" robustness full-pos off "$replayed" "$syntax" syntax
"$runner" robustness full-pos off "$replayed" "$frame" data/frames/krdict.kfpf
```
