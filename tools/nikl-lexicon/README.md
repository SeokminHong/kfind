# 국립국어원 용언 사전 importer

고정한 국립국어원 사전 snapshot에서 검토된 `DToL`, `DropS`, `BToWa`, `BToWo`,
`DropH`, `ReuDoubleL`, `Reo`, `UToEo` 용언 계층을 생성합니다. 같은 모양의 규칙
활용과 규칙 `EU_DROP`은 control로 보존합니다. 동일 표제어·세부 품사에서 독립된
record가 불규칙 분석과 규칙 분석을 함께 지지하는 경우에만 규칙 분석을 냅니다.

Python adapter는 세 ZIP snapshot을 읽고 source record와 동형이의 identity를 보존한
정규화 용언 record를 만듭니다. 형용사에서 부사로의 후보는 `-없다`·`-같다`와 `이`,
`르`와 `ㄹ리`, ㅂ 받침이 탈락한 어간과 `이`를 대조합니다. 한국어기초사전과
표준국어대사전이 형용사와 결과 부사를 모두 독립적으로 등재한 경우에만
기록합니다.

한국어기초사전의 양방향 파생 관계 중 target 동사가 `-이/-히/-리/-기-` 형태인
피동·사동 관계도 읽습니다. Rust classifier는 kfind 용언 generator로 진단 활용을
만들고 두 사전의 합의를 확인합니다. 우리말샘은 audit evidence로 보존합니다. Core
중복과 생산적 접사 규칙으로 만들 수 있는 분석은 report에만 기록하고 배포
artifact에서는 제외합니다.
두 사전이 확인한 형용사의 현재 관형형 `-는`은 표제어와 어미 결합을
뒷받침하므로 배포 사전에 보존합니다.
표준국어대사전에서 일반 명사 표제어의 분절과 단일 어간의 어원이 함께
명사 파생을 명시하면 같은 사전의 일반어 용언 표제어와 연결합니다.
분류 보고서에 용언과 명사의 원천 ID를 함께 기록합니다.

```sh
scripts/build-enriched-predicates.sh
```

생성은 `target` 아래 reusable candidate를 먼저 만들고 배포 크기를 검증한 뒤
설치합니다. 실패한 candidate는 보존합니다. 사전 데이터를 다시 만들지 않고 검증
정책만 적용하려면 다음 명령을 사용합니다.

```sh
scripts/install-enriched-predicates.sh target/kfind-enriched-candidate.XXXXXX
```

고정 ZIP이 `~/Downloads` 밖에 있으면 `KFIND_NIKL_DOWNLOADS`를 지정합니다. Snapshot은
`${KFIND_NIKL_CACHE:-${XDG_CACHE_HOME:-~/.cache}/kfind/nikl}`에 한 번 풀고 SHA-256이
같은 동안 재사용합니다. Raw snapshot과 사전 용례는 저장소에 복사하지 않습니다.

## 어미 catalog

`scripts/audit-nikl-endings.sh`는 같은 snapshot에서
`data/rules/nikl-modern-endings.tsv`를 생성합니다. 한국어기초사전과
표준국어대사전의 어미 표제어를 runtime catalog로 사용하고, 우리말샘 ID는
provenance로 보존합니다. 생성 파일에는 정규화 표면형, 원 표제어, 문법 범주와
source record ID만 들어 있습니다.

Runtime compiler는 catalog를 어휘 목록으로 사용합니다. 모든 어미를 모든 어간에
결합하는 허가 목록으로 사용하지 않습니다. 종성 조건, 불규칙 교체, 어미 순서,
보조 용언 경로와 전체 표제어 충돌은 별도 구조 조건입니다.

### 검색 범위 검사

`audit_ending_runtime.py`는 catalog의 모든 표면형을 순회합니다. 고정 사전의
용례에서 어미 위치와 용언 표제어가 정렬되는 사례를 runner 입력으로 만듭니다.
사전이 본말을 명시한 준말은 본말 용례에서 검사 입력을 만들 수 있습니다.
`--kiwi`를 지정하면 외부 형태 분석으로 용언 후보를 보강합니다. 이 경우
`tools/morph-compare/external/Dockerfile`에 지정된 Kiwi와 모델 버전을 사용합니다.
결과는 `target` 아래에 저장하며, 자동 정렬 결과는 어미 결합 규칙을 검토할 후보로 사용합니다.
Kiwi가 지정사 `이`의 원문 위치를 식별하면 체언 뒤의 지정사부터 어절 끝까지 비교합니다.
자동 정렬이 어려운 용례는 `--reviewed`로 추가합니다. TSV 열은 `ending`, `query`,
`pos`, `surface`, `source_id`, `alignment`, `text` 순서이며 `surface`의 첫 출현을 표적으로
사용합니다.

