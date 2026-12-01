# PostgreSQL 후보 조회 실험

macOS arm64의 임시 PostgreSQL 17.6 인스턴스에 문자열 후보용 `pg_trgm` GIN
인덱스를 만들고 Node.js 26.11.1에서 원문 저장소를 별도 메모리 맵으로 유지했다.
후보 조회는 비동기 `psql` 연결로 실행하고 원문 검증은 WASM matcher에서 실행했다.

일반 앵커는 PostgreSQL `LIKE`에 값으로 바인딩하고 패턴의 `%`, `_`, `!`를
리터럴로 처리했다. GIN은 재검사가 포함된 `LIKE` 조회를 가속했다. Trigram
유사도 점수나 일치 문서 수 제한은 적용하지 않았다. PostgreSQL TEXT로
표현할 수 없는 NUL 포함 문서는 일반 조회와 합쳤고, NUL이 있는 앵커는 전체로
완화했다. Boolean 집합 연산은 JavaScript에서 실행했다.

원문 9개와 질의 8개에 대해 200개 고유 앵커를 조회했다. 전체 원문을 검증했을 때와
후보 조회 뒤 검증했을 때 문서와 match·atom span, 선택 경로, provenance가
일치했다. 질의에 따라 후보는 1–9개였다. 원문 ID 누락과 revision 불일치는 각각
오류로 처리했다. `EXPLAIN`에서 ASCII 희소 앵커의 GIN bitmap index scan을
확인했다. 서비스 규모에서의 처리량이나 PostgreSQL 제품 어댑터는 이 실험의 대상에
포함하지 않았다.

- [PostgreSQL 17 pg_trgm](https://www.postgresql.org/docs/17/pgtrgm.html)
