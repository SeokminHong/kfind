# Rust와 JavaScript API

이 문서는 [kfind 기술 사양서](kfind.md)의 현행 규범적 계약이다.

## 0. 제품 계약

이 절은 뒤의 일반 설명보다 우선한다.

### 검색 정책과 조합

Rust `Engine::compile`과 JavaScript 검색 엔진의 `compile`은 `smart`, `exact`,
`broad`, `literal` 모드와 파생형, 구 간격 설정으로 `SearchMatcher`를 만든다. 기본 형태
검색은 NFC·NFD 앵커를 함께 사용한다. 단일 호출은 `Engine::search` 또는
`Kfind.search`에서 같은 컴파일·검색 경로를 사용한다.
기본 npm 배포물은 같은 준비 인터페이스에서 탐색 복구 `fuzzy`와 통사 정밀도 `precise`를
지원한다. Rust에서는 `fuzzy`에 `robust`, `precise`에 `robust`와 `contextual-evidence`
기능을 사용한다. 공통 검색은 선택한 입력 범위에서 물리적 좌표를 반환하고 복구한
일치를 표시한다. Smart 구와 괄호 대안에서는 각 질의 단위의 복구·정밀 검증 결과를
기존 질의 순서, 대안 및 구 간격에 따라 결합한다. 하나 이상의 복구 범위를 포함한
일치는 복구로 표시한다. Fuzzy는 Smart와 Exact에서 적용한다. Exact의 복구는 표준
형태를 검증한 뒤 투영된 원문 범위의 양끝도 독립 어절 경계인지 확인한다. Precise는
Smart·Exact·Broad의 후보에 근거가 확인된 경쟁 분석을 적용한다.
Literal의 고급 기능 및 Broad의 Fuzzy는 컴파일에서 옵션 오류를 반환한다.
ES module의 `createKfind()`는 패키지의 확장 용언을 준비하고 첫 형태 질의의
컴파일에서 Full POS를 검증한다. 질의 계획에서
성분이 필요하면 compact 성분 자료를 검증하고 Precise 검색은 용언 문형도 검증한다.
Node.js는 이때 각 파일을 읽는다. 브라우저는 동기 컴파일에 사용할 bytes를 생성 단계에서
받는다. 직접 구성한 프로필의 Precise 결과에는 선택한 통사 또는 통사·문형 정책을
`SearchProgress.precision_profile` 또는 `progress.precisionProfile`로 표시한다.

준비한 매처의 `search`는 원문 범위(`auto`, `raw`, `text`, `comments`)와
선택적 확장자 힌트 및 결과 수 제한을 받는다. 원문의 좌표와 조각을 반환하며,
결과 수가 제한에 닿으면 추가 일치를 찾기 전에 멈춘다. 결과의 `progress`는
열거 상태(`complete`, `limited`, `stopped`)와 그 시점까지의 검증 상태를 담는다.
`search_first`(`searchFirst`)는 제한을 하나로 설정한다. Rust의 `visit_matches`는
같은 정책으로 결과를 순회하며 콜백이 중단을 요청하면 `stopped`를 반환한다.
검증을 끝내지 못한 경우까지 확인된 일치 범위를 결과에 포함한다.

기본 반환에는 일치 및 atom의 물리적 범위, 불연속 조각 및 복구 여부를 담는다.
`details: true`는 형태 분석 출처와 복구 근거를 요청한다. 각 복구 근거에는 질의 atom
번호, 규칙, 편집 비용, 관측한 논리 표기와 교정 표기, 원문의 편집 범위 및 적용한
검증 정책을 담는다. 확인된 통사 구성은 판정에 사용한 근거와 원문의 조각을 포함한다.
Precise의 상세 결과는 각 atom의 검증 상태와 관찰된 해석을 담는다. 해석마다 통사 역할,
용언·품사, 질의 출처 지지 여부, 문형 판정 및 원문의 주어·목적어 조각을 제공한다.
Rust는 UTF-8 바이트, JavaScript는 UTF-16 코드 단위를 사용한다.

Literal 모드의 컴파일은 원문의 고정 부분 문자열을 찾는 재사용 매처를 만든다.
질의 전체를 원문의 물리적 문자열과 비교한다.

