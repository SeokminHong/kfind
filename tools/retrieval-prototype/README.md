# PostgreSQL 후보 조회 실험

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
JSONL을 출력합니다. 운영 연결에는 동일 snapshot과 중단·누락 전파를 적용합니다.
