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
