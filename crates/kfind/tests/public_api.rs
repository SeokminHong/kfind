use kfind::expert::EngineExt;
use kfind::{
    AnalyzeError, AnchorBuildError, CompileErrorKind, CompileOptions, DataErrorKind, Engine,
    GenerateError, LexicalAlternation, MatchLimitExceeded, MorphMatcherBuildError, Origin,
    PhraseMatch, PhrasePolicy, PlanLimits, QueryError, QueryErrorKind, RuleId, SourceLocation,
    SourceSpan, VerifiedSpan,
};

#[test]
fn general_compile_and_one_shot_share_the_same_query_policy() {
    let engine = Engine::new().unwrap();
    let query = "v:걷다";
    let text = "걸었다. 걸었다.";
    let options = kfind::SearchQueryOptions {
        mode: kfind::SearchMode::Exact,
        ..Default::default()
    };
    let matcher: kfind::SearchMatcher = engine.compile(query, options).unwrap();
    let source = kfind::SourceOptions::default();
    let result = engine.search(text, query, options, source).unwrap();
    assert_eq!(matcher.search(text, source).matches, result.matches);
    assert_eq!(result.matches.len(), 2);
}

#[test]
fn stable_facade_exposes_named_match_provenance() {
    let engine = Engine::new().unwrap();
    let matcher = engine
        .compile_morphology("걷다", &CompileOptions::default())
        .unwrap();
    let matches: Vec<PhraseMatch> = matcher.find_all("길을 걸었다".as_bytes());
    let atom: &VerifiedSpan = &matches[0].atoms[0];
    let origin: &Origin = &atom.origins[0];
    let rule: &RuleId = &origin.rule_path[0];

    assert!(!rule.as_str().is_empty());
}

#[test]
fn attested_front_rank_verb_is_recognized_without_a_pos_override() {
    let engine = Engine::new().unwrap();
    let matcher = engine
        .compile_morphology("앞다투다", &CompileOptions::default())
        .unwrap();
    let text = "앞다투어 신청했다. 업체들이 앞다퉈 출시했다.";
    let matches = matcher.find_all(text.as_bytes());
    let surfaces = matches
        .iter()
        .map(|found| &text[found.span.clone()])
        .collect::<Vec<_>>();
    assert_eq!(surfaces, ["앞다투어", "앞다퉈"]);
}

#[test]
fn disjunction_finds_each_alternative_in_source_order() {
    let engine = Engine::new().unwrap();
    let matcher = engine
        .compile_morphology("lit:alpha|lit:beta", &CompileOptions::default())
        .unwrap();

    let matches = matcher.find_all(b"beta then alpha");

    assert_eq!(matches.len(), 2);
    assert_eq!(matches[0].span, 0.."beta".len());
    assert_eq!(matches[1].span, "beta then ".len().."beta then alpha".len());
}

#[test]
fn disjunction_merges_provenance_for_the_same_span() {
    let engine = Engine::new().unwrap();
    let matcher = engine
        .compile_morphology("lit:alpha|lit:alpha", &CompileOptions::default())
        .unwrap();

    let matches = matcher.find_all(b"alpha");
    let analysis_indices = matches[0].atoms[0]
        .origins
        .iter()
        .map(|origin| origin.analysis_index)
        .collect::<Vec<_>>();

    assert_eq!(analysis_indices, vec![0, 1]);
}

#[test]
fn bounded_search_preserves_matches_and_reports_overflow() {
    let engine = Engine::new().unwrap();
    for query in ["lit:alpha", "lit:alpha lit:beta"] {
        let matcher = engine
            .compile_morphology(query, &CompileOptions::default())
            .unwrap();
        let input = b"alpha beta\nalpha beta";
        let all = matcher.find_all(input);

        assert_eq!(matcher.find_all_limit(input, all.len()).unwrap(), all);
        assert_eq!(matcher.find_all_limit(input, 1).unwrap_err().limit(), 1);
        assert_eq!(matcher.find_all_limit(input, 0).unwrap_err().limit(), 0);
        assert!(matcher.find_all_limit(b"no match", 0).unwrap().is_empty());
    }

    assert_named::<MatchLimitExceeded>();
}

#[test]
fn stable_facade_names_option_and_error_field_types() {
    let options = CompileOptions {
        phrase: PhrasePolicy::default(),
        limits: PlanLimits::default(),
        ..CompileOptions::default()
    };

    assert_eq!(options.phrase.max_gap, 24);
    assert_named::<AnalyzeError>();
    assert_named::<AnchorBuildError>();
    assert_named::<CompileErrorKind>();
    assert_named::<DataErrorKind>();
    assert_named::<GenerateError>();
    assert_named::<LexicalAlternation>();
    assert_named::<MorphMatcherBuildError>();
    assert_named::<QueryError>();
    assert_named::<QueryErrorKind>();
    assert_named::<SourceLocation>();
    assert_named::<SourceSpan>();
}

#[test]
fn expert_api_requires_an_explicit_module_import() {
    use kfind::expert::{EngineExt as _, Lexicons, MatcherExt as _, QueryPlan};

    let engine = Engine::from_lexicons(Lexicons::embedded().unwrap());
    let matcher = engine
        .compile_morphology("걷다", &CompileOptions::default())
        .unwrap();
    let plan: &QueryPlan = matcher.plan();

    assert_eq!(plan.atoms.len(), 1);
}

fn assert_named<T>() {}
