use kfind::{BoundaryPolicy, CompileOptions, Engine, ExpandMode, ResourceBundle};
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
            .compile(query, &options)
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
