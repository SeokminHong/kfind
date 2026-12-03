use std::error::Error;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead};
use std::path::Path;
use std::time::{Duration, Instant};

use kfind::expert::{EngineExt, MorphologyMatcher as Matcher};
use kfind::{BoundaryPolicy, CompileOptions, Engine, NormalizationMode};
use kfind_sqlite::{SourceIndex, SourceIndexSpec, VerifiedDocument, verify_rows};
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags, params, params_from_iter};
use serde_json::json;

#[path = "scale/strategies.rs"]
mod strategies;

const NAME: &str = "scale";
const FTS: &str = "kfind_source_7363616c65_fts";
const SOURCE: SourceIndexSpec<'_> = SourceIndexSpec {
    name: NAME,
    table: "documents",
    id: "id",
    text: "body",
};
const QUERIES: [&str; 6] = [
    "lit:kfind-rare-probe",
    "lit:쿠버네티스",
    "lit:다",
    "v:하다",
    "(lit:쿠버네티스 | lit:컨테이너) v:사용하다",
    "lit:API",
];

fn main() -> Result<(), Box<dyn Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [command, path] if command == "build" => build(path)?,
        [command, path, repeats, scope] if command == "read" => {
            read(path, repeats.parse()?, scope.parse()?)?
        }
        [command, path, workers, rounds] if command == "parallel" => {
            parallel(path, workers.parse()?, rounds.parse()?)?
        }
        _ => {
            return Err(
                "usage: scale build PATH | read PATH REPEATS SCOPE | parallel PATH WORKERS ROUNDS"
                    .into(),
            );
        }
    }
    Ok(())
}

fn build(path: &str) -> Result<(), Box<dyn Error>> {
    std::fs::File::create_new(path)?;
    let mut db = Connection::open(path)?;
    db.execute_batch("PRAGMA recursive_triggers=ON; CREATE TABLE documents(id INTEGER PRIMARY KEY, tenant INTEGER, body TEXT); CREATE INDEX tenant_index ON documents(tenant,id);")?;
    let mut count = 0;
    let mut bytes = 0;
    let start = Instant::now();
    let transaction = db.transaction()?;
    {
        let mut insert = transaction.prepare("INSERT INTO documents(tenant,body) VALUES(?1,?2)")?;
        for line in io::stdin().lock().lines() {
            let text: String = serde_json::from_str(&line?)?;
            count += 1;
            bytes += text.len();
            insert.execute(params![count % 32, text])?;
        }
    }
    transaction.commit()?;
    let load = ms(start.elapsed());
    let before = std::fs::metadata(path)?.len();
    let start = Instant::now();
    let index = SourceIndex::create(&mut db, SOURCE)?;
    let build = ms(start.elapsed());
    let after = std::fs::metadata(path)?.len();
    let start = Instant::now();
    index.rebuild()?;
    let rebuild = ms(start.elapsed());
    let start = Instant::now();
    db.execute(
        "INSERT INTO documents VALUES(-1,0,'갱신 비용 측정 문장')",
        [],
    )?;
    let insert = ms(start.elapsed());
    let start = Instant::now();
    db.execute("UPDATE documents SET body='수정된 원문' WHERE id=-1", [])?;
    let update = ms(start.elapsed());
    let start = Instant::now();
    db.execute("DELETE FROM documents WHERE id=-1", [])?;
    let delete = ms(start.elapsed());
    println!(
        "{}",
        json!({
            "rows": count, "originalBytes": bytes, "loadMs": load, "buildMs": build, "rebuildMs": rebuild,
            "dbBytes": after, "indexAdditionalBytes": after-before, "insertMs":insert, "updateMs":update, "deleteMs":delete
        })
    );
    Ok(())
}