### 저수준 매처

형태 확장, 검색 경계, 문맥 정밀도, 입력 복구, 반환 상세 수준을 독립적으로 선택한다.
기존 `CompileOptions`는 형태 확장과 경계를 지정한다. 선택형 매처와 반환 메서드에서
정밀도·복구·상세 수준을 고른다. 기본값은 Inflection, Smart, NFC, 기본 형태 검색,
복구 Off와 기본 반환이다. Playground는 공통 검색의 Auto 입력 범위로 시작한다.

| 질의 또는 설정 | 문맥 정밀도 | Exploratory 복구 |
| --- | --- | --- |
| 단일 Smart atom과 Inflection 또는 Derivation | Syntax 또는 Frame을 지원한다. | 지원하는 국소 편집을 실험적으로 적용한다. |
| Literal 확장 또는 literal atom만 있는 단일 Smart 질의 | 기존 literal 범위를 보존한다. | 기존 literal 검색을 실행한다. |
| 단일 Token 또는 Any atom | 주어진 후보를 통사 또는 문형으로 검증한다. | Token에서 원문 어절 경계를 지켜 복구한다. |
| 구 또는 복합 분기 | 공통 검색에서 검증한 atom을 결합한다. | 공통 검색에서 복구한 atom을 결합한다. |
| 단일 atom으로 컴파일되는 같은 위치의 대안 | 단일 Smart atom과 같은 계약을 적용한다. | 단일 Smart atom과 같은 계약을 적용한다. |
| 정규화 None | 같은 질의 조건으로 원문 형태 검색과 정밀 판정을 실행한다. | 기존 형태 검색을 실행한다. |

Off는 표준 검색을 실행한다. 복구와 정밀도를 함께 요청하면
정밀 판정의 질의 제약을 먼저 적용하고, 유효한 표준 결과와 복구 결과를 같은 정책으로
검증한다. Frame 호출은 해당 WASM 또는 Rust API가 읽은 문형 리소스를 요구한다.
문형이 없으면 Syntax 메서드로 통사 정밀도를 따로 선택할 수 있다.

탐색적 복구가 미지원 조합에서 표준 범위를 반환하면 Rust의 `find_all_with_report`와
WASM 결과에 `unsupported` 상태를 기록한다. CLI의 `--diagnostics`에도 같은 값을 제공한다.
검색 중 일부 범위를 검증하지 못하면 확인된 일치와 복구 상태를 함께 반환한다.

기본 반환에는 원문 범위와 기본 매처가 보존하는 출처가 들어간다. 요약은 원문 범위,
판정 상태와 분석 유보 사유를 담는다. 상세는 문법적 경쟁, 실제 관측한 구성과 문형
지지 상태, 그리고 가능한 표제어·품사 후보를 제공한다. 후보와 문형 지지는 원문의 뜻풀이를
확정하지 않는다. 복구의 상세 반환은 원문 편집 범위와 복구 분석 문자열의 범위를 분리한다.
정밀 메서드의 반환 수준을 비교할 때 요약·상세에는 정밀 필터를 적용한다.
필터 없이 호출한 요약·상세는 Smart 범위와 함께 제외 후보의 근거를 조회하는 데 쓴다.

### 0.7 Rust 라이브러리와 WASM 대상

- Rust 라이브러리와 저수준 WASM 생성자는 filesystem, URL 또는 package asset 위치를
  추정하지 않는다. 호출자가 component 기능에 필요한 bytes를 명시적으로 전달한다.
- `kfind` 파사드 crate는 `ResourceBundle { full_pos, enriched_predicates, component }`와
  `Engine::with_resources(resources)`를 전체 사전 profile의 기본 생성 API로 제공한다. full POS binary와
  enriched predicate UTF-8 TSV는 생성 중 lexicon에 병합하고, component bytes는 compact resource로
  검증해 engine이 소유한다. 각 필드는 선택 사항이며 빈 bundle은 `Engine::new()`와 같은 profile이다.
- 기존 `with_full_pos`, `with_component_resource`, `with_full_pos_and_component` 생성자는 1.x 호환
  API로 유지하되 같은 bundle 생성 경로에 위임한다.
