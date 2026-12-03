use std::error::Error;
use std::fs;
use std::ops::ControlFlow;
use std::sync::Barrier;
use std::time::{Duration, Instant};

use kfind::expert::{EngineExt, MorphologyMatcher as Matcher};
use kfind::{CandidateExpr, CompileOptions, Engine, ResourceBundle, SearchDiagnostics};
use kfind_sqlite::{SearchMode, SourceIndex, verify_rows};
use rusqlite::{Connection, OpenFlags, params_from_iter, types::Value};
use serde_json::json;

// Terms from the Korean Kubernetes documentation, including phrase and Latin text.
const QUERIES: &[&str] = &[
    "쿠버네티스",
    "컨테이너 이미지",
    "사용하다",
    "만들다",
    "리소스 관리",
    "권한 확인하다",
    "API 서버",
    "프로비저닝",
];

type MatchedDocuments = Vec<(i64, Vec<kfind::RoutedMatch>)>;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [path, full_pos, predicates, component, repeats, workers @ ..] = args.as_slice() else {
        return Err("usage: smart_scale DB FULL_POS ENRICHED COMPONENT REPEATS [WORKERS]".into());
    };
    let started = Instant::now();
    let full_pos = fs::read(full_pos)?;
    let predicates = fs::read_to_string(predicates)?;
    let component = fs::read(component)?;
    let read = started.elapsed();
    let started = Instant::now();
    let engine = Engine::with_resources(ResourceBundle {
        full_pos: Some(&full_pos),
        enriched_predicates: Some(&predicates),
        component: Some(component),
    })?;
    println!(
        "{}",
        json!({"resourceReadMs": ms(read), "initializationMs": ms(started.elapsed())})
    );
    let repeats = repeats.parse::<usize>()?;
    if let [workers] = workers {
        return concurrent(path, &engine, repeats, workers.parse()?);
    }
    let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let snapshot = db.transaction()?;
    let index = SourceIndex::open(&snapshot, "scale")?;
    let total: i64 = snapshot.query_row("SELECT count(*) FROM documents", [], |r| r.get(0))?;
    for repeat in 0..repeats {
        for &query in QUERIES {
            let start = Instant::now();
            let matcher = engine.compile_morphology(query, &CompileOptions::default())?;
            let compile = start.elapsed();
            let start = Instant::now();
            let plan = matcher.candidate_plan();
            let plan_time = start.elapsed();
            let anchors = plan
                .nodes()
                .iter()
                .filter(|node| matches!(node, CandidateExpr::Contains(_)))
                .count();
            let start = Instant::now();
            let candidates = index.candidate_ids(&plan)?;
            let backend = start.elapsed();
            let restriction = candidates
                .as_ref()
                .map_or_else(String::new, |ids| format!("WHERE id IN ({})", ids.sql()));
            let values = candidates.as_ref().map_or(&[][..], |ids| ids.parameters());
            let mut results = Vec::new();
            for (mode, restriction, bindings) in [
                ("indexed", restriction.as_str(), values),
                ("scan", "", &[][..]),
            ] {
                let start = Instant::now();
                let (hits, stats) = search(&snapshot, &matcher, restriction, bindings)?;
                println!(
                    "{}",
                    json!({
                        "query": query, "repeat": repeat, "rows": total, "mode": mode,
                        "compileMs": ms(compile), "candidatePlanMs": ms(plan_time),
                        "nodes": plan.nodes().len(), "containsNodes": anchors,
                        "backendPlanMs": if mode == "indexed" {ms(backend)} else {0.0},
                        "candidates": stats.candidates, "originalBytes": stats.bytes,
                        "prepareMs": ms(stats.prepare), "nextRowMs": ms(stats.next),
                        "readColumnMs": ms(stats.read_column), "verifyMs": ms(stats.verify),
                    "collectMs": ms(stats.collect), "searchMs": ms(start.elapsed()),
                    "totalMs": ms(start.elapsed() + compile + plan_time
                        + if mode == "indexed" {backend} else {Duration::ZERO}),
                        "documentsMatched": hits.len(),
                        "incompleteDocuments": stats.incomplete,
                    })
                );
                results.push(hits);
            }
            assert_eq!(
                results[0], results[1],
                "different verified results for {query}"
            );
        }
    }
    Ok(())
}

