# Rust와 JavaScript API

이 문서는 [kfind 기술 사양서](kfind.md)의 현행 규범적 계약이다.

## 0. 제품 계약

이 절은 뒤의 일반 설명보다 우선한다.

### 검색 정책과 조합

Rust `Engine::compile`과 JavaScript 검색 엔진의 `compile`은 `smart`, `exact`,
`broad`, `literal` 모드와 파생형, 구 간격 설정으로 `SearchMatcher`를 만든다. 기본 형태
검색은 NFC·NFD 앵커를 함께 사용한다. 단일 호출은 `Engine::search` 또는
`engine.search`에서 같은 컴파일·검색 경로를 사용한다.
기본 npm 배포물은 같은 준비 인터페이스에서 탐색 복구 `fuzzy`와 통사 정밀도 `precise`를
지원한다. Rust에서는 `fuzzy`에 `robust`, `precise`에 `robust`와 `contextual-evidence`
기능을 사용한다. 공통 검색은 선택한 입력 범위에서 물리적 좌표를 반환하고 복구한
일치를 표시한다. Smart 구와 괄호 대안에서는 각 질의 단위의 복구·정밀 검증 결과를
기존 질의 순서, 대안 및 구 간격에 따라 결합한다. 하나 이상의 복구 범위를 포함한
일치는 복구로 표시한다. Fuzzy는 Smart와 Exact에서 적용한다. Exact의 복구는 표준
형태를 검증한 뒤 투영된 원문 범위의 양끝도 독립 어절 경계인지 확인한다. Precise는
Smart·Exact·Broad의 후보에 근거가 확인된 경쟁 분석을 적용한다.
Literal의 고급 기능 및 Broad의 Fuzzy는 컴파일에서 옵션 오류를 반환한다.
Node.js와 브라우저의 `createKfind()`는 검색 자료를 읽기 전에 엔진을 반환한다.
비동기 `compile`과 `search`는 형태 질의에 필요한 Full POS와 보강 용언을 준비하고,
만들어진 질의 계획에 따라 compact 성분 자료와 용언 문형을 준비한다. Literal 모드는
검색 자료를 요청하지 않는다. 같은 엔진에서 진행 중인 리소스 설치를 공유하고,
오류를 호출자에게 전달한 뒤 다음 요청에서 재시도할 수 있다. 설치한 자료는
준비한 매처 사이에서 공유한다. 직접 구성한 프로필의 Precise 결과에는 선택한 통사 또는 통사·문형 정책을
`SearchProgress.precision_profile` 또는 `progress.precisionProfile`로 표시한다.

준비한 매처의 `search`는 원문 범위(`auto`, `raw`, `text`, `comments`)와
선택적 확장자 힌트 및 결과 수 제한을 받는다. 원문의 좌표와 조각을 반환하며,
결과 수가 제한에 닿으면 추가 일치를 찾기 전에 멈춘다. 결과의 `progress`는
열거 상태(`complete`, `limited`, `stopped`)와 그 시점까지의 검증 상태를 담는다.
`search_first`(`searchFirst`)는 제한을 하나로 설정한다. `visit_matches`(`visitMatches`)는
같은 정책으로 결과를 순회하며 콜백이 중단을 요청하면 `stopped`를 반환한다.
검증을 끝내지 못한 경우까지 확인된 일치 범위를 결과에 포함한다.
줄 단위 Raw의 복구 및 정밀 검증은 물리적 줄 경계에서 나뉜 영역을 순서대로 검사한다.
일치를 반환한 뒤 중단하면 후속 영역을 검증하지 않는다.

Markdown을 작은 영역으로 나누어 해석할 때 영역에 걸친 표현의 처리를 보장할 수
없으면 `SearchProgress.presentation_limited` 또는 `progress.presentationLimited`를
표시한다. Auto는 확인한 원문 및 표현 일치를 반환하고 Text는 확인한 표현 일치를
반환한다. 열거와 형태 검증 상태는 각각의 결과를 계속 나타낸다.

기본 반환에는 일치 및 atom의 물리적 범위, 불연속 조각 및 복구 여부를 담는다.
Auto는 동일한 원문 범위를 한 번 반환한다. 표준 분석을 우선하며, 복구 여부가 같으면
불연속 원문 조각이 있는 분석을 우선한다. 동률에서는 원문 검색 순서를 적용한다.
같은 atom 경계와 질의 경로의 분석 출처는 합친다. 다른 유효한 분석은 상세 결과의
대안에 담는다.
`details: true`는 형태 분석 출처와 복구 근거를 요청한다. 각 복구 근거에는 질의 atom
번호, 규칙, 편집 비용, 관측한 논리 표기와 교정 표기, 원문의 편집 범위 및 적용한
검증 정책을 담는다. 확인된 통사 구성은 판정에 사용한 근거와 원문의 조각을 포함한다.
상세 설정과 관계없이 일치의 순서와 범위, atom 범위, 질의 경로, 복구 여부와 검색의
`progress`는 동일하다. Precise의 상세 결과는 각 atom의 관찰 상태와 해석을 담는다.
추가 관찰이나 근거 좌표의 투영에서 생긴 불완전성은 해당 상세 항목에 기록한다. 해석마다 통사 역할,
용언·품사, 질의 출처 지지 여부, 문형 판정 및 원문의 주어·목적어 조각을 제공한다.
Rust는 UTF-8 바이트, JavaScript는 UTF-16 코드 단위를 사용한다.