- 1.0의 안정 Rust facade는 `Engine`, `Matcher`, `ResourceBundle`, compile option·오류와 match
  provenance 타입을 crate root에 둔다. 이 타입의 공개 method, enum variant와 field는 1.x 호환
  계약이다.
- caller-configured `Lexicons`, `QueryPlan`과 matcher의 plan 접근은 `kfind::expert` 아래에만 둔다.
  expert API는 계획 IR과 사전 조립 실험을 위한 것으로 1.x 안정 facade 계약에 포함하지 않는다.
  root의 engine 생성·검색 경로는 expert 타입을 인자나 반환값으로 노출하지 않는다.
- 공개 Rust API는 `kfind` facade를 crates.io에 배포해 제공한다. `kfind-data`, `kfind-morph`,
  `kfind-query`, `kfind-matcher`, `kfind-search`, `kfind-testkit`은 facade와 검증 도구를
  구성하는 workspace 내부 crate다.
- component resource는 생성 이후 first-use에 자동 fetch·load하지 않는다. 검증된 resource는 engine이
  소유하고 여러 matcher에서 재사용하며 query compile마다 다시 decode하지 않는다. resource가 없는
  engine에서 source 또는 runtime component capability가 필요한 smart plan을
  compile하면 명시적 `ComponentResourceRequired` 오류를 반환하고 기존 경계 판정으로
  fallback하지 않는다.
- component resource decoder는 resource를 공개하기 전에 모든 section digest와 payload 구조를
  검증하고 header의 package version이 현재 binary/library version과 정확히 같은지 확인한다.
  Encoded component resource는 128 MiB를 초과할 수 없으며, decoder는 section digest 계산이나
  payload 구조 검증을 시작하기 전에 이 상한을 검사한다.
  Native에서는 큰 index와 payload section의 digest를 서로 다른 thread에서 검증할 수 있고,
  같은 큰 resource의 payload 구조 검증을 section digest 검증과 겹쳐 수행할 수 있다. Thread를
  만들 수 없으면 순차 검증으로 돌아간다. WASM은 section을 순차로 검증하며, 같은 section의
  SHA-256 상태를 나눠 읽는 입력 사이에 이어 쓴다. 어느 경로도 digest나 payload
  구조 검증을 생략하거나 두 검증이 모두 끝나기 전 resource를 engine 상태에 설치하지 않는다.
  병렬 경로에서 두 검증이 모두 실패하면 section digest 오류를 먼저 반환한다.
- section SHA-256은 지원 CPU에서 runtime detection으로 hardware backend를 사용하고, 사용할 수
  없으면 target-compatible backend로 돌아간다. Backend와 무관하게 같은 digest를 계산하며 검증
  범위와 오류 계약을 바꾸지 않는다.
- 같은 fail-fast 계약은 저수준 `MorphMatcher` 생성자에도 적용한다. resource가 필요한 plan을
  `MorphMatcher::new`로 만들면 `MorphMatcherBuildError::ComponentResourceRequired`를 반환하며,
  resource 또는 evaluator를 받는 생성자만 해당 plan을 초기화할 수 있다.
- 생성 후 `Engine::load_component_resource(component_resource)`와 JavaScript
  `loadComponentResource(componentResource)`로 resource를 명시적으로 초기화하거나 교체할 수 있다.
  새 bytes를 모두 검증한 뒤에만 상태를 교체하며 실패하면 기존에 검증된 resource를 유지한다.
- engine은 full POS, enriched predicate와 component resource의 초기화 여부를 각각 getter로 노출한다.
  resource가 필요 없는 literal, `token`, `any`와 boundary-only plan은 component가 없는
  engine에서 그대로 compile한다.
  component를 이미 설치한 engine은 `any`에서 융합·생략 지정사, 명사를 수식하는
  대명사 축약형, 대명사와 주제 보조사의 축약형, 본용언의 `-아/-어` 연결형 뒤에 붙은
  보조 용언의 범위를 구조로 확인한다.
- 라이브러리 matcher는 UTF-8 byte slice에서 겹치지 않는 match와 형태 분석 provenance를
  반환한다. 파일 순회, 인코딩 판별, 출력 형식과 CLI locale 처리는 라이브러리 API에
  포함하지 않는다.
