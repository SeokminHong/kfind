# 독립 형태 품질·성능 벤치마크

동일한 held-out 사례에서 kfind의 embedded/full-POS profile과 Kiwi, Lindera,
MeCab-ko, KOMORAN의 고정 adapter 결과를 비교합니다. 외부 분석기와 corpus는 제품
binary와 기본 검색 경로에 포함되지 않습니다.

## 평가 fixture

fixture는 Universal Dependencies 2.18의 Korean-Kaist와 Korean-KSL test/dev
split에서 생성합니다. URL, SHA-256과 CC BY-SA 4.0 라이선스는 `sources.json`에
고정합니다.

- Canonical은 검토한 표준문에서 뽑은 양성 500개와 짝지은 음성 500개입니다. 각 음성은 해당 표제어·품사가 주석에 없는 다른 문장입니다. 무품사 실행은 표제어 부재를 확인합니다.
- Human untagged는 같은 규모에서 품사를 생략한 사람용 검색 질의를 평가합니다.
- Query matrix는 canonical positive 문장마다 정렬된 존재 질의와 같은 품사의 부재 질의를 함께 적용합니다.
- Robust는 검토한 Korean-KSL 실제 오류 문장의 positive 250개와 negative 250개입니다.
- Real corpus는 고정 revision의 한국어 README, source comment와 기술 문서 excerpt를 사용합니다.

Canonical, Query matrix, Robust와 Human untagged는 기대값과 입력 계약이 다르므로
점수를 합치지 않습니다.

