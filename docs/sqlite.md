# SQLite 형태 검색

`kfind-sqlite`는 호출자가 소유한 `rusqlite::Connection`에서 SQL 스칼라 함수와
문서 단위 문자열 인덱스를 제공합니다. 저장소의 Rust 예제 또는 Git 소스 의존성으로
사용할 수 있습니다. 인덱스는 SQLite 3.45.3 이상과 FTS5가 필요합니다.
시스템 SQLite에 FTS5가 없으면 `kfind-sqlite`의 `bundled` 기능으로 빌드할 수 있습니다.

## 기존 원문 테이블 검색

```rust
use kfind::{BoundaryPolicy, CompileOptions, ResourceBundle};
use kfind_sqlite::register_functions;

register_functions(
    &connection,
    ResourceBundle::default(),
    CompileOptions {
        boundary: BoundaryPolicy::Any,
        ..CompileOptions::default()
    },
)?;
```

```sql
SELECT id FROM documents WHERE kfind_match(body, :query);
SELECT id, kfind_matches(body, :query) FROM documents;
```

바인딩한 질의는 가능한 동안 SQLite auxdata의 컴파일 결과를 재사용합니다. TEXT
인자 중 하나가 NULL이면 NULL을 반환합니다. 빈 원문은 일치가 없으며, 잘못된 질의와
UTF-8·타입 오류는 SQL 오류입니다. `kfind_match`는 boolean을 반환하고 관측한 구조
검증 불완전 상태를 오류로 보고합니다. `kfind_matches`는 JSON 원문 byte offset,
route, provenance와 `structuralVerificationIncomplete`를 반환합니다.

## 참조 인덱스 생성 및 검색

```rust
use std::ops::ControlFlow;

use kfind::{CompileOptions, Engine};
use kfind_sqlite::{IndexedStore, SearchMode};
use rusqlite::Connection;

let mut db = Connection::open("search.db")?;
IndexedStore::create(&mut db)?;
let tx = db.transaction()?;
let store = IndexedStore::open(&tx)?;
store.upsert(1, "길을 걸었다.")?;
store.upsert(2, "길을 고쳤다.")?;
tx.commit()?;

let store = IndexedStore::open(&db)?;
let matcher = Engine::new()?.compile("v:걷다", &CompileOptions::default())?;
let status = store.search(&matcher, SearchMode::Indexed, |document| {
    println!("{} {:?}", document.id, document.matches);
    ControlFlow::Continue(())
})?;
```

`create`는 main schema에 관리 테이블을 설치하는 최초 작업입니다. 기존 DB의 원문은
호출자가 읽어 `upsert`로 backfill합니다. 묶음은 하나의 transaction에 넣을 수
있습니다. 이후 재개방에는 `open`을 사용합니다. `upsert`와 `delete`는 원문 및
posting을 함께 수정하며, rollback은 둘 다 되돌립니다. 쓰기 연결은 각각
`IndexedStore::open`으로 gram 함수를 등록하고 관리 테이블은 스토어 API로 수정합니다.
`check_integrity`는 posting과 원문의 일관성을 검사하고 `rebuild`는 현재 원문에서
인덱스를 다시 생성합니다. 포맷 불일치와 필수 schema 누락은 `open`에서 오류로 보고합니다.

원문이 UTF-8로 표현하는 1–3 Unicode scalar 부분 문자열을 중복 제거해 ASCII
term으로 저장합니다. 사전과 형태 규칙을 사용하지 않습니다. `Indexed`는 앵커의
gram 조건을 SQLite로 실행하며 전체 후보로 완화된 계획에는 원문 스캔을 사용합니다.
`Scan`은 인덱스를 경유하지 않고 모든 원문을 검증합니다.

결과는 문서 ID 오름차순으로 전달합니다. 방문 함수에서 `Break`를 반환하면
`SearchStatus.exhausted`는 `false`입니다. 이어서 검색할 때 마지막으로 받은 ID를
`SearchOptions.after_id`에 전달합니다. 페이지가 같은 원문을 보도록 하려면 읽기
transaction 안에서 실행합니다. 문서당 일치 수 상한이나 SQLite 중단에 도달하면
오류가 반환되며 이미 전달된 결과는 부분 결과입니다.
같은 snapshot의 검색을 유지하려면 방문 함수에서 검색 연결에 쓰기를 실행하지 않습니다.

- [외부 인덱스 조회 계약](retrieval.md)