- `kfind`, `kfind-wasm`, `kfind-data`, `kfind-morph`, `kfind-query`, `kfind-matcher`는
  Rust 1.97에서 `wasm32-unknown-unknown` 대상으로 빌드되어야 한다.
- `kfind-wasm`은 `wasm-bindgen` JavaScript glue와 TypeScript declaration을 생성한다.
  npm package metadata와 게시 계약은 [0.8절](distribution.md)을 따른다.
- JavaScript API는 `Kfind.withResources({ fullPos?, enrichedPredicates?, component? })`를 전체 사전
  profile의 기본 생성 API로 제공한다. binary resource는 `Uint8Array`, enriched predicate TSV는
  JavaScript string이다. `new Kfind(componentResource?)`와
  `Kfind.withFullPos(fullPos, componentResource?)`는 같은 bundle 경로에 위임하는 호환 API다.
  재사용 가능한 `Matcher`를 만드는 `compile`, 수동 `loadComponentResource`, UTF-16 JavaScript
  문자열을 검색하는 `findAll`을 제공한다.
  component bytes를 명시했을 때 빈 bytes, 손상, schema·source mismatch는
  `failed to initialize kfind` JavaScript `Error`다. component가 없는 인스턴스의 component smart
  compile은 `failed to compile query` JavaScript `Error`이며 자동 load나 fallback을 수행하지 않는다.
- WASM binary에는 compact component resource bytes를 `include_bytes!` 또는 동등한 방식으로
  포함하지 않는다. binding은 URL fetch, filesystem과 bundler asset resolution을 수행하지 않으며
  호출자가 외부 호스팅 URL 또는 별도 정적 asset에서 bytes를 읽어 생성자에 전달한다.
- npm은 같은 배포의 full POS, enriched predicate, component를 `@kfind/kfind/assets`의
  URL export로 제공한다. 호출자가 필요한 asset을 명시적으로 읽어 초기화하며 브라우저와
  Node.js에서 같은 데이터 포맷을 사용한다. Full POS는 WASM에 내장하지 않는다.
- `compile`은 선택적 camelCase 객체로 `expand`, `boundary`, `pos`, `normalization`,
  `maxGap`, `literal`을 받는다. 값 집합과 충돌 규칙은 CLI compile option과 동일하며
  알 수 없는 필드, 잘못된 값과 컴파일 실패는 JavaScript `Error`로 드러낸다.
- match와 atom의 `start`, `end` offset은 JavaScript `String.prototype.slice`에 바로
  사용할 수 있는 UTF-16 code unit 기준이다. 각 atom은 core·token span과 모든
  `analysisIndex`, `rulePath` provenance를 보존한다.
- Contextual matcher의 `findAllPrecision(text, frames)`은 정밀 정책을 적용한
  뒤 기본 `Match[]` 형태로 반환한다. `findAllSummary(text, frames, precision?)`은
  범위, 판정 상태와 분석 불가 사유를 반환한다. `findAll`은 상세 문맥 증거를 제공한다.
  문형 파일 없이 통사 정밀 판정을 적용하려면 `findAllSyntaxPrecision(text)`,
  `findAllSyntaxSummary(text, true)` 또는 `findAllWithSyntax(text, true)`를 사용한다.
  마지막 두 메서드에서 정밀 옵션을 생략하면 Smart의 반환에 통사 판정 정보를 붙인다.
  문형을 받는 메서드에는 `PredicateFrameResource`가 필요하며 통사 판정에 문형 근거를 더한다.
  같은 정책을 쓰는 호출은 상세 수준과 관계없이 같은 범위를 반환하며 분석을 유보한
  경우 기본 Smart 범위를 보존한다.
- 관형형 출처만 있는 반환은 뒤쪽 머리를 요구한다. 문장 끝까지 확인한 서술어
  구성이 그 머리가 될 수 있는 경로를 배제하고 같은 표적에 격 논항이나 관형사가
  직접 꾸미는 명사구가 성립하면 정밀 검색에서 해당 반환을 제외한다.
  미래 관형형은 같은 조건에서 어휘 부사와도
  비교한다. 체언과 결합한 서술어나 미확정 어절이 머리의 가능성을 남기면 반환을
  보존한다. 왼쪽이 잘린 분석에서도 표적부터 문장 끝까지 관측한 경우에는 이 판정을
  적용할 수 있다. Smart 범위에 판정 정보를 붙여 조회하면 이 판정은
  `CompetingStructure`로 표시된다.