규칙은 dev에서 선택하고 고정 test와 hard-negative에서 회귀를 확인합니다.
교정 GSD처럼 개발 중 예문을 반복 검토한 양성 집합의 정확 범위 일치율은 회귀 지표입니다.
음성이 있거나 문장 중복을 별도로 확인한 평가 결과와 구분해서 보고합니다.
품질 변경의 판정 기준은 [독립 형태소 벤치마크 사양](../../specs/verification.md#197-독립-형태소-벤치마크)을 따릅니다.

### 실제 검색 작업의 의도

`real_corpus/intent-tasks.tsv`는 작업마다 의도한 표제어·품사와 원문 안의
범위를 지정합니다. `‹ ›`는 의도한 범위, `⟦ ⟧`는 문법적으로 유효한
비관련 범위, `⟪ ⟫`는 의도한 형태로 열 수 없는 경계 대조입니다.
원문의 줄바꿈은 `\n`으로 표시합니다. 복합 질의는 품사 뒤에 `|`와
항목별 품사 태그를 쓴 질의를 붙일 수 있습니다.

```sh
node tools/morph-compare/real_corpus/intent.mjs \
  "$wasm_dir" "$full_pos" "$component" data/enriched/predicates.tsv \
  tools/morph-compare/real_corpus/intent-tasks.tsv deployed
```

프로필은 `embedded`, `embedded-component`, `full-pos`, `full-enriched`,
`full-component`, `deployed`입니다. JSON은 작업별 정확 범위, 분석 출처,
문서 적중, 범위 TP/FP/TN/FN과 실행이 불가능한 작업 수를 제공합니다.
`--sizes`를 붙이면 밀도와 크기를 바꾼 비용을 측정합니다.
`KFIND_INTENT_DIAGNOSTICS_FIRST=1`은 두 탐색 호출의 측정 순서를 바꿉니다.

### 표준 문장의 인접 통사 관계

`standard-syntax-cases.tsv`와 `standard-syntax-holdout.tsv`는 두 어절의
범위와 관계를 지정합니다. 각 어절을 `‹ ›`로 표시하고 `\n`은 원문의
줄바꿈으로 풉니다. `present`와 `absent`는 명시한 관계의 관측을 검증합니다.
`uncertain`은 관측을 기록하고 점수에서 제외합니다.

```sh
for split in cases holdout; do
  cargo run --locked --release -p kfind-testkit --bin verify-local-syntax -- \
    "$component" "tools/morph-compare/standard-syntax-$split.tsv"
done
```

같은 어절쌍을 NFC와 NFD로 평가해 관계, 후속 용언의 가능한 형태 경로,
원문의 UTF-8·UTF-16 범위, 관계 관측 시간을 TSV에 출력합니다. 판정 가능한
행에서 기대값과 관측이 다르면 명령이 실패합니다.

### 국소 구조와 경쟁 분석

`local-structure-dev.tsv`, `local-structure-holdout.tsv`,
`local-structure-role-holdout.tsv`는 원문과 관계의 양쪽 대상을 주석합니다.
검증기는 한쪽 범위만 분석에 전달하고 상대 범위는 채점에 사용합니다.
같은 문장을 상대 범위에서도 분석해 관계를 확인합니다.
표면형 선택자는 원문에 한 번만 나오는 온전한 어절을 가리킵니다. 반복
어절을 지정할 때는 원문의 첫 어절을 `#1`로 세는 위치를 사용합니다.

```sh
for split in dev holdout role-holdout; do
  cargo run --locked --release -p kfind-testkit --bin verify-local-structure -- \
    "$component" "tools/morph-compare/local-structure-$split.tsv"
done
```

TSV에는 NFC·NFD별 원문 범위, 형태 경로와 관계 후보의 개수,
확인되지 않은 어절 수, 상대 범위 및 보조 용언 역할의 문맥적 우선
관측을 담습니다. `real_corpus/local-structure-search.tsv`는 기존
의도 평가 실행기로 같은 원문에서 인용 분석의 전체 검색 범위를 대조합니다.

`local-structure-inventory.tsv`는 문장 전체에서 현재 관계 종류에 해당하는
필수 연결과 허용되는 대안 연결, 각 어절의 문맥상 형태 역할을 주석합니다.
위 검증기에 이 파일을 전달하면 반환한 모든 어절쌍을 비교합니다. 동일
어절쌍에 연결된 여러 형태 레코드는 관계 집계에서 한 건으로 셉니다.
역할 지표는 어절별 문맥 역할과의 일치 여부이며, 표제어 정확도와 개별
형태 경로의 문법적 적법성은 이 지표에 포함되지 않습니다.
경로 레코드, 미확정 관계와 미확정 형태 역할은 별도 열에 출력합니다.

`local-structure-kaist-dev.tsv`와 `local-structure-kaist-holdout.tsv`는
[UD Korean-Kaist 2.18](https://github.com/UniversalDependencies/UD_Korean-Kaist/tree/r2.18)의
dev·test에서 각각 선택한 원문과 국소 관계 주석입니다. UD의 품사나
의존 관계를 변환하지 않고 원문에서 문맥 역할과 관계를 주석했습니다.
`id`는 원천 문장 ID입니다. 두 파일의 원문 및 주석은
[CC BY-SA 4.0](https://github.com/UniversalDependencies/UD_Korean-Kaist/blob/r2.18/LICENSE.txt)을
따릅니다. 원천 파일의 체크섬은 [sources.json](sources.json)에 있습니다.
`local-structure-kaist-modifiers.tsv`는 같은 출처의 지정 관계 대조이며
보조 용언의 결합 관계와 조사가 붙은 체언에 대한 수식 관계를 함께
검증합니다. 원문의 출처 및 라이선스는 위 두 파일과 같습니다.
`local-structure-mock-repair.tsv`는 모의 교정을 하기 전과 한 뒤의
문자열을 각각 지정 관계의 입력으로 사용합니다. 교정과 형태·통사
검증을 분리하며 각 입력의 원문 좌표를 출력합니다.

역할 주석은 각 어절에서 문맥에 맞는 역할을 기록합니다. 보조 용언
관계의 뒤 어절이 관형형이면 역할에는 관형형을 기록하고, 보조 여부는
별도의 관계로 기록합니다. 조사는 표면에 나타난 격에 따라 주석하며,
보어 및 주제나 보조사로 표시된 명사구는 주격 관계의 정답에 넣지
않습니다. 조사가 생략된 대상의 문장 성분은 별도 주석이 필요합니다.
부정·금지 보조 용언은 전용 대조에서 채점합니다. 지정한 대안은
허용되는 직접 연결입니다.

### UD 관계와 역할 투영

고정 CoNLL-U의 형태 태그와 기본 의존 관계에서 일부 역할과 관계를
투영합니다. kfind의 어절 범위와 정확히 맞는 행을 사용합니다.
원천의 주격·목적격·관형격과 의존 방향이 함께 맞아야 해당 관계를
기록합니다. 보조 용언의 구체적 결합, 수량 단위, 생략·공유 논항의
관계는 투영 범위 밖입니다. 검토 전 진단에서 출력한 차이는 독립
gold의 오탐·누락 집계에 사용하지 않습니다.

```sh
python3 tools/morph-compare/python/project_ud_local_structure.py \
  tools/morph-compare/sources.json "$source_dir" ud-korean-kaist dev \
  > "$projection" 2> "$conversion_log"
cargo run --locked --release -p kfind-testkit --bin verify-local-structure -- \
  "$component" "$projection" --projected-inventory \
  > "$observations" 2> "$unavailable"
```

변환 로그는 정렬 및 투영 건수를 기록합니다. 검증기는 문장 전체가
NFC·NFD 중 한쪽에서라도 기존 창 크기나 노드 한도를 넘으면
그 문장 ID, 정규화와 사유를 `unavailable`에 기록합니다.
정렬 불일치와 두 형태의 분석 차이는 검증 실패입니다.

#### 수작업 주석 실행

```sh
for split in dev holdout; do
  cargo run --locked --release -p kfind-testkit --bin verify-local-structure -- \
    "$component" "tools/morph-compare/local-structure-kaist-$split.tsv"
done
```

#### 절 범위와 경쟁 분석 비교

`verify-local-structure --projected-inventory`로 주석 TSV의 동일
어절에 대한 형태·관계 후보를 출력합니다. `role_selection.py`는
개발 주석·개발 후보·보존 주석·보존 후보를 차례로 받습니다.
개발 자료는 Kaist의 `dev`, `holdout`, `source-reserve`,
`source-reserve-2`를 머리글 하나로 결합합니다. 평가에는
`kaist-source-reserve-3`과 `gsd-source-reserve`를 각각 사용합니다.
`relative_clause_spans.py`는 절 범위 주석, GSD 주석, GSD 후보의
순서로 받습니다.

```sh
suite=tools/morph-compare/competition
python3 "$suite/role_selection.py" "$training" "$training_observed" \
  "$heldout" "$heldout_observed"
python3 "$suite/relative_clause_spans.py" "$suite/relative-clause-spans.tsv" \
  tools/morph-compare/local-structure-gsd-source-reserve.tsv "$gsd_observed"
```

새 표제어의 실제 검색 비교에는 대상 어절 번호와 구조 관측을
사용합니다. `frames` 변수에는 생성한 뜻풀이별 KRDict 문형 TSV를,
`krdict_archive`에는 한국어기초사전 XML 묶음을 지정합니다.

```sh
suite=tools/morph-compare/competition
fixture="$suite/scope-lexical-reserve.tsv"
awk -F '\t' 'BEGIN {OFS="\t"; print "id","edges","alternative_edges","roles","text"}
  NR>1 {print $1,"","","",$7}' "$fixture" > "$inventory"
awk -F '\t' 'NR>1 {print $1 "\t" $3}' "$fixture" > "$targets"
cargo run --locked --release -p kfind-testkit --bin verify-local-structure -- \
  "$component" "$inventory" --projected-inventory > "$observed"
export PYTHONPATH=tools/nikl-lexicon:tools/nikl-lexicon/python
python3 "$suite/automatic.py" "$frames" "$fixture" "$targets" "$observed" > "$frame_predictions"
python3 "$suite/scoped_competition.py" "$krdict_archive" "$fixture" "$targets" \
  "$observed" "$frame_predictions" > "$evidence"
node "$suite/search.cjs" "$wasm_dir" "$full_pos" "$component" "$predicates" \
  "$evidence" "$targets" > "$returned"
```

### GSD·PUD 고정 감사 입력

UD 2.18의 [Korean-GSD test](https://github.com/UniversalDependencies/UD_Korean-GSD/blob/r2.18/ko_gsd-ud-test.conllu)와
[Korean-PUD test](https://github.com/UniversalDependencies/UD_Korean-PUD/blob/r2.18/ko_pud-ud-test.conllu)를
받아 아래 명령으로 원본 양성 9,335행과 고정 음성 53,308행을 만듭니다.
생성기는 두 원문의 SHA-256을 검사합니다. 양성은 GSD 토큰의 원문 UTF-8
범위를 쓰고, 음성은 어두가 비슷한 질의로 경쟁 분석을 찾는 감사 입력입니다.

```sh
node tools/morph-compare/generate-ud-audit-fixtures.mjs "$gsd" "$pud" target/ud-audit
node tools/morph-compare/replay-gsd-audit-positives.mjs target/ud-audit/positives.jsonl \
  > target/ud-audit/corrected-positives.jsonl
```

교정 양성은 원본 양성에 검토된 문장, 형태, 표적 범위와 제외를 적용한 9,298행입니다.
교정 도구는 원본과 최종 입력의 체크섬을 검사합니다.

| 파일 | SHA-256 |
| --- | --- |
| `positives.jsonl` | `eaafbae7757dbb62c9a0ca6b370dadf0f41b53c3e3d044f21b191c2aab8e3682` |
| `negatives.jsonl` | `482e55d417516e8db503dbd421725fcc7affc6c6afcf5b5d42cec3bbd4d35d54` |
| `corrected-positives.jsonl` | `bf8219e98a1774575952028702ba033b739579af8feedf4e745d5d5fe6371f56` |

고정 음성은 비슷한 어두와 활용이 충돌하는 경우를 찾는 표본이다.
동사 28,425행과 형용사 9,498행이 전체 53,308행의 71.1%를 차지한다.
합계는 이 입력의 질의 분포에서 관측한 결과다. 제품 변경의 효과는
같은 입력과 같은 계약 검토를 적용한 기준선과 후보의 차이로 기록한다.

PUD의 [교정 자료](pud-negative-input-corrections.tsv)에 등록된 교정문은
같은 문장 ID의 모든 고정 질의에 적용합니다. 아래 명령은 세 경계 정책과
NFC·NFD에서 원문과 교정문의 전체 UTF-8 반환 범위를 출력합니다.
`wasm_dir`에는 Node용 WASM 패키지 디렉터리를 지정합니다.
교정문의 정답과 계약 판정은 문법 근거를 확인한 뒤 별도로 기록합니다.

```sh
node tools/morph-compare/replay-pud-negative-corrections.mjs target/ud-audit/negatives.jsonl \
  "$wasm_dir" "$full_pos" "$component" "$predicates" > target/ud-audit/pud-corrected-ranges.json
```

같은 파일을 `morph-benchmark-runner boundary full-pos smart`의 입력으로 실행한 뒤
원본·계약 행렬을 집계합니다. `--residual`은 계약 오탐·누락의 질의 ID와 반환 범위를
출력에 추가합니다.
채점기는 실행기가 실제 읽은 입력의 `fixture_sha256`과 명시 품사 검색 모드를
검사합니다. 해시가 기록되지 않은 실행 결과는 해당 입력으로 다시 실행해야 합니다.

`trace-reviewed-differences.mjs`는 잔여 사례표의 원문을 Node WASM으로 재실행하고
각 형태 분석 출처, 원문 UTF-8 범위와 구조 검증 완료 여부를 한 행씩 출력합니다.
기록의 경계 정책을 NFC·NFD에 적용하며 제품 오류 행에서는 Smart·Token·Any를
모두 출력합니다. `reproduced`는 기록의 NFC 전체 반환 배열 일치 여부입니다.
이 출력은 사례 검토 근거입니다. 배포 CI는 `verify-gold --reviewed-differences`에
아래 사례표를 전달해 등록된 차이의 원문과 전체 반환 범위를 확인합니다.

```sh
node tools/morph-compare/trace-reviewed-differences.mjs "$audit" "$wasm_dir" \
  "$lexicon" "$component" "$predicates" > "$trace"
```

```sh
python3 tools/morph-compare/score-ud-audit.py "$fixture" "$runner_output" --residual
```

원본 양성은 표적 시작·끝의 정확 일치를 검사합니다. 해당 입력에 등록된 검토의
`source_spans`가 있으면 전체 정답 범위를 비교합니다.
원본과 교정본에서 행 ID가 같아도 각 입력의 검토를 적용합니다. 대표 표면의
`source_surface`에 포함되지 않는 정답 표면은 해당 범위의 `surface`에 기록합니다.
`reviewed_ranges`는
검사한 행 수, 누락·추가 범위와 아직 정답 범위 검토가 필요한 계약 양성 행 수를
기록합니다. `contract_errors`의 FPᶜ와 FNᶜ는 각각 추가 반환과 누락이 있는 행을
셉니다. 한 행에서 두 가지 오류가 동시에 발생하면 둘 다 집계합니다. `--residual`
출력은 오류 유형과 독립적으로 확인한 정답 범위의 차이를 보여 줍니다.
`contract`는 기존 적중 여부 행렬입니다.
`zero_target_verified`는 관측된 오류가 없고 검토 대기 범위가 없을 때 참입니다.
정답 하나만 주석된 원래 양성의 다른 반환은 `unverified`로 잔여 목록에 기록합니다.
원문·질의·지정 품사가 동일한 다른 계약 양성 행의 주석 범위는 재사용합니다.
원문 GSD와 등록 교정 GSD 사이에서도 문장 바이트가 같은 검토 양성 범위를
추가 반환에 재사용합니다. 현재 행의 정답과 적중은 해당 입력의 주석과 검토를 따릅니다.
전체 정답 범위가 확인될 때까지 해당 반환을 오류로 확정하지 않습니다.
비표준 입력으로 제외된 행은 `source_excluded_spans`와 그 밖의 정답 범위를
검토합니다. 제외 범위에 완전히 들어가는 반환을 제외하고 누락과 추가 범위를
계약 오류에 포함합니다. 범위 검토 대기 행은 `unverified_excluded_rows`로 표시합니다.

## Raw와 contract-adjusted

모든 품질 backend에는 raw와 contract-adjusted confusion matrix, precision,
recall과 F1을 함께 기록합니다. 이 계약은 kfind뿐 아니라 Kiwi, Lindera, MeCab-ko와
KOMORAN에도 동일하게 적용합니다.

Raw의 TP, TN, FP, FN은 원본 corpus gold를 그대로 사용합니다. Contract-adjusted의
TPᶜ, TNᶜ, FPᶜ, FNᶜ는 실행 전에 고정한 계약 기대값을 같은 예측에 적용합니다.
러너는 구 검색에서 제품이 반환한 각 구의 전체 바이트 범위를 기록합니다.

Registry는 형태·통사 구조로 구분할 수 없는 동형이의, source에 정렬된 내부 성분과 gold span
오류를 재분류하며 제품 입력 계약 밖의 비표준 사례를 제외할 수 있습니다. 구현이
어렵거나 지원하지 않는 표준 문법은 제외하지 않습니다.

같은 표면에 유효한 형태 분석이 둘 이상 있고 어느 뜻인지 문장 의미로만 가릴 수 있으면,
문맥 gold와 형태 검색 계약을 모두 기록합니다. 유효한 질의 분석을 contract-positive로
기록한 사례는 일치하면 TPᶜ, 빠지면 FNᶜ입니다.
조사 결합, 관형절의 수식 대상, 필수 문장 성분으로 질의의 분석을 배제할 수 있으면
원래 기대값을 유지합니다. 이 경우 오탐은 raw FP와 FPᶜ, 누락은 raw FN과 FNᶜ에
각각 집계합니다.

계약 검토의 확인·재분류·제외에는 대조 예문이 필요합니다. 동형이의는 같은 표면형의
raw 양성·음성 쌍을 `*-context-cases.jsonl`에 연결할 수 있습니다. 그 밖의 검토는
[대조 예문](contract-contrast-evidence.jsonl)에 원본 파일과 ID, 원문과 대조문,
두 문장의 표면형과 판정 근거를 기록합니다. 이 파일의 예문은 품질 채점 모수에 넣지
않습니다. 수록한 UD 2.18 원문에는 [출처별 라이선스](../../data/fixtures/README.md#출처)를
적용합니다.

저장소의 두 fixture 경로를 함께 검사하려면 `tools/morph-compare`에서
`python3 -m unittest test_contract_contrast`를 실행합니다.

Review registry가 없는 fixture도 두 지표를 모두 기록합니다. 이 경우 raw confusion
matrix를 contract-adjusted 값으로 사용하고 `reviewed_cases=0`을 명시합니다.
Contract-adjusted 값만 표시하거나 raw 오류를 숨기지 않습니다.

예를 들어 raw FN이 4이고 FNᶜ가 0이면 원본 gold 기준 누락이 네 건입니다. 계약 평가에서는
네 건 모두 음성으로 교정되었거나 제외되었습니다.

## 공식 실행

저장소 root에서 wrapper를 실행합니다.

```sh
scripts/benchmark-morphology.sh
```

기본 실행은 각 kfind profile을 fresh process에서 warm-up 1회 뒤 5회 측정합니다.
외부 분석기는 실행하지 않고 test fixture SHA-256에 묶인 version-controlled
snapshot을 읽습니다. 결과는 `target/morph-benchmark/report.json`과 `report.md`에
생성됩니다. stdout은 phase와 결과 경로만 사용하고 실패·진단은 stderr에
출력합니다. 상세 로그에는 `KFIND_MORPH_VERBOSE=1`을 사용합니다.

```sh
KFIND_MORPH_SMOKE=1 KFIND_MORPH_RUNS=1 scripts/benchmark-morphology.sh
```

Smoke set은 dev fixture의 source/POS/expected 조합마다 첫 사례를 선택합니다.
Docker image를 만든 뒤 benchmark container는 `--network none`으로 실행합니다.
full-POS artifact의 checksum이 맞지 않으면 embedded profile로 대체하지 않고
실패합니다.

### Smart 기준선과 후보 성능 비교

macOS 또는 Linux에서 같은 release 설정으로 빌드한 두 runner와 각 버전의 실제
리소스를 준비합니다. 저장소 root에서 [고정 감사 입력](#gsdpud-고정-감사-입력)을
한 개씩 실행합니다. 같은 runner와 리소스를 양쪽에 주면 실행 환경의 반복 변동을
측정할 수 있습니다.

```sh
python3 tools/morph-compare/measure-smart.py "$fixture" "$new_output_dir" \
  --baseline "$baseline_runner" "$baseline_revision" "$baseline_full_pos" "$baseline_component" "$baseline_enriched" \
  --candidate "$candidate_runner" "$candidate_revision" "$candidate_full_pos" "$candidate_component" "$candidate_enriched"
```

측정군별 새 프로세스로 워밍업 1회 뒤 실행 순서를 번갈아 바꾸며 5회 측정합니다.
각 실행 출력의 `fixture_sha256`이 측정 입력과 일치해야 합니다.
`summary.json`에 초기화, 처리량, p50·p95 지연 시간과 최대 RSS의 중앙값·최솟값·최댓값,
그리고 fixture·실행 파일·리소스와 전체 반환 범위의 체크섬을 남깁니다. 실행별
runner 출력과 로그는 같은 디렉터리에 있습니다. 최대 RSS는 macOS의
`/usr/bin/time -l` 또는 Linux runner의 `VmHWM`에서 수집합니다.

붙여 쓴 보조 용언 등 canonical 정규화 변경은 Node에서 bundler
WASM 패키지의 Smart 호출을 별도로 측정할 수 있습니다.

```sh
node tools/morph-compare/measure-smart-nfd-wasm.mjs \
  "$fixture" "$wasm_package_dir" "$full_pos" "$component" "$enriched"
```

입력에서 동사·형용사 질의를 유지하고 문장을 NFD로 정규화합니다.
새 프로세스의 한 실행에서 초기화, 처리량, p95, 최대 RSS와 실제
입력·리소스·WASM·반환 범위 체크섬을 JSON으로 출력합니다. 비교할 때는
두 패키지에 같은 방법으로 워밍업 1회와 교대 측정 5회를 적용합니다.

로컬 Python test는 이 디렉터리에서 실행합니다.

```sh
cd tools/morph-compare
python3 -m unittest discover --start-directory python --pattern 'test_*.py'
```

## 외부 snapshot

fixture, 평가 schema 또는 고정 외부 도구·adapter 설정이 바뀐 경우에만 외부
snapshot을 갱신합니다.

```sh
scripts/refresh-morph-baselines.sh
```

일반 benchmark는 외부 analyzer를 빌드하지 않습니다. fixture 또는 schema가
snapshot과 맞지 않으면 갱신 명령을 안내하고 실패합니다.

## 보고서 계약

품질 보고서는 backend와 평가군마다 다음 항목을 기록합니다.

- raw TP, TN, FP, FN, precision, recall, F1
- contract-adjusted TPᶜ, TNᶜ, FPᶜ, FNᶜ, precision, recall, F1
- reviewed, reclassified, excluded case 수와 registry SHA-256
- source/POS/noise scope별 결과와 case-level failure cause
- kfind resource version과 artifact SHA-256

성능 보고서는 fresh process의 initialization, cases/s, p95 latency와 peak RSS를
기록합니다. warm-up 수, 측정 수, median/min/max를 함께 남깁니다. 품질과 성능을
하나의 점수로 합치지 않습니다. Agent, User와 외부 adapter의 입력 조건도 각 행에
명시합니다.

Query matrix raw FN disposition은 report의 fixture hash, backend, case ID, 질의,
품사, gold byte span과 failure cause가 모두 맞아야 합니다.

```sh
python3 tools/morph-compare/validate_fnc_dispositions.py \
  target/morph-benchmark/report.json \
  docs/benchmarks/query-matrix-fnc-dispositions.tsv
```

사이트 snapshot은 승인한 JSON report에서 생성합니다.

```sh
python3 tools/morph-compare/export_site_snapshot.py \
  target/morph-benchmark/report.json \
  docs/benchmarks/site-morphology.json \
  --revision "$(git rev-parse HEAD)"
```

사이트는 snapshot의 raw와 contract-adjusted 값을 D3로 렌더링합니다. 정적 SVG를
별도 생성하지 않습니다.

## 실제 기술 corpus

원본 파일과 excerpt를 검증합니다.

```sh
python3 tools/morph-compare/real_corpus/verify_sources.py

KFIND_BENCH_REVISION=$(git rev-parse HEAD) \
  tools/morph-compare/real_corpus/run.sh
```

결과는 기본적으로 `target/real-corpus-blind`에 생성합니다. 이 fixture는 Canonical
회귀 fixture를 대체하거나 제품 규칙 선택에 사용하지 않습니다.

세부 측정·보고 규칙은 [`docs/benchmarks/README.md`](../../docs/benchmarks/README.md)를
따릅니다.
