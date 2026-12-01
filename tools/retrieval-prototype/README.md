# 외부 백엔드 연동 예제

## SQLite와 WASM

Node.js의 `node:sqlite`와 SQLite 3.43 이상의 FTS5 환경에서 기존 원문 테이블을 1–3 Unicode scalar
gram으로 인덱싱하는 참조 예제입니다. 원문 쓰기와 posting 갱신은 같은 transaction에서
실행합니다. 검색은 tenant와 field별로 범위를 적용합니다. CandidatePlan을 한 개의
FTS Boolean 식으로 바인딩하고, 지원하지 않는 계획은 같은 권한 범위를 스캔합니다.

전체 리소스가 들어 있는 npm tarball을 설치하고 예제 파일을 소비자 프로젝트로
복사합니다. 레지스트리의 1.1.0은 이 예제에 필요한 API와 full POS export가 추가되기
전의 빌드입니다.

```sh
# 저장소 루트
pnpm --dir packages/kfind run build
npm pack ./packages/kfind --ignore-scripts

# 별도 npm 프로젝트
npm install /path/to/kfind-kfind-VERSION.tgz
node sqlite-wasm.mjs
```

함께 복사할 파일은 [sqlite-wasm.mjs](sqlite-wasm.mjs), [sqlite-index.mjs](sqlite-index.mjs),
[search-page.mjs](search-page.mjs), [conformance.mjs](conformance.mjs),
[smart-fixture.json](smart-fixture.json)입니다.

## 검색창 결과와 페이지

서비스 시작 시 세 asset을 읽어 Engine을 초기화합니다. 초기화 실패는 검색 서비스
준비 상태로 전달하고, 사용자 질의의 컴파일 오류는 입력 옆에 표시합니다. 컴파일한
matcher는 같은 검색 요청에서 재사용하고 작업이 끝나면 `free()`를 호출합니다.

`searchPage`는 제목, 본문 순서로 읽고 각 field를 ID 오름차순으로 정렬합니다.
Smart 검증 뒤 페이지당 결과 수를 적용합니다. Cursor의 `{ field, id }`를 같은 질의,
권한 범위와 read snapshot에서 사용합니다. 독립 HTTP 요청 사이에 snapshot을 유지하기
어렵다면 애플리케이션의 데이터 revision을 cursor에 묶고 갱신되었을 때 검색을 다시
시작합니다. 수정일이나 일치 수로 순위를 매길 경우 해당 순서와 고유 tie-breaker를
cursor에 포함하고 결과 제한 전에 그 정렬을 적용합니다. 질의 결과 순위는 애플리케이션이
결정합니다.

`page`는 계속할 수 있는 페이지 경계, `exhausted`는 후보 소진, `cancelled`와
`incomplete`는 실행 미완료를 뜻합니다. 동기 SQLite는 SQL 실행 사이와 후보
행 사이에서 취소를 확인합니다. `structuralVerificationIncomplete`는 그 페이지에서
실제로 검사한 field의 진단입니다. 여러 페이지를 합칠 때는 이 값을 OR로 집계합니다.

`highlight`는 JavaScript UTF-16 offset으로 원문을 나눕니다. 브라우저에는 일반
구간을 text node로, 강조 구간을 `mark.textContent`로 넣습니다. Rust에서 받은
UTF-8 byte offset을 JavaScript `slice`에 전달하려면 먼저 UTF-16 좌표로 변환합니다.

## 외부 어댑터 검증

`checkRetrieval(engine, fixture, scope, retrieve)`에 실제 어댑터를 전달합니다.
`retrieve(plan, scope)`는 동기 또는 비동기 generator이며, 각 항목의
`id`, `field`, `revision`, `body`를 반환합니다. 모든 후보 페이지를 읽은
경우에만 generator의 반환값으로 `{ exhausted: true }`를 전달합니다. 같은
snapshot에서 권한 범위에 속하는 원문을 fixture에 넣고, 오류와 중단은 호출자에게
전파합니다. fixture의 기대 결과는 같은 Engine으로 각 field 전체를 검색해
계산합니다. 원문에 직접 적용한 CandidatePlan이 선택하는 field를 모두 반환했는지
확인하고, 일치·원문 위치·atom·route·provenance와 후보 revision을 비교합니다.
구조 검증 진단은 실제 검증한 field에 적용됩니다.

## PostgreSQL 후보 조회

PostgreSQL 17의 `pg_trgm`으로 후보 ID와 revision을 조회하고 WASM matcher가 별도
원문 저장소를 검증합니다. 테스트용 PostgreSQL 인스턴스와 Node.js를 사용합니다.

```console
wasm-pack build crates/kfind-wasm --target nodejs --release --out-dir ../../target/nodejs -- --locked
PGHOST="$socket_dir" PGPORT="$port" node tools/retrieval-prototype/postgres.mjs target/nodejs/kfind_wasm.js
```

`socket_dir`과 `port`에는 격리된 테스트 인스턴스의 접속 정보를 지정합니다.
스크립트는 그 인스턴스의 `postgres` DB에서 `pg_trgm`을 활성화할 수 있는 권한을
사용하고 문서 행은 임시 테이블에 저장합니다. `psql`이 PATH에 없으면 두 번째
인자로 실행 파일의 경로를 전달합니다. 8개 질의의 후보 수와 최종 결과 수를 JSONL로
출력합니다. 일치 누락, 결과 차이 또는 원문 revision 오류 처리 실패 시 종료 코드가
0이 아닙니다.

## 앵커 묶음과 DB 내 집합 연산

`postgres-batch.mjs`는 JSON string 한 개가 한 줄인 corpus를 받아 독립 요청,
16개씩 묶는 요청, 단일 요청과 DB 내부 Boolean 실행을 비교합니다.
후보 ID가 가리키는 별도 원문의 WASM 검색 결과를 전체 검증과 대조합니다.

```console
node tools/retrieval-prototype/corpus.mjs "$korean_docs" 1000 medium |
  PGHOST="$socket_dir" PGPORT="$port" node tools/retrieval-prototype/postgres-batch.mjs target/nodejs/kfind_wasm.js
```

`korean_docs`는 benchmark 보고서의 Kubernetes 한국어 원본 디렉터리입니다.
스크립트는 논리 요청 수와 ID payload, 검증에 필요한 원문 바이트와 시간의
JSONL을 출력합니다. `KFIND_FULL_POS_LEXICON`, `KFIND_ENRICHED_PREDICATES`,
`KFIND_COMPONENT_RESOURCE`를 파일 경로로 지정하면 일반 사용자용 Smart
질의를 실행하고 후보 원문을 256개씩 읽습니다. 환경 변수가 없으면 Tagged
Any 비교를 실행합니다. 운영 연결에는 동일 snapshot과 중단·누락 전파를 적용합니다.