- 관형형·명사화·목적격 문형 경쟁의 상세 증거에는 판단에 사용한 구성 조건,
  경쟁 근거, 근거 어절 범위와 확인한 원문 범위가 `construction`으로 나타난다.
  `FrameAccusativePredicate`는 실제 목적어를 경쟁 용언의 사전 문형과 함께 대조한 근거다.
  Rust는 `ContextualMatcher::find_all_with_construction`에서 이 근거를
  UTF-8 바이트 범위로 조회한다. JavaScript 상세 조회는 같은 범위를 UTF-16으로
  제공한다.
- Contextual의 TypeScript 선언은 통사 증거와 판정 요약의 좌표, 표제어·품사,
  논항과 문형 지지 상태를 제공한다. npm 프로필별 엔진과 매처 타입은
  해당 프로필에서 생성한 객체에 대응한다. 리소스 bytes는 각 엔진이
  자체 메모리에서 검증하고 디코딩한다.
- 상세 증거에서 보조 용언의 어간이 원문 범위와 맞고 같은 표제어와 품사의 질의
  출처가 확인되면 표제어와 `VX`를 제공한다. 복합 서술어의 논항과 문형 근거는
  본용언 대안에서 확인할 수 있다.
- 문형에 있는 `-기로`와 표면이 같고 관형 수식을 받는 명사구의
  직접 근거도 있는 경우, 절 표지의 문형 지지는 `Partial`로 표시한다.
- 기본 CI는 Linux와 x64 Windows에서 네이티브 Rust 테스트를 실행한다.
  POSIX process·file-lock 계약을 사용하는 benchmark guard와 `getrusage` 기반 morph index
  benchmark test는 Linux에서 실행하고, Linux에서 MSRV의 `kfind-wasm` build를 검사한다.

## 24. 공개 코드 인터페이스

Rust의 `Matcher::find_all_structured(source, format, max_matches, &diagnostics)`와
JavaScript의 `Matcher.findAllStructured(source, format, maxMatches?)`는 연속
원문 범위와 불연속 조각을 반환한다. Rust는 UTF-8 바이트, JavaScript는 UTF-16
코드 단위를 사용한다. `InputFormat::visit`과 JavaScript의 `structuredRegions`는
같은 입력 영역을 제공한다. Syntax, Frame 또는 Robustness의 증거를 원문에 표시할
때 영역의 `source_ranges` 또는 UTF-16 `mappings`로 돌려보낸다. `verbatim`
매핑은 상대 오프셋을 보존하고, 치환 매핑은 원문 범위 전체를 가리킨다.

일반 사용자 검색창에서는 품사를 지정하지 않고 기본 CompileOptions로 컴파일한다.
기본값은 Smart 경계, Inflection 확장과 NFC이며, 전체 사전 프로파일은 full POS,
enriched predicate와 component를 engine 초기화 시 함께 전달한다. 검색 입력과
같은 원문·프로파일로 후보 조회 결과를 검증한다. 명시적 품사와 Any를 사용하는
에이전트 자동화의 질의 정책은 기존 계약을 따른다.

Rust 공개 API는 재사용 가능한 `Engine`과 컴파일된 `Matcher`를 중심으로 한다.

```rust
let engine = Engine::with_resources(ResourceBundle {
    full_pos: Some(full_pos_bytes),
    enriched_predicates: Some(enriched_predicates),
    component: Some(component_bytes),
})?;

let matcher = engine.compile_morphology("권한", &CompileOptions::default())?;
let matches = matcher.find_all("사용자권한을 확인한다.".as_bytes());
```

- `Engine::new`는 embedded lexicon만 초기화한다.
- `ResourceBundle`과 `Engine::with_resources`는 full POS, enriched predicate와 component resource를
  한 profile로 검증한다. 기존 개별 생성자는 이 경로에 위임한다.
