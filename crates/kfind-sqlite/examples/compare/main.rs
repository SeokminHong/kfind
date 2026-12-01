use std::error::Error;
use std::fs::{self, File};
use std::time::{Duration, Instant};

use kfind::{
    BoundaryPolicy, CompileOptions, Engine, Matcher, NormalizationMode, ResourceBundle,
    SearchDiagnostics,
};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

use variants::{CandidateSql, Variant};

mod variants;

const FIXTURE: &str = include_str!("../../../../data/fixtures/morphology_cases.tsv");
const QUERIES: &[(&str, &str)] = &[
    ("particle", "j:이"),
    ("common", "lit:다"),
    ("short", "lit:걸었"),
    ("long", "lit:검색인수검증"),
    ("irregular", "v:걷다"),
    ("grouped", "(n:길 | n:사과) v:걷다"),
    ("copula", "이다"),
    ("punctuation", "lit:\"%_\""),
];

fn main() -> Result<(), Box<dyn Error>> {
    let [variant, rows, lines, rounds, path]: [String; 5] = std::env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "usage: compare VARIANT ROWS LINES_PER_DOCUMENT ROUNDS NEW_DB_PATH")?;
    let variant = Variant::ALL
        .into_iter()
        .find(|item| format!("{item:?}") == variant)
        .ok_or("unknown variant")?;
    let rows: i64 = rows.parse()?;
    let lines: usize = lines.parse()?;
    let rounds: usize = rounds.parse()?;
    if rows < 1 || lines < 1 || rounds < 1 {
        return Err("rows, lines, and rounds must be positive".into());
    }
    let source = fixture_texts();
    let docs = (1..=rows)
        .map(|id| document(&source, id, lines))
        .collect::<Vec<_>>();
    let input_bytes = docs.iter().map(String::len).sum::<usize>();
    File::create_new(&path)?;
    let mut db = Connection::open(&path)?;
    let options = CompileOptions {
        boundary: BoundaryPolicy::Any,
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let component = std::env::var_os("KFIND_SQLITE_BENCH_COMPONENT")
        .map(fs::read)
        .transpose()?;
    let has_component = component.is_some();
    let resources = ResourceBundle {
        component,
        ..ResourceBundle::default()
    };
    let started = Instant::now();
    let engine = Engine::with_resources(resources.clone())?;
    let init = started.elapsed();
    let sqlite = db.query_row("SELECT sqlite_version()", [], |row| row.get::<_, String>(0))?;
    db.execute_batch("CREATE TABLE documents(id INTEGER PRIMARY KEY, body TEXT NOT NULL)")?;
    variant.create(&db)?;
    let started = Instant::now();
    let tx = db.transaction()?;
    for (id, body) in (1..).zip(&docs) {
        insert(variant, &tx, id, body)?;
    }
    tx.commit()?;
    let build = started.elapsed();
    let size = fs::metadata(&path)?.len();
    if variant == Variant::Udf {
        kfind_sqlite::register_functions(&db, resources, options.clone())?;
    }
    for &(category, query) in QUERIES {
        let started = Instant::now();
        let matcher = engine.compile(query, &options)?;
        let compile = started.elapsed();
        let started = Instant::now();
        let plan = matcher.candidate_plan();
        let candidate_plan = started.elapsed();
        let started = Instant::now();
        let sql = CandidateSql::plan(variant, &plan, &db)?;
        let backend_plan = started.elapsed();
        let expected = (1..)
            .zip(&docs)
            .filter_map(|(id, doc)| match_count(&matcher, doc).map(|count| (id, count)))
            .collect::<Vec<_>>();
        for iteration in 0..rounds {
            let (found, cost) = search(variant, &db, &matcher, query, &sql)?;
            assert_eq!(found, expected, "{variant:?}, category={category}");
            println!(
                "{}",
                json!({
                    "kind": "search",
                    "variant": format!("{variant:?}"),
                    "rows": rows, "linesPerDocument": lines, "category": category, "query": query,
                    "iteration": iteration, "compileNs": ns(compile), "candidatePlanNs": ns(candidate_plan),
                    "backendPlanNs": ns(backend_plan), "idsNs": ns(cost.ids), "fetchNs": ns(cost.fetch),
                    "verifyNs": ns(cost.verify), "searchNs": ns(cost.total), "candidateDocuments": cost.count,
                    "originalBytes": cost.bytes, "matchedDocuments": found.len(),
                })
            );
        }
    }
    let inserted = "검색인수검증 변경 비용을 측정한다.";
    let updated = "검색인수검증을 다른 문장으로 바꾼다.";
    let started = Instant::now();
    let tx = db.transaction()?;
    insert(variant, &tx, rows + 1, inserted)?;
    tx.commit()?;
    let insert_duration = started.elapsed();
    let started = Instant::now();
    let tx = db.transaction()?;
    variant.delete(&tx, rows + 1, inserted)?;
    tx.execute(
        "UPDATE documents SET body=?1 WHERE id=?2",
        params![updated, rows + 1],
    )?;
    variant.insert(&tx, rows + 1, updated)?;
    tx.commit()?;
    let update_duration = started.elapsed();
    let started = Instant::now();
    let tx = db.transaction()?;
    variant.delete(&tx, rows + 1, updated)?;
    tx.execute("DELETE FROM documents WHERE id=?1", [rows + 1])?;
    tx.commit()?;
    let delete_duration = started.elapsed();
    let started = Instant::now();
    let tx = db.transaction()?;
    for (id, body) in (1..).zip(&docs) {
        variant.delete(&tx, id, body)?;
        variant.insert(&tx, id, body)?;
    }
    tx.commit()?;
    println!(
        "{}",
        json!({
            "kind": "storage", "variant": format!("{variant:?}"),
            "rows": rows, "linesPerDocument": lines, "inputBytes": input_bytes, "databaseBytes": size,
        "sqlite": sqlite, "component": has_component, "initializationNs": ns(init),
            "buildNs": ns(build), "insertNs": ns(insert_duration), "updateNs": ns(update_duration),
            "deleteNs": ns(delete_duration), "rebuildNs": ns(started.elapsed()),
        })
    );
    Ok(())
}

