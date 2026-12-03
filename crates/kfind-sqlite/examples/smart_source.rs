use std::error::Error;
use std::fs;
use std::ops::ControlFlow;

use kfind::expert::EngineExt;
use kfind::{CompileOptions, Engine, ResourceBundle};
use kfind_sqlite::{SourceIndex, SourceIndexSpec, verify_rows};
use rusqlite::{Connection, params_from_iter, types::Value};

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [full_pos, enriched, component] = arguments.as_slice() else {
        return Err("usage: smart_source FULL_POS ENRICHED COMPONENT".into());
    };
    let engine = Engine::with_resources(ResourceBundle {
        full_pos: Some(&fs::read(full_pos)?),
        enriched_predicates: Some(&fs::read_to_string(enriched)?),
        component: Some(fs::read(component)?),
    })?;

    let mut db = Connection::open_in_memory()?;
    db.execute_batch(
        "PRAGMA recursive_triggers = ON;
        CREATE TABLE documents(id INTEGER PRIMARY KEY, tenant INTEGER NOT NULL, body TEXT);
        INSERT INTO documents VALUES (1, 7, '사용자의 권한을 확인했습니다.');
        INSERT INTO documents VALUES (2, 9, '관리자의 권한을 확인했습니다.');",
    )?;
    SourceIndex::create(
        &mut db,
        SourceIndexSpec {
            name: "body",
            table: "documents",
            id: "id",
            text: "body",
        },
    )?;
    // This write uses the same connection on which create registered the writer.
    db.execute(
        "INSERT INTO documents VALUES (3, 7, '기존 권한을 다시 확인했다.')",
        [],
    )?;

    let matcher = engine.compile_morphology("권한 확인하다", &CompileOptions::default())?;
    let snapshot = db.transaction()?;
    let index = SourceIndex::open(&snapshot, "body")?;
    let candidates = index.candidate_ids(&matcher.candidate_plan())?;
    let mut parameters = candidates
        .as_ref()
        .map_or_else(Vec::new, |ids| ids.parameters().to_vec());
    parameters.push(Value::Integer(7));
    let restriction = candidates
        .as_ref()
        .map_or_else(String::new, |ids| format!(" AND id IN ({})", ids.sql()));
    let mut statement = snapshot.prepare(&format!(
        "SELECT id, body FROM documents WHERE tenant=?{}{restriction} ORDER BY id",
        parameters.len()
    ))?;
    let mut rows = statement.query(params_from_iter(parameters))?;
    let status = verify_rows(&mut rows, &matcher, None, |document| {
        println!("{} {:?}", document.id, document.matches);
        ControlFlow::Continue(())
    })?;
    if !status.exhausted || status.structural_verification_incomplete {
        return Err("search is incomplete".into());
    }
    Ok(())
}