- `load_component_resource`는 새 bytes를 모두 검증한 뒤 상태를 교체하며 실패하면 기존
  resource를 보존한다.
- `compile`은 query plan과 anchor matcher를 만들고 component resource가 필요한 plan의 누락을
  `ComponentResourceRequired`로 보고한다.
- `Matcher::find_at`과 `find_all`은 UTF-8 byte offset과 형태 provenance가 포함된
  `PhraseMatch`를 반환한다. `find_all_limit(input, max_matches)`는 같은 결과를 최대
  `max_matches`개까지 수집하고 추가 일치가 있으면 `MatchLimitExceeded`를 반환한다.
  `max_matches = 0`은 일치가 없을 때만 빈 결과를 반환한다.
- `find_at_with_route`, `find_all_with_routes`, `find_all_with_routes_limit`과
  `find_all_with_routes_with_diagnostics`는 기존 `PhraseMatch` 구조를 유지하면서 선택된
  쿼리 atom 번호를 `RoutedMatch.query_atom_indices`에 함께 반환한다.
- root의 `PhraseMatch`, `VerifiedSpan`, `Origin`, `RuleId`와 compile option·오류는 1.x 안정
  계약이다. `QueryPlan`, candidate program·structural constraint 표현, `Lexicons`와 plan inspection은 `kfind::expert`의
  변경 가능한 저수준 API다.
- `Matcher::candidate_plan()`은 인덱스가 일치 가능성이 있는 원문을 선별할 때 쓰는
  `CandidatePlan`을 반환한다. `All`, `None`, `Contains`(원문 byte열 포함), `And`, `Or` 노드를
  의존 노드가 먼저 오는 순서로 제공한다. 노드 번호는 해당 계획에서만 유효하다.
  계획의 필요조건을 만족하지 않는 원문에는 matcher가 반환할 일치가 없다.
  지원하지 않는 조건을 만나면 그 조건을 만족할 수 있는 원문 전체를 포함하도록 완화하거나
  오류를 반환한다. 후보와 같은 snapshot의 전체 원문을 matcher로 검증해야 span과 route,
  provenance를 얻을 수 있다. 구조 검증 진단은 실제 검증한 원문에 해당한다.
- CI는 `kfind` crate의 공개 Rust API를 최신 1.x 정식 release tag와 비교해 1.x 호환성 파괴를 거절한다.
- workspace 내부 crate는 게시하지 않으며 `kfind::expert` 외의 경로를 공개 API로 간주하지 않는다.
- JavaScript API는 같은 profile을 `Kfind.withResources`, 같은 수명 주기를
  `loadComponentResource`, `compile`, `Matcher.findAll`, `Matcher.findAllLimit`,
  `Matcher.findAt`, `Matcher.findAllWithDiagnostics`로 노출한다. 일치 span과 `findAt`의
  시작 위치는 UTF-16 code unit이다. `findAllLimit`은 결과가 상한을 초과하면 오류를 던지고,
  `findAt`은 일치가 없으면 `null`을 반환하며 surrogate pair 중간 위치는 거절한다.
  `findAllWithDiagnostics`는 일치 목록과 구조 검증 불완전 여부를 반환한다.
  괄호 또는 phrase와 대안을 함께 사용하는 쿼리의 match에는 선택된 원본 atom 번호를
  `queryAtomIndices`로 포함한다.
- JavaScript의 `Matcher.candidatePlan()`은 `version: 1`, `root`, `nodes`를 반환한다.
  `nodes`는 `kind`가 `all`, `none`, `contains`, `and`, `or`인 레코드의 배열이다.
  `contains.text`의 UTF-8 byte열을 원문에서 찾는다. `and.children`과 `or.children`은
  앞에 있는 노드 번호의 배열이다.

### SQLite 스칼라 함수

`kfind-sqlite`의 `register_functions`는 호출자의 SQLite 연결에 고정된
`ResourceBundle`과 `CompileOptions`로 `kfind_match(body, query)`와
`kfind_matches(body, query)`를 등록한다. 두 인자는 UTF-8 TEXT를 받으며 어느 한쪽이
NULL이면 결과도 NULL이다. 빈 원문은 빈 검색 결과를 반환하며 빈 질의는 컴파일 오류다.