```sh
downloads=${KFIND_NIKL_DOWNLOADS:-"$HOME/Downloads"}
cache=${KFIND_NIKL_CACHE:-"${XDG_CACHE_HOME:-"$HOME/.cache"}/kfind/nikl"}
output=target/ending-runtime
python3 tools/nikl-lexicon/audit_ending_runtime.py \
  --krdict "$downloads/전체 내려받기_한국어기초사전_xml_20260619.zip" \
  --stdict "$downloads/전체 내려받기_표준국어대사전_xml_20260705.zip" \
  --opendict "$downloads/전체 내려받기_우리말샘_xml_20260702.zip" \
  --cache-dir "$cache" --catalog data/rules/nikl-modern-endings.tsv \
  --output-dir "$output"

cargo build --release --locked --manifest-path tools/morph-compare/runner/Cargo.toml
runner=tools/morph-compare/runner/target/release/morph-benchmark-runner
for boundary in smart any; do
  "$runner" boundary full-pos "$boundary" "$output/cases.jsonl" "$output/$boundary.json"
done
python3 tools/nikl-lexicon/report_ending_runtime.py \
  --directory "$output" --revision "$(git rev-parse HEAD)"
```

Runner에는 `KFIND_FULL_POS_LEXICON`, `KFIND_ENRICHED_PREDICATES`와
`KFIND_COMPONENT_RESOURCE`로 사용하는 사전과 component 파일을 전달합니다.
`report.json`은 어미별 전체 일치, 부분 일치, 누락, 용례 정렬이 필요한 항목과
표준어 참조 표제어를 기록합니다. 표적 범위의 일부만 반환하는 결과도 검색 근거와 함께
남습니다.

## 뜻풀이별 문형 조회

`predicate_frames.py`는 고정 한국어기초사전에서 용언의 항목 ID, 뜻풀이 ID,
문형 원문, 문형 주석과 용법 참고를 추출합니다. 별도 TSV를 생성하고 NFC
표제어와 세부 품사 `VV·VA·VX`로 가능한 뜻풀이를 모두 조회합니다. 보조
동사와 보조 형용사는 원천 품사 열에서 구분합니다. 한 뜻풀이에 문형이
여러 개 있거나 문형이 비어 있는 경우도 보존합니다.

```sh
mkdir -p target/predicate-frames
python3 tools/nikl-lexicon/predicate_frames.py export \
  "$HOME/Downloads/전체 내려받기_한국어기초사전_xml_20260619.zip" \
  > target/predicate-frames/krdict.tsv
python3 tools/nikl-lexicon/predicate_frames.py lookup \
  target/predicate-frames/krdict.tsv VV:걷다 VX:보다
```

조회 결과의 슬롯은 번호, 표지 변이, 괄호로 명시된 선택성을 담습니다.
해석하지 못한 토큰과 위치는 `unresolved`에 남습니다. 괄호가 없는
슬롯의 표면 실현 여부와 어순은 문형 조회에서 판단하지 않습니다.
뜻풀이 선택과 검색 반환은 별도 판정입니다. 생성물에는
[국립국어원 데이터 고지](../../data/enriched/NOTICE.md)를 적용합니다.

Rust 런타임의 선택적 문형 자원은 같은 원천 ZIP에서 별도로 생성합니다.
`compile`은 ZIP의 SHA-256을 확인하고 정렬된 뜻풀이와 파싱된 슬롯을
바이너리로 내보냅니다. Rust 검사기는 모든 표제어·품사의 조회 결과와
초기화·조회 지연을 확인합니다.

```sh
scripts/build-predicate-frames.sh \
  "$HOME/Downloads/전체 내려받기_한국어기초사전_xml_20260619.zip" \
  target/predicate-frames
cargo run --locked --release -p kfind-data --bin kfind-data-inspect-predicate-frames -- \
  target/predicate-frames/krdict.kfpf VV:걷다 VX:보다
```

`krdict.kfpf`는 `MANIFEST.json`, `NOTICE.md`와 함께 배포합니다.
Contextual 엔진에 문형이 필요할 때 파일의 bytes를 명시적으로 전달합니다.

## 조사 catalog

`scripts/audit-nikl-particles.sh`는 같은 snapshot에서
`data/rules/nikl-modern-particles.tsv`와 runtime coverage report를 생성합니다.
구조화한 표제어, 품사, 상태와 source ID만 사용하며 정의와 용례는 수집하지
않습니다.

Catalog는 원자 조사 어휘와 host class를 기록합니다. 조사 결합은
`data/rules/particles.toml`의 role, host와 transition으로만 허용합니다. 예를 들어
`까지도`는 새 원자형이 아니라 `까지 → 도` 연쇄입니다.