fn connect(path: &str) -> rusqlite::Result<Connection> {
    let db = Connection::open_with_flags(Path::new(path), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    if std::env::var_os("KFIND_SCALE_TEMP_MEMORY").is_some() {
        db.pragma_update(None, "temp_store", "MEMORY")?;
    }
    Ok(db)
}

fn read(path: &str, repeats: usize, scope: i64) -> Result<(), Box<dyn Error>> {
    let db = connect(path)?;
    let index = SourceIndex::open(&db, NAME)?;
    db.execute_batch(&format!(
        "CREATE VIRTUAL TABLE temp.bench_vocab USING fts5vocab(main, {FTS}, row)"
    ))?;
    let engine = Engine::new()?;
    let selected_query = std::env::var("KFIND_SCALE_QUERY").ok();
    for query in QUERIES.into_iter().filter(|query| {
        selected_query
            .as_deref()
            .is_none_or(|selected| selected == *query)
    }) {
        let matcher = engine.compile_morphology(query, &options())?;
        let mut reference = None;
        for round in 0..repeats {
            let modes = [
                "scan", "adapter", "boolean", "all", "ends", "rare", "rare2", "factor",
            ];
            for offset in 0..modes.len() {
                let mode = modes[(offset + round) % modes.len()];
                let started = Instant::now();
                let plan = (mode != "scan").then(|| matcher.candidate_plan());
                let candidate_ms = if plan.is_some() {
                    ms(started.elapsed())
                } else {
                    0.0
                };
                let started = Instant::now();
                let restriction = if let Some(plan) = &plan {
                    if mode == "adapter" {
                        index.candidate_ids(plan)?.map(|candidate| {
                            (candidate.sql().to_owned(), candidate.parameters().to_vec())
                        })
                    } else {
                        strategies::expression(&db, plan, mode)?.map(|expression| {
                            (
                                format!("SELECT rowid FROM main.{FTS}(?1)"),
                                vec![Value::Text(expression)],
                            )
                        })
                    }
                } else {
                    None
                };
                let backend_ms = ms(started.elapsed());
                let result = execute(&db, &matcher, restriction.clone(), scope)?;
                let probe = if std::env::var_os("KFIND_SCALE_PHASE_COSTS").is_some() {
                    Some(probe_sql(&db, &matcher, restriction, scope)?)
                } else {
                    None
                };
                let key = (result.digest, result.matches, result.docs);
                assert_eq!(key, *reference.get_or_insert(key), "{mode}, {query}");
                println!(
                    "{}",
                    json!({
                        "mode":mode, "round":round, "query":query, "scope":scope, "candidateMs":candidate_ms, "backendMs":backend_ms,
                        "prepareMs":result.prepare_ms, "sqlAndMatchMs":result.search_ms, "collectMs":result.collect_ms,
                        "totalMs":candidate_ms+backend_ms+result.prepare_ms+result.search_ms, "documents":result.docs, "matches":result.matches,
                        "sqlBytes":result.sql_bytes, "boundValues":result.parameters, "expressionBytes":result.expression_bytes, "vmSteps":result.vm_steps,
                        "sqlOnly":probe,
                    })
                );
            }
        }
    }
    Ok(())
}

fn probe_sql(
    db: &Connection,
    matcher: &Matcher,
    restriction: Option<(String, Vec<Value>)>,
    scope: i64,
) -> rusqlite::Result<serde_json::Value> {
    let (predicate, mut arguments, ids, fts_ms, ctes) = if let Some((select, values)) = restriction
    {
        let sql = format!("SELECT count(*) FROM ({select})");
        let mut statement = db.prepare(&sql)?;
        let started = Instant::now();
        let count: i64 = statement.query_row(params_from_iter(&values), |row| row.get(0))?;
        let elapsed = ms(started.elapsed());
        let ctes = select.matches(" AS (").count();
        (
            format!(" AND id IN ({select})"),
            values,
            Some(count),
            elapsed,
            ctes,
        )
    } else {
        (String::new(), Vec::new(), None, 0.0, 0)
    };
    arguments.push(Value::Integer(scope));
    let sql = format!(
        "SELECT id,body FROM documents WHERE tenant < ?{}{predicate} ORDER BY id",
        arguments.len()
    );
    let mut statement = db.prepare(&sql)?;
    let started = Instant::now();
    let mut rows = statement.query(params_from_iter(arguments))?;
    let mut count = 0;
    let mut bytes = 0;
    let mut originals = Vec::new();
    while let Some(row) = rows.next()? {
        count += 1;
        let original = row
            .get_ref(1)?
            .as_bytes()
            .map_err(|error| rusqlite::Error::UserFunctionError(Box::new(error)))?;
        bytes += original.len();
        originals.push(original.to_vec());
    }
    let fetch_ms = ms(started.elapsed());
    let diagnostics = kfind::SearchDiagnostics::default();
    let started = Instant::now();
    for original in originals {
        std::hint::black_box(
            matcher.find_all_with_routes_with_diagnostics(&original, &diagnostics),
        );
    }
    let matcher_ms = ms(started.elapsed());
    Ok(
        json!({"ftsMs":fts_ms,"ids":ids,"rows":count,"bytes":bytes,"fetchWithFtsMs":fetch_ms,"matcherMs":matcher_ms,"ctes":ctes}),
    )
}

#[derive(Default)]
struct Sample {
    prepare_ms: f64,
    search_ms: f64,
    collect_ms: f64,
    sql_bytes: usize,
    parameters: usize,
    expression_bytes: usize,
    vm_steps: i32,
    digest: u64,
    docs: usize,
    matches: usize,
}

fn execute(
    db: &Connection,
    matcher: &Matcher,
    restriction: Option<(String, Vec<Value>)>,
    scope: i64,
) -> rusqlite::Result<Sample> {
    let (predicate, mut values) = restriction.map_or_else(
        || (String::new(), Vec::new()),
        |(sql, values)| (format!(" AND id IN ({sql})"), values),
    );
    let expression_bytes = if predicate.contains("(SELECT rowid") && predicate.contains("(?1)") {
        values
            .first()
            .and_then(|v| match v {
                Value::Text(text) => Some(text.len()),
                _ => None,
            })
            .unwrap_or(0)
    } else {
        0
    };
    values.push(Value::Integer(scope));
    let sql = format!(
        "SELECT id,body FROM documents WHERE tenant < ?{}{predicate} ORDER BY id",
        values.len()
    );
    let started = Instant::now();
    let mut statement = db.prepare(&sql)?;
    let prepare_ms = ms(started.elapsed());
    let started = Instant::now();
    let mut rows = statement.query(params_from_iter(&values))?;
    let mut digest = DefaultHasher::new();
    let mut docs = 0;
    let mut matches = 0;
    let mut collector = Duration::ZERO;
    let status = verify_rows(&mut rows, matcher, None, |row| {
        let started = Instant::now();
        docs += 1;
        matches += row.matches.len();
        hash_result(row, &mut digest);
        collector += started.elapsed();
        std::ops::ControlFlow::Continue(())
    })?;
    assert!(status.exhausted);
    let search_ms = ms(started.elapsed());
    drop(rows);
    Ok(Sample {
        prepare_ms,
        search_ms,
        collect_ms: ms(collector),
        sql_bytes: sql.len(),
        parameters: values.len(),
        expression_bytes,
        vm_steps: statement.get_status(rusqlite::StatementStatus::VmStep),
        digest: digest.finish(),
        docs,
        matches,
    })
}

fn hash_result(document: VerifiedDocument, digest: &mut DefaultHasher) {
    document.id.hash(digest);
    for route in document.matches {
        route.query_atom_indices.hash(digest);
        route.matched.span.hash(digest);
        for atom in route.matched.atoms {
            atom.core.hash(digest);
            atom.token.hash(digest);
            for origin in atom.origins {
                origin.analysis_index.hash(digest);
                origin
                    .rule_path
                    .iter()
                    .for_each(|rule| rule.as_str().hash(digest));
            }
        }
    }
}

fn parallel(path: &str, workers: usize, rounds: usize) -> Result<(), Box<dyn Error>> {
    let matcher = Engine::new()?.compile_morphology("v:하다", &options())?;
    let mut reference = None;
    let mixed = std::env::var_os("KFIND_SCALE_MIXED").is_some();
    for mode in ["adapter", "factor", "scan"] {
        let writer = mixed
            .then(|| -> rusqlite::Result<Connection> {
                let db = Connection::open(path)?;
                db.pragma_update(None, "journal_mode", "WAL")?;
                db.pragma_update(None, "recursive_triggers", true)?;
                kfind_sqlite::register_source_index_writer(&db)?;
                db.execute(
                    "INSERT OR IGNORE INTO documents VALUES(-1,0,'대기 문서')",
                    [],
                )?;
                Ok(db)
            })
            .transpose()?;
        let barrier = std::sync::Barrier::new(workers + 1 + usize::from(mixed));
        let sessions = (0..workers)
            .map(|_| connect(path))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let (elapsed, total) = std::thread::scope(|scope| {
            let threads = sessions
                .into_iter()
                .map(|db| {
                    let barrier = &barrier;
                    let matcher = &matcher;
                    scope.spawn(move || {
                        let index = SourceIndex::open(&db, NAME);
                        barrier.wait();
                        let index = index?;
                        let mut total = 0;
                        for _ in 0..rounds {
                            let plan = matcher.candidate_plan();
                            let restriction = match mode {
                                "adapter" => index
                                    .candidate_ids(&plan)?
                                    .map(|ct| (ct.sql().to_owned(), ct.parameters().to_vec())),
                                "factor" => {
                                    strategies::expression(&db, &plan, "factor")?.map(|expr| {
                                        (
                                            format!("SELECT rowid FROM main.{FTS}(?1)"),
                                            vec![Value::Text(expr)],
                                        )
                                    })
                                }
                                _ => None,
                            };
                            total += execute(&db, matcher, restriction, 32)?.matches;
                        }
                        Ok::<_, rusqlite::Error>(total)
                    })
                })
                .collect::<Vec<_>>();
            let start = Instant::now();
            let write = writer.map(|db| {
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    for i in 0..(rounds * workers) {
                        let body = if i % 2 == 0 {
                            "교체 문장"
                        } else {
                            "대기 문서"
                        };
                        db.execute("UPDATE documents SET body=?1 WHERE id=-1", [body])?;
                    }
                    Ok::<_, rusqlite::Error>(())
                })
            });
            barrier.wait();
            let mut total = 0;
            for thread in threads {
                total += thread.join().expect("benchmark worker panicked")?;
            }
            if let Some(write) = write {
                write.join().expect("benchmark writer panicked")?;
            }
            Ok::<_, rusqlite::Error>((start.elapsed(), total))
        })?;
        assert_eq!(total, *reference.get_or_insert(total));
        println!(
            "{}",
            json!({"mode":mode,"workers":workers,"rounds":rounds,"mixed":mixed,"seconds":elapsed.as_secs_f64(),"totalMatches":total})
        );
    }
    Ok(())
}

fn options() -> CompileOptions {
    CompileOptions {
        boundary: BoundaryPolicy::Any,
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    }
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e3
}