fn fixture_texts() -> Vec<&'static str> {
    let mut seen = std::collections::HashSet::new();
    FIXTURE
        .lines()
        .skip(1)
        .filter_map(|row| row.split('\t').nth(2))
        .filter(|text| seen.insert(*text))
        .collect()
}

fn document(source: &[&str], id: i64, lines: usize) -> String {
    let row = usize::try_from(id - 1).unwrap();
    let mut body = (0..lines)
        .map(|line| source[(row + line * 127) % source.len()])
        .collect::<Vec<_>>()
        .join("\n");
    if id % 257 == 1 {
        body.push_str("\n검색인수검증. 🦀 길을 걸었다. 그는 의사야. %_");
    }
    body
}

fn insert(variant: Variant, db: &Connection, id: i64, body: &str) -> rusqlite::Result<()> {
    db.prepare_cached("INSERT INTO documents(id, body) VALUES(?1, ?2)")?
        .execute(params![id, body])?;
    variant.insert(db, id, body)
}

fn match_count(matcher: &Matcher, body: &str) -> Option<usize> {
    let diagnostics = SearchDiagnostics::default();
    let routes = matcher.find_all_with_routes_with_diagnostics(body.as_bytes(), &diagnostics);
    std::hint::black_box(diagnostics.structural_verification_incomplete());
    (!routes.is_empty()).then_some(routes.len())
}

#[derive(Default)]
struct Cost {
    ids: Duration,
    fetch: Duration,
    verify: Duration,
    total: Duration,
    count: usize,
    bytes: usize,
}

type VerifiedCounts = Vec<(i64, usize)>;

fn search(
    variant: Variant,
    db: &Connection,
    matcher: &Matcher,
    query: &str,
    sql: &CandidateSql,
) -> Result<(VerifiedCounts, Cost), Box<dyn Error>> {
    let mut cost = Cost::default();
    let started = Instant::now();
    if variant == Variant::Udf {
        let mut stmt = db.prepare_cached("SELECT id,length(CAST(body AS BLOB)),kfind_matches(body, ?1) FROM documents ORDER BY id")?;
        let mut rows = stmt.query([query])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            let value: Value = serde_json::from_str(row.get_ref(2)?.as_str()?)?;
            let matches = value["matches"].as_array().ok_or("invalid UDF output")?;
            if !matches.is_empty() {
                result.push((row.get(0)?, matches.len()));
            }
            cost.count += 1;
            cost.bytes += usize::try_from(row.get::<_, i64>(1)?)?;
        }
        cost.total = started.elapsed();
        return Ok((result, cost));
    }
    let docs: Vec<(i64, String)> = if variant == Variant::Direct {
        let mut stmt = db.prepare_cached("SELECT id,body FROM documents ORDER BY id")?;
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    } else {
        let ids = sql.retrieve(db)?;
        cost.ids = started.elapsed();
        let mut stmt = db.prepare_cached("SELECT body FROM documents WHERE id=?1")?;
        ids.into_iter()
            .map(|id| stmt.query_row([id], |row| Ok((id, row.get(0)?))))
            .collect::<rusqlite::Result<_>>()?
    };
    cost.fetch = started.elapsed() - cost.ids;
    let verify = Instant::now();
    cost.count = docs.len();
    cost.bytes = docs.iter().map(|(_, body)| body.len()).sum();
    let result = docs
        .into_iter()
        .filter_map(|(id, body)| match_count(matcher, &body).map(|count| (id, count)))
        .collect();
    cost.verify = verify.elapsed();
    cost.total = started.elapsed();
    Ok((result, cost))
}

fn ns(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).expect("benchmark duration fits in u64 nanoseconds")
}
