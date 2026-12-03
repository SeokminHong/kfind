# 형용사 관형형 내부의 동사 경쟁 분석

기준선 `52942bdb08a25ae2e502e6cbb6740c4b35bb55e6`, 후보 `f248901cac0f83117bed10b8a018db0f4a7f733b`.
예를 들어 성분 사전은 `어려운` 전체에 `VA+ETM`을 제공한다. 기준선은 `어려`의
연결형과 별도 사전에 등재된 `운/VV+ETM`을 조합한 경로도 원문에 직접 정렬된
분석처럼 사용했다. 후보는 전체 어절에서 직접 확인된 형용사 관형형과, 격자에서
조합한 동사 관형형을 구분한다. 어절 전체의 동사 활용과 사전에 명시된 성분
정렬은 각자의 증거로 유지한다.

## 원문 검증

[Kaist 4797c05](https://github.com/UniversalDependencies/UD_Korean-Kaist/tree/4797c05ab58a49dc1e413ce2d0b46f9e4aa00a54)와
[KSL 56a4ab1](https://github.com/UniversalDependencies/UD_Korean-KSL/tree/56a4ab142c3694d940a636b059fa4bb5529784fb)의
공식 split에서 `[가-힣]+[러려마]운` 또는 독립된 `운`이 있는 249문장을
[재현 질의](../../tools/morph-compare/real_corpus/adnominal-collision-probe.mjs)로 확인했다.
두 자료는 기존 평가에도 쓰인 자원이며 이번 탐색 집합은 수정의 영향을 확인하는 회귀군이다.
질의는 `v:울다`이며, 같은 표제어를 무품사 Smart로 실행해 같은 차이를 확인했다.

168문장에서 삭제된 내부 반환 171건이 모두 실제 형용사 관형형에 속했다.
`어려운` 127건, `부드러운` 16건, `더러운` 7건, `고마운` 6건, `부끄러운` 4건,
`두려운`과 `미끄러운` 각 3건, `가려운` 2건, `어지러운`·`부러운`·`시끄러운` 각
1건이다. 전체 반환 차이와 후보에서 여전히 반환한 문장 10건을 읽었다.
실제 동사인 `운 지경`과 `운 경우`는 유지했다. 형태가 다른 `고마울`, `어려울`,
`어려운가`, 원문 표기에 오류가 있는 `세러운`, `시끄려운다고`, `새러운` 및
명사 `운` 두 건은 이 변경 뒤에도 반환한다. 이 탐색은 변경 범위와 남은 오탐을
찾기 위한 작업이므로 249문장의 가능한 모든 일치를 주석한 평가로 사용하지 않는다.

## 전체 문서 회귀

[원문 네 편의 기존 전체 문서 평가](2026-12-03-report-concessive-document-audit.md#전체-반환-범위)에서
`더러운` 내부의 오탐 한 건(17,495–17,498)을 제거했다. 새로 생긴 반환은 0건이다.
명시 품사와 무품사 Smart의 결과가 같다. Reviewed와 User Intent에서 기존 홀드아웃의
범위를 유지했으며, Contract-adjusted는 이전과 동일하게 `울렸다` 1건을 사전 파생의
동형 분석 계약으로 재분류한다.

| 방식 | 기준 Raw TP/FP/FN · P/R/F1 (%) | 후보 Raw TP/FP/FN · P/R/F1 (%) | 기준 계약 TP/FP/FN · P/R/F1 (%) | 후보 계약 TP/FP/FN · P/R/F1 (%) |
| --- | --- | --- | --- | --- |
| 명시·무품사 Smart | 67/2/0 · 97.10/100/98.53 | 67/1/0 · 98.53/100/99.26 | 68/1/0 · 98.55/100/99.27 | 68/0/0 · 100/100/100 |
| 명시 품사 Exploratory | 67/23/0 · 74.44/100/85.35 | 67/22/0 · 75.28/100/85.90 | 68/22/0 · 75.56/100/86.08 | 68/21/0 · 76.40/100/86.62 |

문서 전체의 범위에는 음성 범위의 분모가 없다. 같은 평가의 음성 문서·질의 3건은
Smart에서 양쪽 TN 3이고 Exploratory에서 양쪽 TN 1, FP 2다.
고정 UD 5,035행의 반환 배열은 두 검색 방식에서 동일했다.

## 실행 비용

Apple M1 Max, macOS 26.6.2 (25G83), Rust 1.97.0 release, Node 26.11.1,
Python 3.14.8. [동일한 Full POS·성분·확장 사전](2026-12-03-report-concessive-document-audit.md#성능과-재현)을
사용했다. UD 입력 SHA-256은 `cc93f8adb2f9b640927bcb4d0fe01b9a23d76c5f720f6229c23064dbfd05008f`,
249행 입력은 `96fe11846ee4db21c89ff9871d31ec0eab3ad7754802e0fe5c1091975fc018cd`다.
Kaist의 split을 먼저, KSL의 split을 이어서 파일 이름 순으로 전달했다.

```sh
node tools/morph-compare/real_corpus/adnominal-collision-probe.mjs \
  "$kaist"/ko_kaist-ud-*.conllu "$ksl"/ko_ksl-ud-*.conllu > "$collision_fixture"
cargo build --locked --release --manifest-path tools/morph-compare/runner/Cargo.toml
scripts/benchmark-run.sh run --name compound-adnominal -- \
  python3 tools/morph-compare/measure-smart.py "$input" "$output" \
  --baseline "$baseline_runner" 52942bdb "$full_pos" "$component" "$predicates" \
  --candidate "$candidate_runner" f248901c "$full_pos" "$component" "$predicates"
```

각 revision의 러너를 같은 환경에서 빌드했다. fresh process 예열 1회 후 교대로
5회 측정한 중앙값 [최소, 최대]다.

| 입력·실행 | 초기화 ms | 건/s | p95 ms | 최고 RSS KiB |
| --- | --- | --- | --- | --- |
| UD 기준 | 63.092 [62.232, 64.061] | 19,923.2 [19,358.4, 20,416.0] | 0.1304 [0.1288, 0.1341] | 74,352 [74,048, 74,480] |
| UD 후보 | 63.142 [61.648, 63.489] | 19,831.4 [19,622.2, 20,563.8] | 0.1315 [0.1278, 0.1326] | 74,160 [74,128, 74,384] |
| 경쟁 표기 기준 | 63.085 [62.863, 63.368] | 7,362.2 [7,141.4, 7,421.6] | 0.1387 [0.1345, 0.1457] | 63,696 [63,648, 63,776] |
| 경쟁 표기 후보 | 63.332 [63.143, 63.718] | 7,773.8 [7,727.6, 7,835.0] | 0.1325 [0.1311, 0.1342] | 63,584 [63,568, 63,600] |

UD 처리량 −0.46%, p95 +0.84%의 반복 측정 범위가 겹친다. 경쟁 표기 입력의
처리량은 +5.59%, p95는 −4.47%다. 이 수치에는 제거된 오탐의 후속 처리 비용 변화가 포함된다.
