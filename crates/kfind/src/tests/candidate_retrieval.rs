use crate::{BoundaryPolicy, CandidateExpr, CompileOptions, Engine, ExpandMode, SearchDiagnostics};

use super::component_resource;

#[test]
fn grouped_conditions_share_prefixes_and_keep_alternative_paths() {
    let matcher = Engine::new()
        .unwrap()
        .compile(
            "(A | B) (C | (D E)) | F",
            &CompileOptions {
                expand: ExpandMode::Literal,
                boundary: BoundaryPolicy::Any,
                ..CompileOptions::default()
            },
        )
        .unwrap();
    let plan = matcher.candidate_plan();
    assert_eq!(
        plan.nodes()
            .iter()
            .filter(|node| matches!(node, CandidateExpr::Contains(_)))
            .count(),
        6
    );
    let mut doc = Vec::new();
    for bits in 0..64 {
        doc.clear();
        for (index, character) in b"ABCDEF".iter().enumerate() {
            if bits & (1 << index) != 0 {
                doc.extend([*character, b' ']);
            }
        }
        let contains = |byte| doc.contains(&byte);
        let expected = ((contains(b'A') || contains(b'B'))
            && (contains(b'C') || (contains(b'D') && contains(b'E'))))
            || contains(b'F');
        assert_eq!(plan.accepts(&doc), expected, "{doc:?}");

        let diagnostics = SearchDiagnostics::default();
        let direct = matcher.find_all_with_routes_with_diagnostics(&doc, &diagnostics);
        let filtered = if plan.accepts(&doc) {
            matcher.find_all_with_routes(&doc)
        } else {
            Vec::new()
        };
        assert_eq!(filtered, direct, "{doc:?}");
    }
}

#[test]
fn active_fused_copula_does_not_require_a_fixed_anchor() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = CompileOptions {
        boundary: BoundaryPolicy::Any,
        ..CompileOptions::default()
    };
    let standalone = engine.compile("이다", &options).unwrap();
    let input = "의사야.".as_bytes();
    assert!(
        standalone
            .find_all_with_routes(input)
            .iter()
            .any(|hit| { &input[hit.matched.span.clone()] == "의사야".as_bytes() })
    );
    assert_eq!(standalone.candidate_plan().nodes(), &[CandidateExpr::All]);

    let phrase = engine.compile("n:사과 이다", &options).unwrap();
    let plan = phrase.candidate_plan();
    assert!(plan.accepts("사과".as_bytes()));
    assert!(!plan.accepts(input));
}

#[test]
fn optional_component_anchors_follow_the_installed_resource() {
    let options = CompileOptions {
        boundary: BoundaryPolicy::Any,
        ..CompileOptions::default()
    };
    let query = "pro:저";
    let input = "전 약간 비린 느낌이었어요.".as_bytes();
    let bare = Engine::new().unwrap().compile(query, &options).unwrap();
    let component = Engine::with_component_resource(component_resource())
        .unwrap()
        .compile(query, &options)
        .unwrap();
    assert!(!bare.candidate_plan().accepts(input));
    assert!(!component.find_all_with_routes(input).is_empty());
    assert!(component.candidate_plan().accepts(input));
}
