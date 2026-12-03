use kfind::expert::EngineExt;
use kfind::{BoundaryPolicy, CompileOptions, Engine, ExpandMode, ResourceBundle};
use kfind_data::{
    COMPONENT_RESOURCE_SOURCE_DIGEST, MecabSourceMorphologyEntry, encode_component_resource,
};
use kfind_sqlite::register_functions;
use rusqlite::{Connection, params};
use serde_json::Value;

#[test]
fn scalar_functions_preserve_routed_matches_and_accept_changing_query_parameters() {
    let db = Connection::open_in_memory().unwrap();
    let options = CompileOptions {
        boundary: BoundaryPolicy::Any,
        expand: ExpandMode::Literal,
        ..CompileOptions::default()
    };
    register_functions(&db, ResourceBundle::default(), options.clone()).unwrap();
    let mut stmt = db
        .prepare("SELECT kfind_match(?1, ?2), kfind_matches(?1, ?2)")
        .unwrap();
    let engine = Engine::new().unwrap();
    let body = "🦀 사과 먹기. 배 먹기.";
    for query in ["(사과 | 배) 먹기", "존재하지않는말", "배"] {
        let (matched, json): (bool, String) = stmt
            .query_row(params![body, query], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap();
        let direct = engine
            .compile_morphology(query, &options)
            .unwrap()
            .find_all_with_routes(body.as_bytes());
        let json: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(matched, !direct.is_empty());
        assert_eq!(json["structuralVerificationIncomplete"], false);
        let matches = json["matches"].as_array().unwrap();
        assert_eq!(matches.len(), direct.len());
        for (data, route) in matches.iter().zip(direct) {
            assert_eq!(data["start"], route.matched.span.start);
            assert_eq!(data["end"], route.matched.span.end);
            assert_eq!(
                data["queryAtomIndices"],
                serde_json::json!(route.query_atom_indices)
            );
            assert_eq!(
                data["atoms"].as_array().unwrap().len(),
                route.matched.atoms.len()
            );
            for (value, atom) in data["atoms"]
                .as_array()
                .unwrap()
                .iter()
                .zip(route.matched.atoms)
            {
                assert_eq!(value["core"]["start"], atom.core.start);
                assert_eq!(value["core"]["end"], atom.core.end);
                assert_eq!(value["token"]["start"], atom.token.start);
                assert_eq!(value["token"]["end"], atom.token.end);
                assert_eq!(
                    value["origins"].as_array().unwrap().len(),
                    atom.origins.len()
                );
                for (value, origin) in value["origins"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(atom.origins)
                {
                    assert_eq!(value["analysisIndex"], origin.analysis_index);
                    assert_eq!(
                        value["rulePath"],
                        serde_json::json!(
                            origin
                                .rule_path
                                .iter()
                                .map(|rule| rule.as_str())
                                .collect::<Vec<_>>()
                        )
                    );
                }
            }
        }
    }
}

#[test]
fn null_empty_and_invalid_values_follow_the_sql_contract() {
    let db = Connection::open_in_memory().unwrap();
    register_functions(&db, ResourceBundle::default(), CompileOptions::default()).unwrap();
    let result: (Option<bool>, Option<String>, bool) = db
        .query_row(
            "SELECT kfind_match(NULL, ''), kfind_matches('abc', NULL), kfind_match('', 'lit:abc')",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(result, (None, None, false));
    for (sql, message) in [
        ("SELECT kfind_match('abc', '')", "query"),
        ("SELECT kfind_matches(1, 'lit:abc')", "type"),
        (
            "SELECT kfind_matches('의사야', '이다')",
            "component resource",
        ),
    ] {
        let error = db
            .query_row(sql, [], |row| row.get::<_, rusqlite::types::Value>(0))
            .unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
    }
    let invalid = ResourceBundle {
        full_pos: Some(b"invalid"),
        ..ResourceBundle::default()
    };
    assert!(register_functions(&db, invalid, CompileOptions::default()).is_err());
}

#[test]
fn scalar_and_indexed_search_surface_incomplete_structure() {
    let mut db = Connection::open_in_memory().unwrap();
    let component = encode_component_resource(
        COMPONENT_RESOURCE_SOURCE_DIGEST,
        &[MecabSourceMorphologyEntry {
            surface: "권한".to_owned(),
            pos: "NNG".to_owned(),
            left_id: 1,
            right_id: 1,
            word_cost: 0,
            analysis_type: "*".to_owned(),
            start_pos: "*".to_owned(),
            end_pos: "*".to_owned(),
            expression: "*".to_owned(),
        }],
    )
    .unwrap();
    let resources = ResourceBundle {
        component: Some(component),
        ..ResourceBundle::default()
    };
    register_functions(&db, resources.clone(), CompileOptions::default()).unwrap();
    let body = format!("{}권한", "가".repeat(90));
    let query = "n:권한";
    let reported: String = db
        .query_row(
            "SELECT kfind_matches(?1, ?2)",
            params![body, query],
            |row| row.get(0),
        )
        .unwrap();
    let output: Value = serde_json::from_str(&reported).unwrap();
    assert_eq!(output["structuralVerificationIncomplete"], true);
    let error = db
        .query_row("SELECT kfind_match(?1, ?2)", params![body, query], |row| {
            row.get::<_, bool>(0)
        })
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("structural verification was incomplete")
    );
    let store = kfind_sqlite::IndexedStore::create(&mut db).unwrap();
    store.upsert(1, &body).unwrap();
    let matcher = Engine::with_resources(resources)
        .unwrap()
        .compile_morphology(query, &CompileOptions::default())
        .unwrap();
    let status = store
        .search(&matcher, kfind_sqlite::SearchMode::Indexed, |_| {
            std::ops::ControlFlow::Continue(())
        })
        .unwrap();
    assert!(status.exhausted);
    assert!(status.structural_verification_incomplete);
}