fn concurrent(
    path: &str,
    engine: &Engine,
    repeats: usize,
    workers: usize,
) -> Result<(), Box<dyn Error>> {
    if workers == 0 {
        return Err("workers must be positive".into());
    }
    let matchers = QUERIES
        .iter()
        .map(|query| engine.compile_morphology(query, &CompileOptions::default()))
        .collect::<Result<Vec<_>, _>>()?;
    for mode in [SearchMode::Indexed, SearchMode::Scan] {
        let start = Barrier::new(workers + 1);
        let elapsed = std::thread::scope(|scope| -> rusqlite::Result<Duration> {
            let handles = (0..workers)
                .map(|offset| {
                    let start = &start;
                    let matchers = &matchers;
                    scope.spawn(move || {
                        start.wait();
                        let connection =
                            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                        let index = SourceIndex::open(&connection, "scale")?;
                        for i in 0..repeats * matchers.len() {
                            let matcher = &matchers[(offset + i) % matchers.len()];
                            let candidates = if mode == SearchMode::Indexed {
                                index.candidate_ids(&matcher.candidate_plan())?
                            } else {
                                None
                            };
                            let restriction = candidates.as_ref().map_or_else(String::new, |ids| {
                                format!("WHERE id IN ({})", ids.sql())
                            });
                            let mut statement = connection.prepare(&format!(
                                "SELECT id, body FROM documents {restriction} ORDER BY id"
                            ))?;
                            let bindings =
                                candidates.as_ref().map_or(&[][..], |ids| ids.parameters());
                            let mut rows = statement.query(params_from_iter(bindings))?;
                            verify_rows(&mut rows, matcher, None, |_| ControlFlow::Continue(()))?;
                        }
                        Ok::<(), rusqlite::Error>(())
                    })
                })
                .collect::<Vec<_>>();
            let started = Instant::now();
            start.wait();
            for handle in handles {
                handle.join().expect("benchmark worker panicked")?;
            }
            Ok(started.elapsed())
        })?;
        println!(
            "{}",
            json!({
                "mode": format!("{mode:?}"), "workers": workers,
                "queries": workers * repeats * matchers.len(), "elapsedMs": ms(elapsed),
                "queriesPerSecond": (workers * repeats * matchers.len()) as f64 / elapsed.as_secs_f64(),
            })
        );
    }
    Ok(())
}

#[derive(Default)]
struct Stats {
    candidates: usize,
    bytes: usize,
    incomplete: usize,
    prepare: Duration,
    next: Duration,
    read_column: Duration,
    verify: Duration,
    collect: Duration,
}

fn search(
    db: &Connection,
    matcher: &Matcher,
    restriction: &str,
    bindings: &[Value],
) -> Result<(MatchedDocuments, Stats), Box<dyn Error>> {
    let start = Instant::now();
    let mut statement = db.prepare(&format!(
        "SELECT id, body FROM documents {restriction} ORDER BY id"
    ))?;
    let mut rows = statement.query(params_from_iter(bindings))?;
    let mut stats = Stats {
        prepare: start.elapsed(),
        ..Stats::default()
    };
    let mut hits = Vec::new();
    loop {
        let start = Instant::now();
        let row = rows.next()?;
        stats.next += start.elapsed();
        let Some(row) = row else { break };
        let start = Instant::now();
        let id = row.get(0)?;
        let body = row.get_ref(1)?.as_str()?;
        stats.candidates += 1;
        stats.bytes += body.len();
        stats.read_column += start.elapsed();
        let start = Instant::now();
        let diagnostics = SearchDiagnostics::default();
        let matches = matcher.find_all_with_routes_with_diagnostics(body.as_bytes(), &diagnostics);
        stats.verify += start.elapsed();
        let start = Instant::now();
        stats.incomplete += usize::from(diagnostics.structural_verification_incomplete());
        if !matches.is_empty() {
            hits.push((id, matches));
        }
        stats.collect += start.elapsed();
    }
    Ok((hits, stats))
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}
