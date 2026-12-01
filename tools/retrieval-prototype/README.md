# 외부 백엔드 연동 예제

## SQLite와 WASM

Node.js의 `node:sqlite`가 있는 환경에서 원문 테이블과 별도 posting 테이블을
같은 DB에 둡니다. 원문 쓰기와 posting 갱신은 같은 transaction에 실행합니다.
검색 범위는 tenant와 field별로 적용하고, 후보를 ID 순서로 나누어 같은 read
transaction에서 검증합니다. 후보 페이지 크기는 최종 결과 수를 제한하지 않습니다.

저장소에서 패키지를 빌드한 뒤 별도 npm 프로젝트에 설치하고 다음 파일을
복사합니다. `lexicon.bin`은 같은 kfind 버전의 full POS 빌드 결과입니다.
레지스트리의 1.1.0에는 이 예제에 필요한 `candidatePlan`과
`findAllWithDiagnostics`가 아직 없습니다.

```sh
# 저장소 루트
pnpm --dir packages/kfind run build
npm pack ./packages/kfind --ignore-scripts

# 별도 npm 프로젝트
npm install /path/to/kfind-kfind-1.1.0.tgz
node sqlite-wasm.mjs /path/to/lexicon.bin
```

함께 복사할 파일은 [sqlite-wasm.mjs](sqlite-wasm.mjs),
[conformance.mjs](conformance.mjs), [smart-fixture.json](smart-fixture.json)입니다.
예제는 패키지 asset을 명시적으로 읽고 Engine을 재사용합니다.
동기 SQLite 실행에서는 취소를 페이지와 행 사이에서 확인합니다.

## 외부 어댑터 검증

`checkRetrieval(engine, fixture, scope, retrieve)`에 실제 어댑터를 전달합니다.
`retrieve(plan, scope)`는 동기 또는 비동기 generator이며, 각 항목의
`id`, `field`, `revision`, `body`를 반환합니다. 모든 후보 페이지를 읽은
경우에만 generator의 반환값으로 `{ exhausted: true }`를 전달합니다. 같은
snapshot에서 권한 범위에 속하는 원문을 fixture에 넣고, 오류와 중단은 호출자에게
전파합니다. fixture의 기대 결과는 같은 Engine으로 각 field 전체를 검색해
계산합니다. 일치·원문 위치·atom·route·provenance와 후보 revision을 비교합니다.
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
