# 지정사 앞 체언의 자모 오타 복구

기준선은 `d22c9746bbe05b21e118c722ece75d4905900b48`, 후보는
`c4601790183330450a3f0c107e262d372b5badb0`다. `떼문이다`에서 `때문`을 질의하면
정확한 앵커를 찾고 `때문이다`로 편집하지만, 기준선은 교정문이 돌려준 체언 범위가
어절보다 짧아 `EditSupport`에서 버렸다. 후보는 같은 자모 편집 검증과 원문 투영을
사용한다. 편집이 첫 체언 안에 있고 그대로 남은 지정사가 끝까지 성립하면 체언
범위를 반환한다. 같은 위치에서 원래 체언과 지정사도 성립하면 복구를 유보한다.

## 원천과 독립성

[KoLLA v2.0](https://zenodo.org/records/16908784)의 두 교정자가 범위와 교정형에
동의한 `R:SPELL`은 448건이다. 한 어절 371건, 한글만 있는 양쪽 표면 363건,
NFD 자모 한 번의 치환·삽입·제거로 설명되는 편집 222건으로 좁혔다. 원천 M2
1,418문장 중 NFC 변환과 공백 제거 후 고유 문장은 1,398개다. 같은 정규화로
[KSL r2.18](https://github.com/UniversalDependencies/UD_Korean-KSL/tree/r2.18)과
대조했을 때 KoLLA의 679행이 겹쳤다. train 498행, dev 88행, test 103행이며
분할 간 중복 때문에 단순 합계와 다르다. KoLLA M2에서 작성자 연결을 확인할 수
없어 텍스트가 다른 행도 개발 자료로만 사용했다. M2의 단어 좌표와 kfind의 UTF-8
범위는 배포된 M2 문장에 대해서 비교했다.

먼저 읽은 자모 편집에서 선정한 [개발 질의 32건](../../tools/morph-compare/recovery/kolla-pilot.tsv)은
고유 문장 30개이며 KSL과 20건이 겹친다. 두 교정자가 가리킨 전체 관측 어절을 Raw
정답으로 사용했다. 이후 체언+지정사 표면을 다시 읽어 [체언 범위 점검 3건](../../tools/morph-compare/recovery/kolla-copula-review.tsv)을
Reviewed에 뒀다. 222건에서 `입니다|이에요|예요|이었|이기|이라|이었다|이고|이어서|이니까|이다|이지만|이었어요`로
교정형 끝을 검색한 9곳 가운데 5곳은 편집이 지정사 안에
있었고, `팔입입니다` 1곳은 숫자 표기의 추가 판정이 필요해 체언 철자 점검에서 제외했다.
`동내입니다`, `대문이에요`, `떼문이다`는 세 체언 편집을 전수 실행했다.

제품 후보를 고정한 뒤 [Pro Git의 별도 교정 기록](https://github.com/progit/progit2-ko/commit/e59cd35fd3a0e8cabe5b27e3f7895dcd823a7c69)을
확인했다. 수정된 7개 파일을 읽었으며 지정사와 결합한 한 곳이 이 검증 경로에 해당한다.
교정 전 [packfiles 문서 전체](https://github.com/progit/progit2-ko/blob/239ca6306a6633b99bc2f4b1107a46d78633a77a/book/10-git-internals/sections/packfiles.asc#L126)에서
`n:포맷`은 기존 반환 0개에서 새 반환 1개가 됐다. 문서 내 원문 UTF-8 범위는
`5629..5635`이고 편집은 `5632..5635`이며, 지정사를 포함한 분석 문자열은
`포맷이라고`다. 이 자료는 해당 복구 규칙을 구성하는 데 사용한 학습자 문장과 출처가 다르다.

## 검색 품질

TP/FP/TN/FN과 정밀도/재현율/F1(%)을 기록한다. 계약 보정은 0건이다. Reviewed의
체언 범위는 원래 고정 정답과 합산하지 않았다. User Intent에서 `대문`과 `동내`의
문맥상 목표는 각각 `때문`과 `동네`지만 원래 철자의 완전한 체언·지정사 경로가 남아
있으므로 복구는 유보됐다. 원천 경쟁만 제거한 실행에서는 두 범위가 모두 나왔다.

| 입력 · 모드                             | 기준선                            | 후보                              |
| --------------------------------------- | --------------------------------- | --------------------------------- |
| KSL 500 · Off · Raw 및 계약             | 134/0/250/116 · 100/53.60/69.79   | 134/0/250/116 · 100/53.60/69.79   |
| KSL 500 · Exploratory · Raw 및 계약     | 148/1/249/102 · 99.33/59.20/74.19 | 148/1/249/102 · 99.33/59.20/74.19 |
| KoLLA 32 · Exploratory · Raw 및 계약    | 19/0/0/13 · 100/59.38/74.51       | 19/0/0/13 · 100/59.38/74.51       |
| KoLLA 지정사 3 · Exploratory · Reviewed | 0/0/0/3 · —/0/0                   | 1/0/0/2 · 100/33.33/50            |
| Pro Git 1 · Exploratory · Raw 및 계약   | 0/0/0/1 · —/0/0                   | 1/0/0/0 · 100/100/100             |

KSL 500에서 원문 전체 반환 배열, 복구 편집과 진단이 일치했다. 신규 복구의 정확
범위 정밀도는 양쪽 14/20(70.00%, 95% Wilson 48.10–85.45%)이다. KoLLA 32에서
Off는 정확 범위 0/32, Exploratory의 새 범위는 정확 19/19(95% 하한 83.18%)였다.
새 체언 경로 적용으로 기존 두 배열은 바뀌지 않았다. 양성만 선별한 KoLLA 및
Pro Git에서 독립 음성 정밀도를 추정할 수 없다. 본 변경은 Exploratory의 체언
결과에 적용한다. NFC·NFD, 붙은 비문법적 suffix, 다른 정상 체언과의 경쟁을
Rust 회귀에서 검증했다.

## 실행 성능과 재현

Apple M1 Max, macOS 26.6.2 (25G83), Rust 1.97.0 release, Python 3.14.8에서
동일한 KSL 500을 비교했다. Full POS, compact component, 보강 용언은
[열거형 평가](2026-12-03-enumerative-quotative.md#실행-성능)의 것과 같다.
KSL 입력 SHA-256은 `6bfa1c00d1d4469742d100099eab3a4d6d0d679d2ed147cda1ca2e980a64e282`다.
KoLLA 입력 SHA-256은 `d848bac8095bf4280e9c8f6bb7ef2733434cf0eb2c2977d34fd4a0eb6c061ed4`다.

```sh
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml
python3 tools/morph-compare/python/robustness_dataset.py \
  --manifest tools/morph-compare/sources.json --sources "$ksl" \
  --output "$fixture" --metadata "$metadata" --query-mode explicit-pos
python3 tools/morph-compare/recovery/kolla_consensus.py "$kolla_m2" "$ksl" \
  --reviews tools/morph-compare/recovery/kolla-pilot.tsv
export KFIND_FULL_POS_LEXICON="$full_pos" KFIND_COMPONENT_RESOURCE="$component"
export KFIND_ENRICHED_PREDICATES="$predicates"
LC_ALL=C /usr/bin/time -l "$runner" robustness full-pos exploratory "$fixture" "$result"
```

양쪽에서 예열 1회 뒤 교대 순서로 새 프로세스를 5회씩 실행했다. 값은 중앙값
[최소, 최대]다. 실행별 p95는 최근접 순위이며 RSS는 `/usr/bin/time -l`에서 읽었다.
새 경로가 실제 반환을 만드는 비용을 별도로 보기 위해 12,447 B의 Pro Git 교정 전
문서 전체를 같은 `n:포맷` 질의로 64회 검색했다. 파일 하나에서 목표 `포멧`의 UTF-8
범위를 고정하고 `progit-packfiles-126-full:1`부터 `:64`까지의 ID를 가진 JSONL로
반복했다. 해당 입력 SHA-256은 `442ce3f6028f3d9e26d20527c7156faefffec9deaf0c41842cc5cb04290599e7`다.

| 실행           | 초기화 ms               | 건/s                          | p95 ms                  | 최고 RSS KiB            |
| -------------- | ----------------------- | ----------------------------- | ----------------------- | ----------------------- |
| KSL 기준선     | 61.980 [61.672, 62.574] | 8,141.2 [7,333.6, 8,166.2]    | 0.4035 [0.4012, 0.4655] | 67,376 [67,232, 67,824] |
| KSL 후보       | 62.254 [62.001, 64.643] | 8,096.2 [7,967.1, 8,181.4]    | 0.4011 [0.3992, 0.4226] | 67,472 [67,328, 67,824] |
| Pro Git 기준선 | 63.146 [62.217, 64.783] | 35,984.5 [35,367.3, 36,646.5] | 0.0284 [0.0263, 0.0305] | 63,952 [63,920, 63,952] |
| Pro Git 후보   | 62.824 [61.969, 64.409] | 30,815.5 [28,330.6, 31,617.9] | 0.0324 [0.0313, 0.0373] | 64,368 [64,336, 64,368] |

KSL의 처리량 중앙값은 −0.55%, p95는 −0.59%였고 양쪽의 관측 범위가 겹친다.
모든 검색에서 새 복구를 반환한 Pro Git 반복 입력의 처리량은 −14.36%, p95는
+14.08%였다. p95의 절대 증가는 4.0 µs이고 매회 결과 생성 비용을 포함한다.
