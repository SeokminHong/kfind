use std::ops::ControlFlow;

use kfind::expert::{EngineExt, MorphologyMatcher as Matcher};
use kfind::{BoundaryPolicy, CompileOptions, Engine, NormalizationMode};
use kfind_sqlite::{IndexedStore, SearchMode, SearchOptions, VerifiedDocument};
use rusqlite::Connection;
use rusqlite::limits::Limit;

fn collect(store: &IndexedStore<'_>, matcher: &Matcher, mode: SearchMode) -> Vec<VerifiedDocument> {
    let mut found = Vec::new();
    let result = store
        .search(matcher, mode, |document| {
            found.push(document);
            ControlFlow::Continue(())
        })
        .unwrap();
    assert!(result.exhausted);
    found
}

fn options() -> CompileOptions {
    CompileOptions {
        boundary: BoundaryPolicy::Any,
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    }
}

#[test]
fn indexed_results_match_the_original_bytes_under_all_fallbacks() {
    let mut db = Connection::open_in_memory().unwrap();
    let docs = [
        (1, "🦀 사과를 먹었다."),
        (2, "배를 먹고 길을 걸었다."),
        (3, "사과를 먹었다."),
        (4, "사과\n먹었다."),
        (5, "표시 %_\" 다음\0까\0지."),
        (6, "🦀𐐷é é ￿"),
        (7, "길을 걷고 사과를 먼저 먹자."),
        (8, ""),
    ];
    {
        let store = IndexedStore::create(&mut db).unwrap();
        for (id, body) in docs {
            store.upsert(id, body).unwrap();
        }
        store.check_integrity().unwrap();
    }
    let store = IndexedStore::open(&db).unwrap();
    let engine = Engine::new().unwrap();
    for normalization in [
        NormalizationMode::None,
        NormalizationMode::Nfc,
        NormalizationMode::Canonical,
    ] {
        for query in [
            "(n:사과 | n:배) v:먹다",
            "lit:까",
            "lit:𐐷é",
            "lit:￿",
            "lit:\"%_\"",
            "lit:\"\0까\0\"",
            "v:걷다",
            "j:이",
        ] {
            let matcher = engine
                .compile_morphology(
                    query,
                    &CompileOptions {
                        normalization,
                        ..options()
                    },
                )
                .unwrap();
            let original = docs
                .iter()
                .filter_map(|(id, body)| {
                    let matches = matcher.find_all_with_routes(body.as_bytes());
                    (!matches.is_empty()).then_some(VerifiedDocument { id: *id, matches })
                })
                .collect::<Vec<_>>();
            assert_eq!(
                collect(&store, &matcher, SearchMode::Scan),
                original,
                "{query}"
            );
            assert_eq!(
                collect(&store, &matcher, SearchMode::Indexed),
                original,
                "{query}"
            );
        }
    }

    let matcher = engine
        .compile_morphology("lit:사과 | lit:배", &options())
        .unwrap();
    let expected = collect(&store, &matcher, SearchMode::Scan);
    for limit in [
        Limit::SQLITE_LIMIT_COMPOUND_SELECT,
        Limit::SQLITE_LIMIT_VARIABLE_NUMBER,
    ] {
        let old = db.set_limit(limit, 1).unwrap();
        assert_eq!(collect(&store, &matcher, SearchMode::Indexed), expected);
        db.set_limit(limit, old).unwrap();
    }
    let result = store
        .search(&matcher, SearchMode::Indexed, |_| ControlFlow::Break(()))
        .unwrap();
    assert!(!result.exhausted);
}