`kfind_match`는 일치가 있으면 1, 없으면 0을 반환하며 판정에 사용한 검색에서 구조 검증
불완전을 관측하면 SQL 오류를 반환한다. `kfind_matches`는 모든 일치의 원문 byte span,
atom span, route, provenance와 `structuralVerificationIncomplete` 플래그를 JSON으로
반환한다. 호출자가 일치 결과와 함께 구조 진단을 수집할 때는 `kfind_matches`를 사용한다.
리소스 초기화와 컴파일 오류는 호출자에게 전달한다.
두 함수는 직접 실행한 SQL에서 사용한다. 스키마에 저장되는 표현에는 리소스와 설정의
수명이 연결되어 있지 않으므로 SQLite의 `DIRECTONLY` 조건을 적용한다.

### SQLite 참조 인덱스

`IndexedStore`는 SQLite main schema에서 별도의 원문 테이블과 인코딩 Unicode scalar
1–3 gram FTS5 인덱스를 관리한다. 원문 변경과 인덱스 변경은 같은 SQL 문과
transaction에서 적용되며 rollback도 함께 적용된다. 인덱스 포맷은 사전·형태 규칙
버전과 독립적이다. 원문과 인덱스의 일관성 검사는 `check_integrity`, 재구축은
`rebuild`로 실행한다. Backfill은 transaction에서 원문을 삽입한다.

검색은 문서 ID 순서로 원문 전체를 검증한다. 호출자는 `SearchMode::Indexed`와
`SearchMode::Scan`을 선택할 수 있다. 인덱스 계획이 전체 후보로 완화되면 직접
스캔을 사용한다. `SearchOptions`로 문서 ID cursor와 문서당 일치 수 상한을 전달할 수
있다. 같은 snapshot의 여러 페이지에는 읽기 transaction 하나를 사용한다. 상한 초과와
SQLite 중단은 오류로 전달한다. 검색 결과에는 실제 검증에서 관측한 구조 검증 불완전
여부와 호출자의 조기 종료 여부가 포함된다.

### SQLite 기존 테이블 인덱스

검색창은 권한 범위의 원문을 대상으로 후보를 확인한 뒤 형태 검증을 수행하고 결과 수를
제한한다. Cursor는 정렬 키를 포함하며 같은 원문 snapshot, 검색어와 권한 범위에서
사용한다. 구조 검증 불완전은 읽은 원문에서 관측한 진단이며 소진, 페이지 경계 및
사용자 취소는 별도의 실행 상태다.

`SourceIndex`는 호출자가 소유한 main schema의 rowid 테이블을 대상으로 한다.
인덱스마다 이름, 단일 `INTEGER PRIMARY KEY` 열과 단일 TEXT 열을 지정한다.
원문은 원래 테이블에서 읽으며 NULL 열은 검색 범위에서 제외한다. 복수 field는
각각 인덱싱하고 검증한다.

설치와 backfill은 쓰기 transaction 하나에서 이루어진다. 연결별 쓰기 초기화는
`register_source_index_writer`를 사용한다. SQLite가 REPLACE의 암시적 삭제에도
삭제 trigger를 실행하도록 쓰기 연결의 `recursive_triggers`가 켜져 있어야 한다.
`open`은 포맷과 schema를 확인하며 `drop_index`는 인덱스가 만든 객체만 제거한다.

`candidate_ids`는 ID를 반환하는 subquery와 바인딩을 제공한다. 전체로 완화된
계획은 범위 SQL을 그대로 사용한다. 호출자는 tenant, 권한, 상태 등의 조건을 SQL에
적용하고, 그 SQL이 돌려준 ID와 전체 원문만 `verify_rows`에 전달한다.
결과 수 제한은 형태 검증 이후에 적용한다. 조회와 검증에 동일한 snapshot을 사용한다.

SQLite planner는 gram 집합을 단순한 FTS Boolean 조건으로 표현할 수 있을 때
한 번의 MATCH로 실행한다. 깊게 중첩된 계획은 CTE 집합 연산으로 공유하며
바인딩과 SQL 한도에 맞춰 조건을 완화할 수 있다.
