use std::error::Error;
use std::ops::ControlFlow;
use std::sync::Barrier;
use std::time::Instant;

use kfind::expert::EngineExt;
use kfind::{BoundaryPolicy, CompileOptions, Engine, NormalizationMode};
use kfind_sqlite::{IndexedStore, SearchMode};
use rusqlite::{Connection, OpenFlags};
use serde_json::json;

#[path = "compare/workload.rs"]
mod workload;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: managed_measure NEW_DB_PATH")?;
    std::fs::File::create_new(&path)?;
    let mut db = Connection::open(&path)?;
    IndexedStore::create(&mut db)?;
    let inputs = workload::documents(4_096, 4);
    assert_eq!(inputs.iter().map(String::len).sum::<usize>(), 584_113);
    let started = Instant::now();
    let transaction = db.transaction()?;
    let store = IndexedStore::open(&transaction)?;
    for (id, body) in (1..).zip(inputs) {
        store.upsert(id, &body)?;
    }
    transaction.commit()?;
    let build = started.elapsed().as_secs_f64();
    let store = IndexedStore::open(&db)?;
    let engine = Engine::new()?;
    let options = CompileOptions {
        boundary: BoundaryPolicy::Any,
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    for query in [
        "j:이",
        "lit:걸었",
        "lit:검색인수검증",
        "v:걷다",
        "(n:길 | n:사과) v:걷다",
        "이다",
    ] {
        let matcher = engine.compile_morphology(query, &options)?;
        let mut expected = Vec::new();
        store.search(&matcher, SearchMode::Scan, |document| {
            expected.push(document);
            ControlFlow::Continue(())
        })?;
        for iteration in 0..9 {
            for (mode, name) in [(SearchMode::Indexed, "indexed"), (SearchMode::Scan, "scan")] {
                let started = Instant::now();
                let mut found = Vec::new();
                let status = store.search(&matcher, mode, |document| {
                    found.push(document);
                    ControlFlow::Continue(())
                })?;
                let seconds = started.elapsed().as_secs_f64();
                assert!(status.exhausted);
                assert_eq!(found, expected, "{query}");
                println!(
                    "{}",
                    json!({ "query":query, "iteration":iteration, "mode":name, "seconds":seconds })
                );
            }
        }
    }
    let started = Instant::now();
    store.rebuild()?;
    let rebuild = started.elapsed().as_secs_f64();
    store.check_integrity()?;
    println!(
        "{}",
        json!({ "buildSeconds":build, "rebuildSeconds":rebuild })
    );
    concurrent(&path, &engine, &options)?;
    Ok(())
}

fn concurrent(path: &str, engine: &Engine, options: &CompileOptions) -> Result<(), Box<dyn Error>> {
    const WORKERS: usize = 4;
    const SEARCHES_PER_WORKER: usize = 8;
    let matcher = engine.compile_morphology("v:걷다", options)?;
    let mut expected_hits = None;
    for (mode, name) in [(SearchMode::Scan, "scan"), (SearchMode::Indexed, "indexed")] {
        let ready = Barrier::new(WORKERS + 1);
        let go = Barrier::new(WORKERS + 1);
        let sessions = (0..WORKERS)
            .map(|_| Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let (elapsed, hits) = std::thread::scope(|scope| {
            let workers = sessions
                .into_iter()
                .map(|reader| {
                    let ready = &ready;
                    let go = &go;
                    let matcher = &matcher;
                    scope.spawn(move || {
                        let store = IndexedStore::open(&reader);
                        ready.wait();
                        go.wait();
                        let store = store?;
                        let mut hits = 0;
                        for _ in 0..SEARCHES_PER_WORKER {
                            let status = store.search(matcher, mode, |document| {
                                hits += document.matches.len();
                                ControlFlow::Continue(())
                            })?;
                            assert!(status.exhausted);
                        }
                        Ok::<usize, rusqlite::Error>(hits)
                    })
                })
                .collect::<Vec<_>>();
            ready.wait();
            let started = Instant::now();
            go.wait();
            let mut hits = 0;
            for worker in workers {
                hits += worker.join().expect("benchmark worker panicked")?;
            }
            Ok::<_, rusqlite::Error>((started.elapsed(), hits))
        })?;
        assert_eq!(hits, *expected_hits.get_or_insert(hits));
        println!(
            "{}",
            json!({
                "mode": name, "workers": WORKERS, "queries": WORKERS * SEARCHES_PER_WORKER,
                "wallSeconds": elapsed.as_secs_f64(), "matches": hits,
            })
        );
    }
    Ok(())
}