## 어휘 항목 audit

`audit_lexemes.py`는 명시한 표제어를 세 snapshot에서 찾아 구조화 품사와 lexical
relation을 JSON으로 기록합니다. 사전 기반 표제어·파생·준말 근거와 corpus 용례나
자유 text 정의를 구분해야 하는 failure triage에 사용합니다.

`audit_attested_nominal_usages.py`는 표준국어대사전의 접미사 뜻풀이와 독립 명사
표제어를 연결한 목록에서 한 단어로 제시된 용례를 추출합니다. `--stdict`에 고정 ZIP,
`--cache-dir`에 사전 캐시를 지정하면 표제어·뜻풀이 식별자를 포함한 Rust 목록을 표준 출력으로
기록합니다.

`audit_bound_si_hosts.py`는 표준국어대사전에서 `-시(視)`가 붙은 표제어와 동형 명사를
대조합니다. 기본 출력은 검색에 사용하는 Rust 목록이고, `--format fixture`는 명사
질의의 음성 회귀 TSV를 출력합니다.

`audit_bound_nominal_prefixes.py`는 표준국어대사전의 붙임표, 원어, 품사와
동형 표제어를 대조합니다. 첫 성분의 독립 명사가 같은 원어를 쓰고 전체 명사의 뜻풀이를
사전 의미 번호로 직접 가리키면 접두사 분절을 생성하지 않습니다.
`--stdict`에 고정 ZIP, `--cache-dir`에 사전 캐시를 지정하면
`대-` 결합 명사와 해당 표제어 번호를 TSV로 출력합니다. 이 값은
[`stdict-bound-dae-prefix-usages.rs`](../../data/rules/stdict-bound-dae-prefix-usages.rs)에 대응합니다.
`--component`는 첫 성분의 접사 표제어와 원어가 일치하는 결합 명사를 추출합니다.
고유어 접두사는 접사 표제어에 제시된 단어 용례와 유일한 명사 표제어의 붙임표가
일치할 때 추출합니다. 두 분절을 공통
[`stdict-nominal-prefix-components.csv`](../../data/rules/stdict-nominal-prefix-components.csv)로
출력합니다. CSV의 표제어 번호와 정렬된 품사 `XPN`을 component 빌드에 사용합니다.
같은 표제어와 두 성분 경계가 MeCab의 명사 합성어와 일치하면 첫 품사를 `XPN`으로
교정합니다.

`audit_bound_nominal_suffixes.py`는 `--suffix-id`가 가리키는 표준국어대사전의 접미사와
같은 원어의 동형 의존 명사를 대조합니다. 붙임표와 원어가 일치하는 명사 표제어에 다른
분석의 동형 표제어가 없고 MeCab `NNG.csv`의 마지막 성분 범위가 일치하면 표제어 번호와
함께 TSV로 출력합니다. `--stdict`에 고정 ZIP, `--mecab-nouns`에 원본 `NNG.csv`,
`--cache-dir`에 사전 캐시를 지정합니다. `--suffix-id`를 반복하면 한 catalog에
합칩니다. Component 빌드는 이 자료에 정렬된 명사의 마지막 성분을 `XSN`으로
기록합니다.

`audit_hanja_nominalizer_hosts.py`는 MeCab의 합성 명사 분절을 표준국어대사전의
첫 성분 원어와 대조합니다. `--mecab`에 원본 CSV 디렉터리, `--stdict`에 고정
ZIP, `--cache-dir`에 사전 캐시를 지정하면 확인한 표제어와 식별자를 TSV로 출력합니다.

`audit_doeda_hosts.py`는 표준국어대사전과 우리말샘의 일반어 용언 중
`-되다`의 분절을 표시한 표제어에서 앞 성분과 출처를 추출합니다.
`--stdict`와 `--opendict`에 고정 ZIP, `--cache-dir`에 사전 캐시를 지정하면
[`nikl-doeda-hosts.rs`](../../data/rules/nikl-doeda-hosts.rs)에 대응하는 목록을 출력합니다.
개보수의 결합 용례는 인천연구원 자료에서 확인합니다.
[인천연구원 인천의 근대 체육사](https://www.ii.re.kr/base/board/read?boardManagementNo=18&boardNo=1329)

`audit_prefix_ha_hosts.py`는 표준국어대사전과 우리말샘에서 `-하다` 분절이
명시된 일반어 용언의 어기를 접두사 component CSV와 대조합니다.
고정 ZIP 두 개, `--cache-dir`와 `--components`에 해당 CSV를 지정하면
[`nikl-prefix-ha-derivation-hosts.rs`](../../data/rules/nikl-prefix-ha-derivation-hosts.rs)에
대응하는 목록을 출력합니다.