#[test]
fn backfill_updates_deletes_rollback_and_reopens_one_consistent_index() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("documents.db");
    let matcher = Engine::new()
        .unwrap()
        .compile_morphology("lit:원문", &options())
        .unwrap();
    let ids = |store: &IndexedStore<'_>| {
        collect(store, &matcher, SearchMode::Indexed)
            .into_iter()
            .map(|row| row.id)
            .collect::<Vec<_>>()
    };
    {
        let mut db = Connection::open(&path).unwrap();
        IndexedStore::create(&mut db).unwrap();
        let transaction = db.transaction().unwrap();
        let store = IndexedStore::open(&transaction).unwrap();
        for (id, text) in [(1, "원문 첫째"), (2, "원문 둘째"), (3, "다른 문서")] {
            store.upsert(id, text).unwrap();
        }
        transaction.commit().unwrap();
        let transaction = db.transaction().unwrap();
        let store = IndexedStore::open(&transaction).unwrap();
        assert!(store.delete(1).unwrap());
        store.upsert(2, "대체 문장").unwrap();
        store.upsert(3, "원문 셋째").unwrap();
        assert_eq!(ids(&store), [3]);
        transaction.rollback().unwrap();
        let store = IndexedStore::open(&db).unwrap();
        assert_eq!(ids(&store), [1, 2]);
        store.upsert(3, "원문 수정").unwrap();
        assert!(store.delete(1).unwrap());
        assert!(!store.delete(1).unwrap());
        store.check_integrity().unwrap();
    }
    let db = Connection::open(&path).unwrap();
    let store = IndexedStore::open(&db).unwrap();
    assert_eq!(ids(&store), [2, 3]);
    store.rebuild().unwrap();
    assert_eq!(ids(&store), [2, 3]);
    store.check_integrity().unwrap();
}

#[test]
fn corrupt_snapshot_and_unknown_format_are_reported() {
    let mut db = Connection::open_in_memory().unwrap();
    IndexedStore::create(&mut db).unwrap();
    let store = IndexedStore::open(&db).unwrap();
    store.upsert(1, "원문").unwrap();
    // Insert a posting without an original document to simulate a corrupt index.
    db.execute(
        "INSERT INTO kfind_grams(rowid, tokens) VALUES(99, kfind_gram_terms('원문'))",
        [],
    )
    .unwrap();
    assert!(store.check_integrity().is_err());
    let matcher = Engine::new()
        .unwrap()
        .compile_morphology("lit:원문", &options())
        .unwrap();
    assert!(
        store
            .search(&matcher, SearchMode::Indexed, |_| ControlFlow::Continue(()))
            .is_err()
    );
    store.rebuild().unwrap();
    store.check_integrity().unwrap();
    db.execute("UPDATE kfind_index_format SET version=999", [])
        .unwrap();
    assert!(
        matches!(IndexedStore::open(&db), Err(error) if error.to_string().contains("index format"))
    );
}

#[test]
fn verified_pages_limits_and_interruptions_are_explicit() {
    let mut db = Connection::open_in_memory().unwrap();
    IndexedStore::create(&mut db).unwrap();
    let transaction = db.transaction().unwrap();
    let store = IndexedStore::open(&transaction).unwrap();
    for (id, body) in [(2, "원문밖"), (3, "원문"), (4, "원문 원문"), (5, "원문")] {
        store.upsert(id, body).unwrap();
    }
    let options = CompileOptions {
        boundary: BoundaryPolicy::Token,
        ..options()
    };
    let matcher = Engine::new()
        .unwrap()
        .compile_morphology("lit:원문", &options)
        .unwrap();
    let mut seen = Vec::new();
    let first = store
        .search(&matcher, SearchMode::Indexed, |match_doc| {
            seen.push(match_doc.id);
            ControlFlow::Break(())
        })
        .unwrap();
    assert!(!first.exhausted);
    assert_eq!(seen, [3]);
    let next = store
        .search(
            &matcher,
            SearchOptions {
                after_id: seen.last().copied(),
                ..SearchOptions::default()
            },
            |match_doc| {
                seen.push(match_doc.id);
                ControlFlow::Continue(())
            },
        )
        .unwrap();
    assert!(next.exhausted);
    assert_eq!(seen, [3, 4, 5]);
    let error = store
        .search(
            &matcher,
            SearchOptions {
                max_matches_per_document: Some(1),
                ..SearchOptions::default()
            },
            |_| ControlFlow::Continue(()),
        )
        .unwrap_err();
    assert!(error.to_string().contains("match count exceeds limit 1"));
    let interrupt = transaction.get_interrupt_handle();
    let error = store
        .search(&matcher, SearchMode::Indexed, |_| {
            interrupt.interrupt();
            ControlFlow::Continue(())
        })
        .unwrap_err();
    assert_eq!(
        error.sqlite_error_code(),
        Some(rusqlite::ErrorCode::OperationInterrupted)
    );
}
