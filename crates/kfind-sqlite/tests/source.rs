use std::ops::ControlFlow;

use kfind::expert::{EngineExt, MorphologyMatcher as Matcher};
use kfind::{BoundaryPolicy, CompileOptions, Engine, NormalizationMode};
use kfind_sqlite::{
    SourceIndex, SourceIndexSpec, VerifiedDocument, register_source_index_writer, verify_rows,
};
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

const BODY: SourceIndexSpec<'_> = SourceIndexSpec {
    name: "검색 \"본문\"",
    table: "docs\"quoted",
    id: "key",
    text: "body",
};

fn fixture(db: &Connection) {
    db.execute_batch(r#"
        PRAGMA recursive_triggers=ON;
        CREATE TABLE "docs""quoted"(
            "key" INTEGER PRIMARY KEY, token TEXT UNIQUE, tenant INTEGER, title TEXT, body TEXT COLLATE NOCASE
        );
        CREATE TABLE grants(tenant INTEGER PRIMARY KEY);
        INSERT INTO grants VALUES(10);
        INSERT INTO "docs""quoted" VALUES
            (1,'a',10,'먹었다','사과'),
            (2,'b',20,'사과','사과 먹었다'),
            (3,'c',10,'배','😀 배를 먹었다'),
            (4,'d',10,'사과 먹었다',NULL),
            (5,'e',10,'','앞' || char(0) || '뒤'),
            (6,'f',10,'','사과를 먹었다'),
            (7,'g',10,'','');
    "#).unwrap();
}

fn run(
    db: &Connection,
    matcher: &Matcher,
    index: Option<&SourceIndex<'_>>,
    field: &str,
    tenant: i64,
) -> Vec<VerifiedDocument> {
    let filter = index.and_then(|index| index.candidate_ids(&matcher.candidate_plan()).unwrap());
    let mut bindings = filter
        .as_ref()
        .map_or_else(Vec::new, |filter| filter.parameters().to_vec());
    let restriction = filter.as_ref().map_or_else(String::new, |filter| {
        format!(" AND d.key IN ({})", filter.sql())
    });
    bindings.push(Value::Integer(tenant));
    let sql = format!(
        "SELECT d.key,d.{field} FROM main.\"docs\"\"quoted\" AS d
         JOIN grants AS g ON g.tenant=d.tenant WHERE d.tenant=?{n}{restriction} ORDER BY d.key",
        n = bindings.len()
    );
    let mut stmt = db.prepare(&sql).unwrap();
    let mut rows = stmt.query(params_from_iter(bindings)).unwrap();
    let mut output = Vec::new();
    let status = verify_rows(&mut rows, matcher, None, |item| {
        output.push(item);
        ControlFlow::Continue(())
    })
    .unwrap();
    assert!(status.exhausted);
    output
}

#[test]
fn existing_rows_fields_and_scope_share_the_matcher_contract() {
    let mut db = Connection::open_in_memory().unwrap();
    fixture(&db);
    SourceIndex::create(&mut db, BODY)
        .unwrap()
        .check_integrity()
        .unwrap();
    let title_spec = SourceIndexSpec {
        name: "title",
        text: "title",
        ..BODY
    };
    SourceIndex::create(&mut db, title_spec)
        .unwrap()
        .check_integrity()
        .unwrap();
    let body = SourceIndex::open(&db, BODY.name).unwrap();
    let title = SourceIndex::open(&db, title_spec.name).unwrap();
    let options = CompileOptions {
        boundary: BoundaryPolicy::Any,
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let engine = Engine::new().unwrap();
    for query in ["(n:사과 | n:배) v:먹다", "lit:\"앞\0뒤\"", "j:를", "이다"] {
        let matcher = engine.compile_morphology(query, &options).unwrap();
        for (field, index) in [("body", &body), ("title", &title)] {
            assert_eq!(
                run(&db, &matcher, Some(index), field, 10),
                run(&db, &matcher, None, field, 10)
            );
            assert!(run(&db, &matcher, Some(index), field, 20).is_empty());
        }
    }
    let matcher = engine
        .compile_morphology("(n:사과 | n:배) v:먹다", &options)
        .unwrap();
    let filter = body
        .candidate_ids(&matcher.candidate_plan())
        .unwrap()
        .unwrap();
    assert_eq!(filter.parameters().len(), 1);
    assert_eq!(
        run(&db, &matcher, Some(&body), "body", 10)
            .iter()
            .map(|row| row.id)
            .collect::<Vec<_>>(),
        [3, 6]
    );
    assert_eq!(
        run(&db, &matcher, Some(&title), "title", 10)
            .iter()
            .map(|row| row.id)
            .collect::<Vec<_>>(),
        [4]
    );
    SourceIndex::drop_index(&mut db, BODY.name).unwrap();
    assert!(SourceIndex::open(&db, BODY.name).is_err());
    SourceIndex::open(&db, title_spec.name)
        .unwrap()
        .check_integrity()
        .unwrap();
    assert_eq!(
        db.query_row(r#"SELECT count(*) FROM "docs""quoted""#, [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        7
    );
}

#[test]
fn writers_replace_update_rowid_and_roll_back_with_the_index() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("source.db");
    let mut reader = Connection::open(&path).unwrap();
    fixture(&reader);
    reader.pragma_update(None, "journal_mode", "WAL").unwrap();
    SourceIndex::create(&mut reader, BODY).unwrap();
    let mut writer = Connection::open(&path).unwrap();
    assert!(register_source_index_writer(&writer).is_err());
    writer
        .pragma_update(None, "recursive_triggers", true)
        .unwrap();
    register_source_index_writer(&writer).unwrap();
    let tx = reader.transaction().unwrap();
    let index = SourceIndex::open(&tx, BODY.name).unwrap();
    let matcher = Engine::new()
        .unwrap()
        .compile_morphology("lit:사과", &CompileOptions::default())
        .unwrap();
    let old = run(&tx, &matcher, Some(&index), "body", 10);
    assert_eq!(old.len(), 1);
    writer
        .execute_batch(
            r#"
        INSERT OR REPLACE INTO "docs""quoted" VALUES(10,'a',10,'','배');
        UPDATE "docs""quoted" SET rowid=11,body='사과' WHERE "key"=3;
        DELETE FROM "docs""quoted" WHERE "key"=5;
    "#,
        )
        .unwrap();
    assert_eq!(run(&tx, &matcher, Some(&index), "body", 10), old);
    tx.commit().unwrap();
    let index = SourceIndex::open(&reader, BODY.name).unwrap();
    assert_eq!(run(&reader, &matcher, Some(&index), "body", 10)[0].id, 11);
    let tx = writer.transaction().unwrap();
    tx.execute(
        r#"UPDATE "docs""quoted" SET body='교체' WHERE "key"=11"#,
        [],
    )
    .unwrap();
    assert!(
        tx.execute(
            r#"UPDATE "docs""quoted" SET body=CAST(x'ff' AS TEXT) WHERE "key"=11"#,
            []
        )
        .is_err()
    );
    tx.rollback().unwrap();
    writer
        .pragma_update(None, "recursive_triggers", false)
        .unwrap();
    let error = writer
        .execute(
            r#"INSERT OR REPLACE INTO "docs""quoted" VALUES(12,'c',10,'','교체')"#,
            [],
        )
        .unwrap_err();
    assert!(error.to_string().contains("recursive_triggers"));
    index.check_integrity().unwrap();
    index.rebuild().unwrap();
    assert_eq!(run(&reader, &matcher, Some(&index), "body", 10)[0].id, 11);
}

#[test]
fn nested_set_conditions_and_sql_limits_preserve_scoped_results() {
    let mut db = Connection::open_in_memory().unwrap();
    fixture(&db);
    SourceIndex::create(&mut db, BODY).unwrap();
    let index = SourceIndex::open(&db, BODY.name).unwrap();
    let engine = Engine::new().unwrap();
    let options = CompileOptions {
        boundary: BoundaryPolicy::Any,
        ..CompileOptions::default()
    };
    let matcher = engine
        .compile_morphology("(lit:사과 lit:먹었다 | lit:배) lit:먹었다", &options)
        .unwrap();
    let expected = run(&db, &matcher, None, "body", 10);
    let lowered = index
        .candidate_ids(&matcher.candidate_plan())
        .unwrap()
        .unwrap();
    assert!(lowered.sql().starts_with("WITH "));
    assert_eq!(run(&db, &matcher, Some(&index), "body", 10), expected);

    let old = db
        .set_limit(rusqlite::limits::Limit::SQLITE_LIMIT_SQL_LENGTH, 220)
        .unwrap();
    assert!(
        index
            .candidate_ids(&matcher.candidate_plan())
            .unwrap()
            .is_none()
    );
    assert_eq!(run(&db, &matcher, Some(&index), "body", 10), expected);
    db.set_limit(rusqlite::limits::Limit::SQLITE_LIMIT_SQL_LENGTH, old)
        .unwrap();
}

#[test]
fn source_validation_rejects_non_rowid_primary_keys_and_metadata_changes() {
    let mut db = Connection::open_in_memory().unwrap();
    fixture(&db);
    db.execute_batch("CREATE TABLE invalid(id INTEGER PRIMARY KEY DESC, body TEXT);")
        .unwrap();
    assert!(
        SourceIndex::create(
            &mut db,
            SourceIndexSpec {
                table: "invalid",
                id: "id",
                ..BODY
            }
        )
        .is_err()
    );
    let spec = SourceIndexSpec { name: "x", ..BODY };
    SourceIndex::create(&mut db, spec).unwrap();
    let index = SourceIndex::open(&db, spec.name).unwrap();
    db.execute("INSERT INTO kfind_source_78_fts(rowid,tokens) VALUES(99,kfind_gram_terms('원문 없는 posting'))", []).unwrap();
    assert!(index.check_integrity().is_err());
    index.rebuild().unwrap();
    index.check_integrity().unwrap();
    db.execute("UPDATE kfind_source_78_meta SET version=0", [])
        .unwrap();
    assert!(
        matches!(SourceIndex::open(&db,"x"), Err(error) if error.to_string().contains("format"))
    );
    assert!(SourceIndex::drop_index(&mut db, "x").is_err());
}