Literal 모드의 컴파일은 원문의 고정 부분 문자열을 찾는 재사용 매처를 만든다.
질의 전체를 원문의 물리적 문자열과 비교한다.

### Rust 엔진과 리소스

Rust의 `Engine::new()`는 내장 사전 프로파일을 초기화한다. Full POS, 보강 용언,
성분 리소스를 함께 쓰려면 `Engine::with_resources(ResourceBundle)`로 구성한다.
`Engine::load_predicate_frames`는 이후에 컴파일할 Precise 질의에 문형을 설치한다.
리소스는 검증이 끝난 뒤 엔진에 설치하며 동일 엔진에서 컴파일한 매처가 공유한다.

```rust
use kfind::{Engine, SearchQueryOptions, SourceOptions};

let engine = Engine::new()?;
let matcher = engine.compile("v:걷다", SearchQueryOptions::default())?;
let result = matcher.search("길을 걸었다.", SourceOptions::default());
```

`Engine::search`는 원문, 질의, `SearchQueryOptions`, `SourceOptions`를 받는다.
`SearchCompileError`는 잘못된 질의, 정책 오류 및 필수 성분 리소스 누락을 전달한다.
`SearchProgress`의 정밀 프로파일은 통사만 확인했는지 문형도 사용했는지 표시한다.

성분 리소스가 필요한 계획은 준비 단계에서 해당 요구를 드러낸다. 구조 검증을
보강할 수 있는 계획은 프로파일에 포함된 성분 자료를 사용한다. Literal은 형태 사전을
요구하지 않는다. 구체적인 리소스 형식 및 검증은 [리소스 사양](resources.md)을 따른다.

성분 자료는 인코딩 크기 128 MiB 이하를 요구한다. 디코더는 설치 전에 엔진 버전,
각 섹션의 SHA-256 및 payload 구조를 검증한다. Native는 큰 섹션의 digest와 구조
검증을 병렬로 진행할 수 있으며 WASM은 순차 검증한다.

### JavaScript 엔진과 수명

`@kfind/kfind`는 `createKfind()`로 엔진을 만든다. `await engine.compile(query, options)`은
`SearchMatcher`를 반환하며 `await engine.search(text, query, options)`는 같은 계층에서
한 번 검색한다. 준비한 매처의 검색은 동기 API다. 컴파일 옵션은 `mode`, `derived`, `maxGap`, `fuzzy`, `precise`다.
실행 옵션으로 `scope`, `extension`, `limit`, `details`를 지정한다.

`SearchMatcher.search`, `searchFirst`, `visitMatches`는 컴파일한 검색 정책을
적용한다. 완료된 작업의 매처와 엔진 수명은 각각 `free()`로 종료한다. Node.js와 브라우저
번들러는 동일한 형식의 리소스를 사용하며 바이트의 위치는 `@kfind/kfind/assets`에서
읽는다. 컴파일 오류에는 지원하지 않는 옵션이나 잘못된 질의, 필요 리소스 오류가 포함된다.

### 원문 매핑과 정밀 검증

Text와 Comments의 논리 문자열은 원문의 연속 또는 불연속 구간에 대응한다.
보존된 조각은 내부 상대 오프셋을, 엔티티나 구분자처럼 치환한 조각은 치환된 범위 전체를
가리킨다. 상세 요청은 원문에 매핑한 복구 편집과 통사 구성, 문형 판정에 사용된 논항 조각을
반환한다.

관형형 출처만 있는 후보는 뒤쪽 머리를 요구한다. 원문 끝까지 확인한 서술어 구성,
직접 꾸미는 명사구 또는 격 논항과 같은 형태·통사 제약이 대상 경로를 배제할 때만
해당 후보를 제외한다. 미래 관형형은 같은 조건에서 어휘 부사와도 비교한다.
유효한 대안이 있거나 구조를 확인할 수 없으면 원문 일치 범위를 보존한다.

각 해석은 질의 출처와 실제 원문을 연결하고 문형 지지를 기록한다. 예를 들어
목적격 문형 경쟁은 관측한 목적어와 경쟁 용언의 사전 문형을 대조한다. 문형 표기와 명사구
구성이 모두 가능한 `-기로`는 절 표지에 부분 지지를 기록한다. 보조 용언의 원문 어간과
질의 출처가 일치하면 보조 용언의 표제어와 품사를 제공한다.

### 분석 조사용 바인딩

`kfind::expert`와 `@kfind/kfind/expert`는 사전 구성, 후보 계획 조회와 개별 분석
판정의 조사 경로다. 리소스는 호출자가 제공하며, 원문 후보 조회 계약은
[외부 인덱스 조회](../docs/retrieval.md)를 따른다.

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
