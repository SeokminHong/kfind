use grep_matcher::{LineMatchKind, LineTerminator, Matcher};
use kfind_data::{
    ComponentResource, MecabSourceMorphologyEntry, decode_component_resource,
    encode_component_resource,
};
use kfind_morph::{
    CoarsePos, ContinuationState, FinePos, LexicalAlternation, ParticleTransition, PredicateEntry,
    PredicatePos, RuleId,
};
use kfind_query::{
    Analysis, AnalysisSource, AtomPlan, BoundaryPolicy, BoundaryProof, CandidateConsumption,
    CandidateDecision, CandidateLeftContext, CandidateProgram, CoreMapping, Morphology,
    NominalMorphology, Origin, PhrasePolicy, PlanLimits, QueryComposition, QueryPlan,
    StructuralConstraint,
};
use unicode_normalization::UnicodeNormalization;

use super::trailing::licensed_source_ending_surface;
use super::*;

#[cfg(all(feature = "contextual-evidence", feature = "robust"))]
#[test]
fn streamed_precise_candidates_preserve_ranges_status_and_selected_routes() {
    use crate::structured::{InputScope, SearchFeatures, SearchProgram};
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let resource = Arc::new(component_resource());
    let compile = CompileOptions::default();
    let features =
        SearchFeatures::validate(compile.boundary, compile.normalization, false, true).unwrap();
    let dense = "사용자가 입력을 검증했다 ".repeat(100);
    let source = format!("🙂 길을 걸었다. {dense}길을 걷는 사용자.\n사용자가 검증했다.");
    for query in [
        "v:걷다",
        "n:사용자 v:검증하다",
        "n:사용자 v:검증하다 n:사용자",
        "(n:길 v:걷다) | (lit:길을 v:걷다)",
    ] {
        let plan = compile_query(query, &compile, &analyzer).unwrap();
        let program =
            SearchProgram::compile(Arc::new(plan), Some(Arc::clone(&resource)), features, None)
                .unwrap();
        let search = |details, first: bool| {
            let mut matches = Vec::new();
            let view = InputScope::Raw.for_extension("");
            let diagnostics = SearchDiagnostics::default();
            let mut emit = |hit: crate::structured::ProjectedMatch| {
                matches.push(hit.routed);
                !first
            };
            let progress = if details {
                program.visit_source_matches(&source, view, &diagnostics, true, &mut emit)
            } else {
                program.visit_matches(&source, view, &diagnostics, &mut emit)
            };
            (matches, progress)
        };
        for first in [false, true] {
            let streamed = search(false, first);
            assert!(!streamed.0.is_empty(), "{query}");
            assert_eq!(streamed, search(true, first), "{query}");
        }
    }
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn contextual_nominal_attribution_preserves_a_competing_overt_object() {
    use kfind_data::PredicateFrames;
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    let source = [42; 32];
    let entries = [
        component_expression_entry("고단한", "VA+ETM", "고단하/VA/*+ㄴ/ETM/*", 0),
        component_entry("삶", "NNG", 0),
        component_entry("을", "JKO", 0),
        component_expression_entry("삶을", "VV+ETM", "삶/VV/*+을/ETM/*", 0),
    ];
    let bytes = encode_component_resource(source, &entries).unwrap();
    let resource = Arc::new(decode_component_resource("test", bytes, &source).unwrap());
    let resolver = ConstraintResolver::new(Arc::clone(&resource));
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        normalization: kfind_query::NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let plan = Arc::new(compile_query("살다", &options, &analyzer).unwrap());
    let matcher = MorphMatcher::with_component_resource(plan, resource).unwrap();
    let frames =
        PredicateFrames::decode(include_bytes!("../../../../data/frames/krdict.kfpf")).unwrap();
    let nfc = "고단한 삶을 살았다. 그는 그의 삶을 삶.";
    for text in [nfc.to_owned(), nfc.nfd().collect()] {
        let actual = matcher
            .find_all_with_contextual_construction(&text, Some(&resolver), Some(&frames))
            .unwrap();
        let proof = actual.first().unwrap().construction.as_ref().unwrap();
        assert_eq!(
            proof.requirement,
            crate::ContextualConstructionRequirement::NominalizedClause
        );
        assert_eq!(
            proof.support,
            crate::ContextualConstructionSupport::AdnominalHead
        );
        assert_eq!(
            text[proof.anchor.clone()].nfc().collect::<String>(),
            "고단한"
        );
        let first = &actual.first().unwrap().hit;
        let last = &actual.last().unwrap().hit;
        assert!(actual.last().unwrap().construction.is_none());
        assert_eq!(
            text[first.matched.span.clone()].nfc().collect::<String>(),
            "삶을"
        );
        assert_eq!(
            first.disposition,
            ContextualDisposition::CompetingNominalAttribution
        );
        assert_eq!(
            text[last.matched.span.clone()].nfc().collect::<String>(),
            "삶"
        );
        assert_eq!(last.disposition, ContextualDisposition::Retain);
        let kept = matcher
            .find_all_with_contextual_precision(&text, Some(&resolver), &frames)
            .unwrap();
        assert!(!kept.contains(&first.matched));
        assert!(kept.contains(&last.matched));
        let syntax = matcher
            .find_all_with_contextual_evidence(&text, Some(&resolver), None)
            .unwrap();
        let syntax_kept = matcher
            .find_all_with_syntax_precision(&text, Some(&resolver))
            .unwrap();
        assert_eq!(
            syntax
                .into_iter()
                .filter(|hit| hit.disposition == ContextualDisposition::Retain)
                .map(|hit| hit.matched)
                .collect::<Vec<_>>(),
            kept,
        );
        assert_eq!(syntax_kept, kept);
    }
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn syntax_precision_requires_a_closed_right_boundary_for_an_adnominal_rival() {
    use crate::ContextualConstructionSupport as Support;
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    let source = [42; 32];
    let bytes = encode_component_resource(
        source,
        &[
            component_entry("잘", "MAG", 0),
            component_entry("덜", "MAG", 0),
            component_entry("입", "NNG", 0),
            component_entry("을", "JKO", 0),
            component_entry("한", "MM", 0),
            component_entry("벌", "NNB", 0),
            component_entry("돈", "NNG", 0),
            component_entry("곳", "NNB", 0),
            component_expression_entry("먹었다", "VV+EP+EF", "먹/VV/*+었/EP/*+다/EF/*", 0),
            component_expression_entry("되어", "VV+EC", "되/VV/*+어/EC/*", 0),
            component_expression_entry("있었다", "VX+EP+EF", "있/VX/*+었/EP/*+다/EF/*", 0),
            component_expression_entry("챙겼다", "VV+EP+EF", "챙기/VV/*+었/EP/*+다/EF/*", 0),
            component_expression_entry("다물었다", "VV+EP+EF", "다물/VV/*+었/EP/*+다/EF/*", 0),
            component_expression_entry(
                "준비했다",
                "NNG+XSV+EP+EF",
                "준비/NNG/*+하/XSV/*+였/EP/*+다/EF/*",
                0,
            ),
        ],
    )
    .unwrap();
    let resource = Arc::new(decode_component_resource("test", bytes, &source).unwrap());
    let resolver = ConstraintResolver::new(Arc::clone(&resource));
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        normalization: kfind_query::NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let prefix = "오래전에 동쪽 지방에서 만나고 나서 최근에 다시 만나 몇 달 동안 같이 +                  여러 도시를 구경하고 먼 길을 함께 돌아온 아이는";
    let cases = [
        (
            "자다",
            "잘 먹었다.".to_owned(),
            "잘",
            Some((Support::LexicalAdverb, "먹었다")),
            false,
        ),
        (
            "덜다",
            "덜 먹었다.".to_owned(),
            "덜",
            Some((Support::LexicalAdverb, "먹었다")),
            false,
        ),
        (
            "입다",
            "입을 다물었다.".to_owned(),
            "입을",
            Some((Support::AccusativePredicate, "다물었다")),
            false,
        ),
        (
            "자다",
            "잘 되어 있었다.".to_owned(),
            "잘",
            Some((Support::LexicalAdverb, "되어")),
            false,
        ),
        (
            "벌다",
            "한 벌 챙겼다.".to_owned(),
            "벌",
            Some((Support::DeterminerHead, "한")),
            false,
        ),
        ("벌다", "벌 돈을 세었다.".to_owned(), "벌", None, false),
        ("자다", "잘 준비했다.".to_owned(), "잘", None, false),
        ("자다", "잘 곳을 찾았다.".to_owned(), "잘", None, false),
        (
            "자다",
            format!("{prefix} 잘 먹었다."),
            "잘",
            Some((Support::LexicalAdverb, "먹었다")),
            true,
        ),
        (
            "자다",
            format!("잘 곳을 찾아 {prefix} 돌아왔다."),
            "잘",
            None,
            true,
        ),
    ];
    for (query, text, surface, expected, partial) in cases {
        let plan = Arc::new(compile_query(query, &options, &analyzer).unwrap());
        let matcher = MorphMatcher::with_component_resource(plan, Arc::clone(&resource)).unwrap();
        for text in [text.clone(), text.nfd().collect()] {
            let detailed = matcher
                .find_all_with_contextual_construction(&text, Some(&resolver), None)
                .unwrap();
            let [result] = detailed.as_slice() else {
                panic!("expected one Smart hit in {text}");
            };
            let hit = &result.hit;
            assert_eq!(
                result.construction.as_ref().map(|proof| {
                    assert_eq!(
                        proof.requirement,
                        crate::ContextualConstructionRequirement::AdnominalHead
                    );
                    assert_eq!(
                        proof.analyzed.end,
                        text.trim_end_matches('.').len(),
                        "{text}"
                    );
                    if let Some(span) = &hit.partial_span {
                        assert_eq!(proof.analyzed, *span, "{text}");
                    }
                    (
                        proof.support,
                        text[proof.anchor.clone()].nfc().collect::<String>(),
                    )
                }),
                expected.map(|(support, anchor)| (support, anchor.to_owned())),
                "{text}"
            );
            let retained = expected.is_none();
            assert_eq!(
                text[hit.matched.span.clone()].nfc().collect::<String>(),
                surface
            );
            assert_eq!(hit.partial_span.is_some(), partial, "{text}");
            assert_eq!(
                hit.disposition == ContextualDisposition::Retain,
                retained,
                "{text}"
            );
            let precision = matcher
                .find_all_with_syntax_precision(&text, Some(&resolver))
                .unwrap();
            assert_eq!(
                precision.as_slice(),
                if retained {
                    std::slice::from_ref(&hit.matched)
                } else {
                    &[]
                },
                "{text}"
            );
        }
    }

    let plan = Arc::new(compile_query("자다", &options, &analyzer).unwrap());
    let matcher = MorphMatcher::with_component_resource(plan, resource).unwrap();
    let nfc = "그렇다. 잘 먹었다. 잘 곳을 찾았다. 잘 먹었다. 잘 준비했다.";
    for text in [nfc.to_owned(), nfc.nfd().collect()] {
        let kept = matcher
            .find_all_with_syntax_precision(&text, Some(&resolver))
            .unwrap();
        assert_eq!(kept.len(), 2);
        for (hit, expected) in kept.iter().zip(["잘 곳을", "잘 준비했다"]) {
            let suffix = text[hit.span.start..].nfc().collect::<String>();
            assert!(suffix.starts_with(expected), "{suffix}");
        }
    }
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn contextual_regular_past_frame_requires_a_fused_source_analysis() {
    use kfind_data::PredicateFrames;
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    let source = [42; 32];
    let entries = [
        component_entry("보냈", "VV+EP", 0),
        component_entry("다", "EF", 0),
    ];
    let bytes = encode_component_resource(source, &entries).unwrap();
    let resource = Arc::new(decode_component_resource("test", bytes, &source).unwrap());
    let resolver = ConstraintResolver::new(Arc::clone(&resource));
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        normalization: kfind_query::NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let plan = Arc::new(compile_query("보내다", &options, &analyzer).unwrap());
    let matcher = MorphMatcher::with_component_resource(plan, resource).unwrap();
    let frames =
        PredicateFrames::decode(include_bytes!("../../../../data/frames/krdict.kfpf")).unwrap();
    for text in ["보냈다".to_owned(), "보냈다".nfd().collect()] {
        for loaded in [None, Some(&frames)] {
            let hits = matcher
                .find_all_with_contextual_evidence(&text, Some(&resolver), loaded)
                .unwrap();
            assert_eq!(hits.len(), 1, "{text}");
            let paths = hits[0].alternatives.as_ref().unwrap();
            assert!(paths.iter().any(|path| path.predicate.is_none()));
            assert_eq!(
                paths.iter().any(|path| {
                    path.supports_query_origin == Some(true)
                        && path
                            .predicate
                            .as_ref()
                            .is_some_and(|identity| identity.lemma.as_ref() == "보내다")
                }),
                loaded.is_some(),
                "{text}"
            );
        }
    }
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn contextual_clause_argument_crosses_a_pure_adverb_and_stops_at_other_roles() {
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    let source = [42; 32];
    let bytes = encode_component_resource(
        source,
        &[
            component_entry("오겠", "VV+EP", 0),
            component_entry("다고", "EC", 0),
            component_entry("조용히", "MAG", 0),
            component_entry("이유", "NNG", 0),
            component_entry("를", "JKO", 0),
            component_entry("말했다", "VV+EP+EF", 0),
        ],
    )
    .unwrap();
    let resource = Arc::new(decode_component_resource("test", bytes, &source).unwrap());
    let resolver = ConstraintResolver::new(Arc::clone(&resource));
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        ..CompileOptions::default()
    };
    let plan = Arc::new(compile_query("말하다", &options, &analyzer).unwrap());
    let matcher = MorphMatcher::with_component_resource(plan, resource).unwrap();
    let text = "오겠다고 조용히 말했다. 오겠다고 이유를 말했다. 오겠다고, 말했다.";
    let hits = matcher
        .find_all_with_contextual_evidence(text, Some(&resolver), None)
        .unwrap();
    assert_eq!(hits.len(), 3);
    let has_arguments = |index: usize| {
        hits[index]
            .alternatives
            .as_ref()
            .unwrap()
            .iter()
            .flat_map(|alternative| &alternative.clause_arguments)
            .any(|argument| {
                &text[argument.predicate.clone()] == "오겠다고"
                    && argument.marker.as_ref() == "다고"
                    && argument.frame_support == FrameSupport::ResourceUnavailable
            })
    };
    assert!(has_arguments(0));
    assert!(!has_arguments(1));
    assert!(!has_arguments(2));
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn contextual_direct_quote_uses_a_paired_marker_and_an_original_predicate_span() {
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    let source = [42; 32];
    let entries = [
        component_entry("도착했다", "VV+EP+EF", 0),
        component_entry("출발했다", "VV+EP+EF", 0),
        component_entry("말했다", "VV+EP+EF", 0),
        component_entry("천천히", "MAG", 0),
        component_entry("역사", "NNG", 0),
    ];
    let bytes = encode_component_resource(source, &entries).unwrap();
    let resource = Arc::new(decode_component_resource("test", bytes, &source).unwrap());
    let resolver = ConstraintResolver::new(Arc::clone(&resource));
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        normalization: kfind_query::NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let plan = Arc::new(compile_query("말하다", &options, &analyzer).unwrap());
    let matcher = MorphMatcher::with_component_resource(plan, resource).unwrap();
    for (source, expected) in [
        ("“도착했다.”라고 천천히 말했다.", Some("도착했다")),
        ("\"출발했다!\"라고 말했다.", Some("출발했다")),
        ("도착했다.”라고 말했다.", None),
        ("“역사”라고 말했다.", None),
        ("“출발했다.”고 말했다.", None),
    ] {
        for text in [source.to_owned(), source.nfd().collect()] {
            let hits = matcher
                .find_all_with_contextual_evidence(&text, Some(&resolver), None)
                .unwrap();
            assert_eq!(hits.len(), 1, "{text}");
            let arguments: std::collections::BTreeSet<_> = hits[0]
                .alternatives
                .as_ref()
                .unwrap()
                .iter()
                .flat_map(|alternative| &alternative.clause_arguments)
                .map(|argument| {
                    assert_eq!(argument.marker.as_ref(), "라고");
                    text[argument.predicate.clone()].nfc().collect::<String>()
                })
                .collect();
            assert_eq!(arguments, expected.map(str::to_owned).into_iter().collect());
        }
    }
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn contextual_clause_frame_keeps_a_competing_nominal_attachment_uncertain() {
    use kfind_data::PredicateFrames;
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    let source = [42; 32];
    let bytes = encode_component_resource(
        source,
        &[
            component_entry("책", "NNG", 0),
            component_entry("을", "JKO", 0),
            component_entry("그", "MM", 0),
            component_entry("주기", "NNG", 0),
            component_entry("로", "JKB", 0),
            component_expression_entry("읽기로", "VV+EC", "읽/VV/*+기로/EC/*", 0),
            component_expression_entry("주기로", "VV+EC", "주/VV/*+기로/EC/*", 0),
            component_expression_entry("결정하고", "VV+EC", "결정하/VV/*+고/EC/*", 0),
        ],
    )
    .unwrap();
    let resource = Arc::new(decode_component_resource("test", bytes, &source).unwrap());
    let resolver = ConstraintResolver::new(Arc::clone(&resource));
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        normalization: kfind_query::NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let plan = Arc::new(compile_query("결정하다", &options, &analyzer).unwrap());
    let matcher = MorphMatcher::with_component_resource(plan, resource).unwrap();
    let frames =
        PredicateFrames::decode(include_bytes!("../../../../data/frames/krdict.kfpf")).unwrap();
    for (source, marker_token, support) in [
        (
            "책을 읽기로 결정하고 갔다.",
            "읽기로",
            FrameSupport::ObservedCasesSupported,
        ),
        ("그 주기로 결정하고 갔다.", "주기로", FrameSupport::Partial),
    ] {
        for text in [source.to_owned(), source.nfd().collect()] {
            let hits = matcher
                .find_all_with_contextual_evidence(&text, Some(&resolver), Some(&frames))
                .unwrap();
            assert_eq!(hits.len(), 1, "{text}");
            let arguments: Vec<_> = hits[0]
                .alternatives
                .as_ref()
                .unwrap()
                .iter()
                .filter(|alternative| alternative.supports_query_origin == Some(true))
                .flat_map(|alternative| &alternative.clause_arguments)
                .collect();
            assert!(!arguments.is_empty(), "{text}");
            for argument in arguments {
                assert_eq!(argument.frame_support, support, "{text}");
                assert_eq!(argument.marker.as_ref(), "기로");
                assert_eq!(
                    text[argument.predicate.clone()].nfc().collect::<String>(),
                    marker_token
                );
            }
            assert_eq!(
                matcher
                    .find_all_with_contextual_precision(&text, Some(&resolver), &frames)
                    .unwrap(),
                matcher
                    .find_all_with_syntax_precision(&text, Some(&resolver))
                    .unwrap(),
            );
        }
    }
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn contextual_compound_keeps_the_object_and_requires_a_relative_head() {
    use kfind_morph::LocalSyntaxEvidence;
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    let source = [42; 32];
    let bytes = encode_component_resource(
        source,
        &[
            component_entry("사과", "NNG", 0),
            component_entry("를", "JKO", 0),
            component_entry("을", "JKO", 0),
            component_entry("먹", "VV", 0),
            component_entry("지", "EC", 0),
            component_expression_entry("먹지", "VV+EC", "먹/VV/*+지/EC/*", 0),
            component_expression_entry("먹고", "VV+EC", "먹/VV/*+고/EC/*", 0),
            component_entry("않은", "VX+ETM", 0),
            component_entry("사람", "NNG", 0),
            component_entry("만났다", "VV+EF", 0),
            component_entry("나갔다", "VV+EF", 0),
        ],
    )
    .unwrap();
    let resource = Arc::new(decode_component_resource("test", bytes, &source).unwrap());
    let resolver = ConstraintResolver::new(Arc::clone(&resource));
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        ..CompileOptions::default()
    };
    let plan = Arc::new(compile_query("먹다", &options, &analyzer).unwrap());
    let matcher = MorphMatcher::with_component_resource(plan, resource).unwrap();
    let text = "사과를 먹지 않은 사람을 만났다. 사과를 먹고 나갔다. 사과를 먹지 않은.";
    let hits = matcher
        .find_all_with_contextual_evidence(text, Some(&resolver), None)
        .unwrap();
    assert_eq!(hits.len(), 3);
    let compounds = |index: usize| {
        hits[index]
            .alternatives
            .as_ref()
            .unwrap()
            .iter()
            .flat_map(|candidate| &candidate.compound_predicates)
            .collect::<Vec<_>>()
    };
    let relative = hits[0].alternatives.as_ref().unwrap();
    assert!(
        relative.iter().any(|alternative| {
            alternative.observed_objects.len() == 1
                && alternative.observed_objects[0] == (0.."사과를".len())
                && alternative.compound_predicates.iter().any(|compound| {
                    &text[compound.host.clone()] == "먹지"
                        && &text[compound.auxiliary.clone()] == "않은"
                        && compound.ending == ContextualPredicateEnding::Adnominal
                        && compound.evidence == LocalSyntaxEvidence::MorphologySupported
                })
        }),
        "{relative:?}"
    );
    assert!(compounds(1).is_empty());
    assert!(
        compounds(2)
            .iter()
            .any(|compound| compound.ending == ContextualPredicateEnding::Unresolved)
    );
    assert!(
        compounds(2)
            .iter()
            .all(|compound| compound.ending != ContextualPredicateEnding::Adnominal)
    );
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn contextual_auxiliary_identity_requires_an_aligned_auxiliary_path() {
    use kfind_data::DataFinePos;
    use kfind_morph::LocalSyntaxRole;
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    let source = [42; 32];
    let bytes = encode_component_resource(
        source,
        &[
            component_expression_entry("먹지", "VV+EC", "먹/VV/*+지/EC/*", 0),
            component_expression_entry("않았다", "VV+EP+EF", "않/VV/*+았/EP/*+다/EF/*", 0),
            component_expression_entry("않았다", "VX+EP+EF", "않/VX/*+았/EP/*+다/EF/*", 0),
            component_expression_entry("않았다", "VX+EF", "않았/VX/*+다/EF/*", 0),
            component_entry("않고", "VX+EC", 0),
        ],
    )
    .unwrap();
    let resource = Arc::new(decode_component_resource("test", bytes, &source).unwrap());
    let resolver = ConstraintResolver::new(Arc::clone(&resource));
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        normalization: kfind_query::NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let plan = Arc::new(compile_query("않다", &options, &analyzer).unwrap());
    let matcher = MorphMatcher::with_component_resource(plan, resource).unwrap();
    let source = "먹지 않았다. 먹지 않고";
    for text in [source.to_owned(), source.nfd().collect()] {
        let hits = matcher
            .find_all_with_contextual_evidence(&text, Some(&resolver), None)
            .unwrap();
        assert_eq!(hits.len(), 2, "{text}");
        let alternatives = hits[0].alternatives.as_ref().unwrap();
        assert!(alternatives.iter().all(|alternative| {
            alternative
                .predicate
                .as_ref()
                .is_none_or(|predicate| predicate.lemma.as_ref() == "않다")
        }));
        for (role, pos) in [
            (LocalSyntaxRole::Final, DataFinePos::Vv),
            (LocalSyntaxRole::Auxiliary, DataFinePos::Vx),
        ] {
            assert!(alternatives.iter().any(|alternative| {
                alternative.role == role
                    && alternative.supports_query_origin == Some(true)
                    && alternative.predicate.as_ref().is_some_and(|predicate| {
                        predicate.lemma.as_ref() == "않다" && predicate.pos == pos
                    })
            }));
        }
        assert!(
            hits[1]
                .alternatives
                .as_ref()
                .unwrap()
                .iter()
                .any(|alternative| {
                    alternative.role == LocalSyntaxRole::Auxiliary
                        && alternative.predicate.is_none()
                })
        );
        let precision = matcher
            .find_all_with_syntax_precision(&text, Some(&resolver))
            .unwrap();
        assert_eq!(
            precision.iter().map(|hit| &hit.span).collect::<Vec<_>>(),
            hits.iter().map(|hit| &hit.matched.span).collect::<Vec<_>>()
        );
    }
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn contextual_search_preserves_each_smart_return_and_reads_its_own_context() {
    use kfind_data::DataFinePos;
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    let source = [42; 32];
    let resource = encode_component_resource(
        source,
        &[
            component_entry("아이", "NNG", 0),
            component_entry("손님", "NNG", 0),
            component_entry("사과", "NNG", 0),
            component_entry("가", "JKS", 0),
            component_entry("이", "JKS", 0),
            component_entry("를", "JKO", 0),
            component_expression_entry("먹었다", "VV+EP+EF", "먹/VV/*+었/EP/*+다/EF/*", 0),
        ],
    )
    .unwrap();
    let resource = Arc::new(decode_component_resource("test", resource, &source).unwrap());
    let resolver = ConstraintResolver::new(Arc::clone(&resource));
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        normalization: kfind_query::NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let plan = Arc::new(compile_query("먹다", &options, &analyzer).unwrap());
    let matcher = if plan.requires_component_resource() || plan.has_optional_component_programs() {
        MorphMatcher::with_component_resource(plan, resource).unwrap()
    } else {
        MorphMatcher::new(plan).unwrap()
    };
    let nfc = format!(
        "아이가 사과를 먹었다. 손님이 사과를 먹었다. 손님이 사과를 먹었다. {} 손님이 사과를 먹었다.",
        "가".repeat(200)
    );
    for text in [nfc.clone(), nfc.nfd().collect()] {
        let smart = matcher.find_all_with_meta(text.as_bytes());
        let contextual = matcher
            .find_all_with_contextual_evidence(&text, Some(&resolver), None)
            .unwrap();
        assert_eq!(contextual.len(), 4, "{text}");
        let mut previous_end = None;
        for (index, ((hit, expected), subject)) in contextual
            .into_iter()
            .zip(smart)
            .zip(["아이가", "손님이", "손님이", "손님이"])
            .enumerate()
        {
            assert_eq!(hit.matched, expected);
            if index == 3 {
                assert_eq!(
                    text[hit.partial_span.unwrap()].nfc().collect::<String>(),
                    "손님이 사과를 먹었다",
                );
                assert_eq!(hit.disposition, super::ContextualDisposition::Retain);
            } else {
                assert!(hit.partial_span.is_none());
            }
            let alternative = hit
                .alternatives
                .unwrap()
                .into_iter()
                .find(|candidate| {
                    candidate.predicate.as_ref().is_some_and(|predicate| {
                        predicate.lemma.as_ref() == "먹다" && predicate.pos == DataFinePos::Vv
                    })
                })
                .expect("the actual source path recovers the predicate");
            assert_eq!(alternative.supports_query_origin, Some(true));
            assert_eq!(alternative.observed_subjects.len(), 1);
            if let Some(end) = previous_end {
                assert!(alternative.observed_subjects[0].start > end);
            }
            previous_end = Some(hit.matched.span.end);
            assert_eq!(
                text[alternative.observed_subjects[0].clone()]
                    .nfc()
                    .collect::<String>(),
                subject
            );
        }
    }
}

#[test]
fn predicate_continuation_extends_token_and_provenance() {
    let allowed = rules(&["ending.polite-declarative"]);
    let branch = predicate_branch(
        "걸었",
        "걸".len(),
        ContinuationState::Past,
        allowed,
        vec![
            origin(0, &["lexical.d-irregular", "ending.past"]),
            origin(1, &["ending.past"]),
        ],
    );
    let matcher = matcher(vec![atom(BoundaryPolicy::Smart, vec![branch])], 24);

    let matched = matcher
        .find_at_with_meta("걸었습니다.".as_bytes(), 0)
        .expect("predicate continuation should match");
    let atom = &matched.atoms[0];
    assert_eq!(&"걸었습니다."[atom.core.clone()], "걸");
    assert_eq!(&"걸었습니다."[atom.token.clone()], "걸었습니다");
    assert_eq!(atom.origins.len(), 2);
    assert!(atom.origins.iter().all(|origin| {
        origin
            .rule_path
            .last()
            .is_some_and(|rule| rule.as_str() == "ending.polite-declarative")
    }));
}

#[test]
fn predicate_continuation_honors_allowed_rule_vocabulary() {
    let branch = predicate_branch(
        "걸었",
        "걸".len(),
        ContinuationState::Past,
        rules(&[]),
        vec![origin(0, &["ending.past"])],
    );
    let matcher = matcher(vec![atom(BoundaryPolicy::Smart, vec![branch])], 24);

    assert!(
        matcher
            .find_at_with_meta("걸었습니다".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn auxiliary_component_after_an_aoeo_prefix_is_not_a_whole_predicate_conflict() {
    let text = "보여준다";
    let core = "보여".len().."보여준".len();
    let candidate = ExecutedCandidate {
        anchor: core.clone(),
        consumed: core.clone(),
        suffix_rules: Vec::new(),
        verified: VerifiedSpan {
            core: core.clone(),
            token: core.clone(),
            origins: Vec::new(),
        },
    };
    let branch = predicate_branch(
        "준",
        "준".len(),
        ContinuationState::Terminal,
        rules(&[]),
        vec![origin(0, &[])],
    );
    let resolver = kfind_morph::ConstraintResolver::new(Arc::new(component_resource()));

    assert!(!has_conflicting_whole_predicate(
        text.as_bytes(),
        &candidate,
        &branch,
        &resolver,
    ));
}

#[test]
fn nominal_particle_verifier_consumes_chain_and_checks_allomorphs() {
    let allowed = rules(&["particle.dative", "particle.direction", "particle.plural"]);
    let user_matcher = matcher(
        vec![atom(
            BoundaryPolicy::Smart,
            vec![nominal_branch("사용자", Arc::clone(&allowed))],
        )],
        24,
    );
    let matched = user_matcher
        .find_at_with_meta("사용자들에게".as_bytes(), 0)
        .expect("plural particle chain should match");
    assert_eq!(&"사용자들에게"[matched.atoms[0].core.clone()], "사용자");
    assert_eq!(
        &"사용자들에게"[matched.atoms[0].token.clone()],
        "사용자들에게"
    );
    assert_eq!(
        matched.atoms[0].origins[0]
            .rule_path
            .iter()
            .map(RuleId::as_str)
            .collect::<Vec<_>>(),
        ["particle.plural", "particle.dative"]
    );

    let road_matcher = matcher(
        vec![atom(
            BoundaryPolicy::Smart,
            vec![nominal_branch("길", allowed)],
        )],
        24,
    );
    assert!(
        road_matcher
            .find_at_with_meta("길로".as_bytes(), 0)
            .is_some()
    );
    assert!(
        road_matcher
            .find_at_with_meta("길으로".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn backtick_particle_checks_whether_the_clipped_line_prefix_contains_a_delimiter() {
    let mut query = atom(
        BoundaryPolicy::Smart,
        vec![nominal_branch("이", rules(&[]))],
    );
    query.analyses.push(nominal_analysis("이"));
    let matcher = matcher(vec![query], 24);
    let prose = "자료를 차례로 확인했다. ".repeat(20);
    let label = "`기록(記錄)`";
    let with_particle = format!("{prose}{label}이 표시됐다.");
    let offset = prose.len() + label.len();
    assert!(offset > MAX_CONSUMPTION_BYTES);
    assert!(
        matcher
            .find_at_with_meta(with_particle.as_bytes(), offset)
            .is_none()
    );

    let with_earlier_opener = format!("`{with_particle}");
    assert_eq!(
        matcher
            .find_at_with_meta(with_earlier_opener.as_bytes(), offset + 1)
            .expect("the clipped opener can change the pairing")
            .atoms[0]
            .token,
        (offset + 1)..(offset + 1 + "이".len()),
    );
    let separate_line = "`다른 줄\r\n";
    let with_separate_line = format!("{separate_line}{with_particle}");
    assert!(
        matcher
            .find_at_with_meta(with_separate_line.as_bytes(), separate_line.len() + offset)
            .is_none()
    );
}

#[test]
fn source_attached_auxiliary_requires_a_supported_connective() {
    let entries = [
        component_entry("가", "VV+EC", 0),
        component_entry("가", "NNG", 0),
        component_entry("다", "VX", 0),
        component_entry("면", "EC", 0),
        component_entry("해", "VV+EC", 0),
        component_entry("해", "NNG", 0),
        component_entry("가", "VX+EC", 0),
        component_entry("며", "EC", 0),
        component_entry("걸어", "VV+EC", 0),
        component_entry("가", "VX", 0),
        component_entry("십니까", "EP+EF", 0),
        component_entry("빼", "VV", 0),
        component_entry("빼", "VV+EC", 0),
        component_entry("빼", "VV+EF", 0),
        component_entry("빼", "MAG", 0),
        component_entry("빼놓", "VV", 0),
        component_entry("놓", "VX", 0),
        component_entry("을", "ETM", 0),
        component_entry("가리키", "VV", 0),
        component_entry("는", "EC", 0),
        component_entry("지", "VX+EF", 0),
        component_entry("지", "EF", 0),
    ];
    let bytes = encode_component_resource([8; 32], &entries).unwrap();
    let resource = Arc::new(decode_component_resource("fixture", bytes, &[8; 32]).unwrap());

    let go = structural_predicate_matcher(
        "가",
        "가".len(),
        ContinuationState::AOrEo,
        vec![origin(0, &["ending.aoeo"])],
        predicate_analysis("가다", LexicalAlternation::Regular),
        Arc::clone(&resource),
    );
    let do_it = structural_predicate_matcher(
        "해",
        "해".len(),
        ContinuationState::AOrEo,
        vec![origin(
            0,
            &["lexical.ha", "contraction.ha-yeo", "ending.aoeo"],
        )],
        predicate_analysis("하다", LexicalAlternation::Ha),
        Arc::clone(&resource),
    );
    let walk = structural_predicate_matcher(
        "걸어",
        "걸".len(),
        ContinuationState::AOrEo,
        vec![origin(0, &["lexical.d-to-l", "ending.aoeo"])],
        predicate_analysis("걷다", LexicalAlternation::DToL),
        Arc::clone(&resource),
    );
    let remove = structural_predicate_matcher(
        "빼",
        "빼".len(),
        ContinuationState::AOrEo,
        vec![origin(0, &["ending.aoeo"])],
        predicate_analysis("빼다", LexicalAlternation::Regular),
        resource,
    );

    assert!(go.find_at_with_meta("가다면".as_bytes(), 0).is_none());
    assert!(go.find_at_with_meta("가리키는지".as_bytes(), 0).is_none());
    assert_eq!(
        do_it
            .find_at_with_meta("해가며".as_bytes(), 0)
            .unwrap()
            .span,
        0.."해가며".len()
    );
    assert!(remove.find_at_with_meta("빼놓을".as_bytes(), 0).is_some());
    let text = "걸어가십니까";
    let found = walk.find_at_with_meta(text.as_bytes(), 0).unwrap();
    assert_eq!(found.atoms[0].token, 0..text.len());
    assert_eq!(found.atoms[0].core, 0.."걸".len());
}

#[test]
fn any_attached_auxiliary_extends_only_a_verified_host() {
    let entries = [
        component_entry("찾아", "VV+EC", 0),
        component_entry("줘", "VX+EF", 0),
        component_entry("뒀", "VX+EP", 0),
        component_entry("거", "NNB", 0),
        component_entry("뒀기", "VX+EP+ETN", 0),
        component_entry("해", "NNG", 0),
        component_entry("해", "VV+EC", 0),
        component_entry("줬으면", "VX+EP+EC", 0),
        component_entry("해줬으면", "VV+EC+VX+EP+EC", 0),
        component_entry("해줬으면", "XSV+EC+VX+EP+EC", 0),
        component_entry("따라", "VV+EC", 0),
        component_entry("따라가", "VV", 0),
        component_entry("가", "VX", 0),
        component_entry("면", "EC", 0),
        component_entry("간", "VX+ETM", 0),
        component_entry("따라간", "VV+ETM", 0),
        component_entry("따라간", "VV+EC+VX+ETM", 0),
    ];
    let bytes = encode_component_resource([8; 32], &entries).unwrap();
    let resource = Arc::new(decode_component_resource("fixture", bytes, &[8; 32]).unwrap());
    for (host, word, expected_with_resource) in [
        ("찾아", "찾아줘", "찾아줘"),
        ("찾아", "찾아 줘", "찾아"),
        ("찾아", "찾아뒀", "찾아"),
        ("거", "거뒀기", "거"),
        ("해", "해줬으면", "해줬으면"),
        ("따라", "따라간", "따라간"),
        ("따라", "따라가면", "따라가면"),
    ] {
        let mut branch = predicate_branch(
            host,
            host.len(),
            ContinuationState::AOrEo,
            Arc::from([]),
            vec![origin(0, &["ending.aoeo"])],
        );
        branch.set_boundary(proof(false, false, false));
        let embedded = matcher(vec![atom(BoundaryPolicy::Any, vec![branch])], 24);
        let full = MorphMatcher::with_component_resource(
            Arc::clone(embedded.plan()),
            Arc::clone(&resource),
        )
        .unwrap();
        assert_eq!(
            embedded.find_span_at(word.as_bytes(), 0),
            Some(0..host.len())
        );
        let matched = full.find_at_with_meta(word.as_bytes(), 0).unwrap();
        assert_eq!(matched.span, 0..expected_with_resource.len());
        assert_eq!(matched.atoms[0].core, 0..host.len());
    }
}

#[test]
fn generated_auxiliary_does_not_reclassify_a_different_whole_predicate() {
    let entries = [
        component_entry("가", "VV", 0),
        component_entry("가진", "VV+ETM", 0),
    ];
    let bytes = encode_component_resource([9; 32], &entries).unwrap();
    let resource = Arc::new(decode_component_resource("fixture", bytes, &[9; 32]).unwrap());
    let matcher = structural_predicate_matcher_with_rules(
        "가",
        "가".len(),
        ContinuationState::AOrEo,
        rules(&["ending.auxiliary-jida", "ending.past-adnominal"]),
        vec![origin(0, &["ending.aoeo"])],
        predicate_analysis("가다", LexicalAlternation::Regular),
        resource,
    );

    assert!(matcher.find_at_with_meta("가진".as_bytes(), 0).is_none());
}

#[test]
fn generated_resultative_keeps_the_attested_host_boundary() {
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    let source = [9; 32];
    let entries = [
        component_entry("기울", "VV", 0),
        component_entry("울", "VV", 0),
        component_entry("어", "EC", 0),
        component_entry("졌다", "VX+EP+EF", 0),
    ];
    let bytes = encode_component_resource(source, &entries).unwrap();
    let resource = Arc::new(decode_component_resource("fixture", bytes, &source).unwrap());
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let text = "달이 기울어졌다. 누군가는 울어졌다.";
    for (query, expected) in [("v:울다", "울어졌다"), ("v:기울다", "기울어졌다")] {
        let plan = Arc::new(compile_query(query, &CompileOptions::default(), &analyzer).unwrap());
        let matcher = MorphMatcher::with_component_resource(plan, Arc::clone(&resource)).unwrap();
        let actual = matcher
            .find_all_with_meta(text.as_bytes())
            .into_iter()
            .map(|matched| &text[matched.span])
            .collect::<Vec<_>>();
        assert_eq!(actual, [expected], "{query}");
    }
}

#[test]
fn source_connective_supports_a_contracted_resultative_with_a_whole_analysis() {
    for (lemma, anchor, surface) in [
        ("이루다", "이뤄", "이뤄지고"),
        ("다루다", "다뤄", "다뤄지고"),
    ] {
        let entries = [
            component_entry(surface, "VV+EC", 0),
            component_entry(anchor, "VV+EC", 0),
        ];
        for (source_entries, expected) in [
            (&entries[..1], None),
            (&entries[..], Some(0..surface.len())),
        ] {
            let bytes = encode_component_resource([9; 32], source_entries).unwrap();
            let resource = Arc::new(decode_component_resource("fixture", bytes, &[9; 32]).unwrap());
            let matcher = structural_predicate_matcher_with_rules(
                anchor,
                anchor.len(),
                ContinuationState::AOrEo,
                rules(&["ending.auxiliary-jida", "ending.connective-go"]),
                vec![origin(0, &["contraction.u-eo", "ending.aoeo"])],
                predicate_analysis(lemma, LexicalAlternation::Regular),
                resource,
            );

            assert_eq!(
                matcher
                    .find_at_with_meta(surface.as_bytes(), 0)
                    .map(|matched| matched.span),
                expected,
                "{lemma} {surface}",
            );
        }
    }
}

#[test]
fn source_ending_surface_requires_a_licensed_eu_allomorph() {
    for surface in ["으니까", "으나", "으며", "으되", "음을"] {
        assert!(
            licensed_source_ending_surface(surface),
            "rejected {surface}"
        );
    }
    assert!(!licensed_source_ending_surface("으데"));
    assert!(licensed_source_ending_surface("었다"));
}

#[test]
fn smart_left_boundary_rejects_compounds_but_any_accepts_them() {
    let smart = matcher(
        vec![atom(
            BoundaryPolicy::Smart,
            vec![nominal_branch("권한", rules(&["particle.topic"]))],
        )],
        24,
    );
    assert!(
        smart
            .find_at_with_meta("사용자권한은".as_bytes(), 0)
            .is_none()
    );

    let mut branch = nominal_branch("권한", rules(&["particle.topic"]));
    branch.set_boundary(proof(false, false, false));
    let any = matcher(vec![atom(BoundaryPolicy::Any, vec![branch])], 24);
    let matched = any
        .find_at_with_meta("사용자권한은".as_bytes(), 0)
        .expect("any boundary should allow compound substrings");
    assert_eq!(matched.span.start, "사용자".len());
}

#[test]
fn adverb_consumes_a_complete_copula_suffix() {
    let matcher = matcher(
        vec![atom(
            BoundaryPolicy::Smart,
            vec![nominal_branch("제법", Arc::from([]))],
        )],
        24,
    );
    let matched = matcher
        .find_at_with_meta("제법이지만 부족하다.".as_bytes(), 0)
        .expect("adverb followed by a copula");
    assert_eq!(matched.span, 0.."제법이지만".len());
    assert!(
        matcher
            .find_at_with_meta("제법이지만도 부족하다.".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn structural_components_remain_possible_when_whole_analyses_compete() {
    let resource = Arc::new(component_resource());
    let accepted = component_matcher("권한", Arc::clone(&resource));
    let source_component = component_matcher("학교", resource);

    let matched = accepted
        .find_at_with_meta("사용자권한".as_bytes(), 0)
        .expect("structurally possible component path should match");
    assert_eq!(matched.span, "사용자".len().."사용자권한".len());
    assert!(
        source_component
            .find_at_with_meta("대학교".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn repeated_structural_contexts_preserve_each_absolute_span() {
    let matcher = component_matcher("학교", Arc::new(component_resource()));
    let text = "대학교 대학교 대학교 대학교";
    let expected = text
        .match_indices("학교")
        .map(|(start, token)| start..start + token.len())
        .collect::<Vec<_>>();

    assert_eq!(
        matcher
            .find_all_with_meta(text.as_bytes())
            .into_iter()
            .map(|matched| matched.span)
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn independent_nominals_survive_adjacent_determiner_analyses() {
    let resource = Arc::new(component_resource());
    let weekday = component_matcher("수", Arc::clone(&resource));
    let count = component_matcher("두", resource);
    for (matcher, text, expected) in [
        (&weekday, "수, 목", Some(0.."수".len())),
        (&weekday, "수·목", Some(0.."수".len())),
        (&weekday, "수 시간", Some(0.."수".len())),
        (&count, "두 사람", Some(0.."두".len())),
    ] {
        let actual = matcher
            .find_all_with_meta(text.as_bytes())
            .into_iter()
            .map(|matched| matched.span)
            .collect::<Vec<_>>();
        assert_eq!(actual, Vec::from_iter(expected), "{text}");
    }
}

#[test]
fn nominal_component_search_respects_written_word_boundaries() {
    let matcher = component_matcher("사과", Arc::new(component_resource()));

    for (text, expected) in [
        // The unspaced input licenses both resource paths; record its raw range.
        ("역사과목을 선택했다.", Some(3..9)),
        ("역사 과목을 선택했다.", None),
        ("역 사과 목을 선택했다.", Some(4..10)),
    ] {
        let actual = matcher
            .find_all_with_meta(text.as_bytes())
            .into_iter()
            .map(|matched| matched.span)
            .collect::<Vec<_>>();
        assert_eq!(actual, Vec::from_iter(expected), "{text}");
    }
}

#[test]
fn structural_component_support_does_not_depend_on_word_cost() {
    let resource = Arc::new(component_resource());
    let within = component_matcher("안", Arc::clone(&resource));
    let over = component_matcher("밖", resource);

    assert!(within.find_at_with_meta("경계안".as_bytes(), 0).is_some());
    assert!(over.find_at_with_meta("경계밖".as_bytes(), 0).is_some());
}

#[test]
fn registered_context_surface_preserves_the_raw_component_decision() {
    let matcher = component_matcher("매", Arc::new(component_resource()));

    assert!(matcher.find_at_with_meta("매일".as_bytes(), 0).is_none());
}

#[test]
fn exact_structural_token_graph_is_prepared_without_covering_larger_tokens() {
    let matcher = component_matcher_with_analysis(
        "매일",
        non_predicate_analysis("매일", CoarsePos::Adverb, FinePos::GeneralAdverb),
        Arc::new(component_resource()),
    );

    assert_eq!(
        matcher.prepared_exact_tokens.preparation_state("매일"),
        Some(None)
    );
    assert_eq!(
        matcher.prepared_exact_tokens.preparation_state("매일가"),
        None
    );
    assert_eq!(matcher.find_all_with_meta("매일 매일".as_bytes()).len(), 2);
    assert_eq!(
        matcher.prepared_exact_tokens.preparation_state("매일"),
        Some(Some(true))
    );
    assert!(matcher.find_all_with_meta("매일가".as_bytes()).is_empty());
}

#[test]
fn exact_structural_token_graph_is_published_once_for_concurrent_searches() {
    let matcher = Arc::new(component_matcher_with_analysis(
        "매일",
        non_predicate_analysis("매일", CoarsePos::Adverb, FinePos::GeneralAdverb),
        Arc::new(component_resource()),
    ));

    std::thread::scope(|scope| {
        let handles = (0..8)
            .map(|_| {
                let matcher = Arc::clone(&matcher);
                scope.spawn(move || matcher.find_all_with_meta("매일 매일".as_bytes()).len())
            })
            .collect::<Vec<_>>();
        for handle in handles {
            assert_eq!(handle.join().expect("structural search must not panic"), 2);
        }
    });

    assert_eq!(
        matcher.prepared_exact_tokens.preparation_state("매일"),
        Some(Some(true))
    );
}

#[test]
fn exact_structural_token_preparation_is_bounded_by_plan_program_count() {
    let branches = (0..=super::exact_token_graphs::MAX_PREPARED_EXACT_TOKEN_PROGRAMS)
        .map(|_| {
            let mut branch = exact_branch("공유", true);
            mark_structural(&mut branch);
            branch
        })
        .collect();
    let matcher = contextual_matcher(branches, Arc::new(component_resource()));

    assert!(matcher.prepared_exact_tokens.is_empty());
}

#[test]
fn exact_component_accepts_pronoun_numeral_and_determiner_spans() {
    let resource = Arc::new(component_resource());
    let pronoun = component_matcher_with_analysis(
        "자기",
        non_predicate_analysis("자기", CoarsePos::Pronoun, FinePos::Pronoun),
        Arc::clone(&resource),
    );
    let numeral = component_matcher_with_analysis(
        "둘",
        non_predicate_analysis("둘", CoarsePos::Numeral, FinePos::Numeral),
        Arc::clone(&resource),
    );
    let determiner = component_matcher_with_analysis(
        "두",
        non_predicate_analysis("두", CoarsePos::Determiner, FinePos::Determiner),
        resource,
    );

    assert!(
        pronoun
            .find_at_with_meta("자기견해".as_bytes(), 0)
            .is_some()
    );
    assert!(numeral.find_at_with_meta("둘다".as_bytes(), 0).is_some());
    assert!(
        determiner
            .find_at_with_meta("두사람".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn component_context_without_a_resource_is_a_build_error() {
    let mut branch = exact_branch("일", false);
    mark_structural(&mut branch);
    let plan = Arc::new(QueryPlan {
        raw_query: "test".into(),
        explicit_literal: false,
        atoms: vec![atom(BoundaryPolicy::Smart, vec![branch])],
        composition: QueryComposition::Phrase,
        graph: None,
        phrase_policy: PhrasePolicy { max_gap: 24 },
        normalization: kfind_query::NormalizationMode::Nfc,
        limits: PlanLimits::default(),
        diagnostics: Vec::new(),
        particle_allomorphs: Arc::from([]),
        particle_transitions: Arc::from([]),
        auxiliary_particle_rules: Arc::from([]),
        predicate_ending_initial_particle_rules: Arc::from([]),
        estimated_matcher_bytes: 0,
    });

    let error = MorphMatcher::new(plan).expect_err("component context must require a resource");
    assert!(matches!(
        error,
        MorphMatcherBuildError::ComponentResourceRequired
    ));
}

#[test]
fn unresolved_homograph_without_sentence_context_remains_recall_first() {
    let mut branch = exact_branch("일", false);
    mark_structural(&mut branch);
    let matcher = contextual_matcher(vec![branch], Arc::new(component_resource()));

    assert!(matcher.find_at_with_meta("매일".as_bytes(), 0).is_some());
    assert!(matcher.find_at_with_meta("일".as_bytes(), 0).is_some());
    assert!(matcher.find_at_with_meta("교사일".as_bytes(), 0).is_some());
    assert!(matcher.find_at_with_meta("학생일".as_bytes(), 0).is_some());
    assert!(matcher.find_at_with_meta("책일".as_bytes(), 0).is_some());
}

#[test]
fn unresolved_homograph_preserves_all_query_branches() {
    let mut predicate = exact_branch("일", false);
    mark_structural(&mut predicate);
    let mut exact = exact_branch("일", false);
    exact.origins = vec![origin(1, &[])];
    let matcher = contextual_matcher(vec![predicate, exact], Arc::new(component_resource()));

    let matched = matcher
        .find_at_with_meta("매일".as_bytes(), 0)
        .expect("the non-predicate query branch should remain");
    assert_eq!(
        matched.atoms[0].origins,
        vec![origin(0, &[]), origin(1, &[])]
    );
}

#[test]
fn any_boundary_keeps_the_same_copula_candidate() {
    let mut branch = exact_branch("일", false);
    branch.set_boundary(proof(false, false, false));
    let matcher = matcher(vec![atom(BoundaryPolicy::Any, vec![branch])], 24);

    assert!(matcher.find_at_with_meta("매일".as_bytes(), 0).is_some());
}

#[test]
fn nominal_component_does_not_bypass_a_rejected_particle_allomorph() {
    let matcher = component_matcher("권한", Arc::new(component_resource()));

    assert!(
        matcher
            .find_at_with_meta("사용자권한는".as_bytes(), 0)
            .is_none()
    );
    assert!(
        matcher
            .find_at_with_meta("사용자권한는관리".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn acronym_nominal_component_keeps_all_complete_noun_ranges() {
    let matcher = component_matcher_with_particle_rules(
        "권한",
        rules(&["particle.topic", "particle.additive"]),
        Arc::new(component_resource()),
    );
    let found = |text: &str| {
        matcher
            .find_all_with_meta(text.as_bytes())
            .into_iter()
            .map(|matched| matched.span)
            .collect::<Vec<_>>()
    };

    assert_eq!(found("IAM권한은 추가 권한도 포함한다."), [3..12, 20..29]);
    // An invalid topic allomorph cannot be accepted at the script boundary.
    assert!(found("IAM권한는 필수다.").is_empty());
}

#[test]
fn nominal_host_can_precede_a_complete_copula_suffix() {
    let resource = Arc::new(component_resource());
    let result = component_matcher("결과", Arc::clone(&resource));
    let solid = component_matcher("고체", Arc::clone(&resource));
    let university = component_matcher("대학", resource);

    assert!(result.find_at_with_meta("결과이다".as_bytes(), 0).is_some());
    assert!(solid.find_at_with_meta("고체이긴".as_bytes(), 0).is_some());
    for text in ["결과다", "결과였다", "결과였고", "결과여서"] {
        assert!(
            result.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "{text}"
        );
    }
    for text in ["결과이", "결과였"] {
        assert!(
            result.find_at_with_meta(text.as_bytes(), 0).is_none(),
            "{text}"
        );
    }
    for text in ["대학다", "대학였다", "대학여서"] {
        assert!(
            university.find_at_with_meta(text.as_bytes(), 0).is_none(),
            "{text}"
        );
    }
}

#[test]
fn verified_particle_chains_can_precede_complete_copula_suffixes() {
    let matcher = component_matcher_with_particle_rules(
        "대학",
        rules(&["particle.restrictive.ppun", "particle.only"]),
        Arc::new(component_resource()),
    );

    for text in ["대학뿐이다", "대학뿐인", "대학뿐만이다"] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "{text}"
        );
    }
    for text in ["대학뿐이", "대학뿐여서", "대학뿐이다른", "대학뿐도만이다"] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
            "{text}"
        );
    }
}

#[test]
fn quantity_reading_does_not_exclude_a_verified_nominal_particle_chain() {
    let entries = [
        component_entry("두", "MM", 0),
        component_entry("시간", "NNBC", 0),
        component_entry("정", "NNG", 0),
        component_entry("정도", "NNG", 0),
        component_entry("도", "JX", 0),
    ];
    let bytes = encode_component_resource([7; 32], &entries).unwrap();
    let resource = Arc::new(decode_component_resource("fixture", bytes, &[7; 32]).unwrap());
    let matcher =
        component_matcher_with_particle_rules("정", rules(&["particle.additive"]), resource);
    let cases = [
        // A duration can modify the predicate while 정도 is its additive-marked subject.
        ("두 시간 정도 울었다.", Some(11..17)),
        ("두 시간 정도 걸렸다.", Some(11..17)),
        ("두 시간\n정도 들 만큼 오래 이야기했다.", Some(11..17)),
        ("두\n시간 정도 걸렸다.", Some(11..17)),
        ("두 시간, 정도 들 만큼 오래 이야기했다.", Some(12..18)),
    ];

    for (text, expected) in cases {
        let matches = matcher.find_all_with_meta(text.as_bytes());
        let ranges = matches
            .into_iter()
            .map(|matched| matched.atoms[0].token.clone())
            .collect::<Vec<_>>();
        assert_eq!(ranges, expected.as_slice(), "{text:?}");
    }
}

#[test]
fn overlapping_anchors_select_leftmost_longest_verified_token() {
    let mut short = exact_branch("가", false);
    short.set_boundary(proof(false, false, true));
    let mut long = exact_branch("가가", false);
    long.set_boundary(proof(false, false, false));
    let branches = vec![short, long];
    let matcher = matcher(vec![atom(BoundaryPolicy::Any, branches)], 24);

    let matched = matcher
        .find_at_with_meta("가가가".as_bytes(), 0)
        .expect("overlapping anchors should match");
    assert_eq!(matched.span, 0.."가가".len());
    assert_eq!(matcher.find_all_with_meta("가가가".as_bytes()).len(), 2);
}

#[test]
fn repeated_single_atom_matches_advance_without_changing_leftmost_longest() {
    let mut short = exact_branch("가", false);
    short.set_boundary(proof(false, false, true));
    let mut long = exact_branch("가가", false);
    long.set_boundary(proof(false, false, false));
    let matcher = matcher(vec![atom(BoundaryPolicy::Any, vec![short, long])], 24);
    let text = "가가 ".repeat(2_048);

    let matches = matcher.find_all_with_meta(text.as_bytes());

    assert_eq!(matches.len(), 2_048);
    assert!(
        matches
            .iter()
            .all(|matched| matched.span.len() == "가가".len())
    );
}

#[test]
fn verification_counters_treat_accepted_components_as_verified_programs() {
    let mut contextual = nominal_branch("학교", rules(&["particle.topic"]));
    mark_structural(&mut contextual);
    let mut atom = atom(BoundaryPolicy::Smart, vec![contextual]);
    atom.analyses.push(nominal_analysis("학교"));
    materialize_structural_programs(&mut atom);
    let plan = QueryPlan {
        raw_query: "학교".into(),
        explicit_literal: false,
        atoms: vec![atom],
        composition: QueryComposition::Phrase,
        graph: None,
        phrase_policy: PhrasePolicy { max_gap: 24 },
        normalization: kfind_query::NormalizationMode::Nfc,
        limits: PlanLimits::default(),
        diagnostics: Vec::new(),
        particle_allomorphs: Arc::from([]),
        particle_transitions: Arc::from([]),
        auxiliary_particle_rules: Arc::from([]),
        predicate_ending_initial_particle_rules: Arc::from([]),
        estimated_matcher_bytes: 0,
    };
    let matcher =
        MorphMatcher::with_component_resource(Arc::new(plan), Arc::new(component_resource()))
            .unwrap();

    assert_eq!(
        matcher.verification_counters("대학교는 학교는".as_bytes()),
        VerificationCounters {
            raw_anchor_hits: 2,
            verified_program_hits: 2,
            structural_candidate_hits: 0,
            unique_structural_windows: 0,
        }
    );
}

#[test]
fn identical_verified_spans_merge_origins_independent_of_branch_order() {
    let mut first = exact_branch("권한", true);
    first.origins = vec![origin(1, &["source.b"]), origin(0, &["source.a"])];
    let mut second = first.clone();
    second.origins = vec![origin(0, &["source.a"]), origin(2, &["source.c"])];
    let matcher = matcher(vec![atom(BoundaryPolicy::Smart, vec![first, second])], 24);

    let matched = matcher.find_at_with_meta("권한".as_bytes(), 0).unwrap();
    assert_eq!(
        matched.atoms[0]
            .origins
            .iter()
            .map(|origin| origin.analysis_index)
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
}

#[test]
fn a_terminal_boundary_violation_does_not_remove_an_independent_match() {
    let mut branch = exact_branch("오리", false);
    branch.set_boundary(proof(true, false, false));
    let nominal = origin(0, &[]);
    let prospective = origin(1, &["ending.prospective-final"]);
    branch.origins = vec![nominal.clone(), prospective.clone()];
    let input = "오리구이";
    let with_nominal = matcher(vec![atom(BoundaryPolicy::Smart, vec![branch.clone()])], 24);
    let span = 0.."오리".len();
    let matched = with_nominal.find_at_with_meta(input.as_bytes(), 0).unwrap();
    assert_eq!(matched.span, span);
    assert_eq!(matched.atoms[0].origins, [nominal]);
    assert_eq!(with_nominal.find_span_at(input.as_bytes(), 0), Some(span));

    branch.origins = vec![prospective];
    let terminal_only = matcher(vec![atom(BoundaryPolicy::Smart, vec![branch])], 24);
    assert_eq!(terminal_only.find_span_at(input.as_bytes(), 0), None);
    assert!(
        terminal_only
            .find_at_with_meta(input.as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn phrase_join_preserves_order_and_unicode_scalar_gap() {
    let first = atom(
        BoundaryPolicy::Smart,
        vec![nominal_branch("권한", rules(&["particle.object"]))],
    );
    let second = atom(BoundaryPolicy::Smart, vec![exact_branch("검증했다", true)]);
    let text = "권한을 먼저 검증했다";

    let too_narrow = matcher(vec![first.clone(), second.clone()], 3);
    assert!(too_narrow.find_at_with_meta(text.as_bytes(), 0).is_none());

    let matcher = matcher(vec![first, second], 4);
    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("phrase should join in atom order");
    assert_eq!(matched.atoms.len(), 2);
    assert_eq!(matched.span, 0..text.len());
    assert!(
        matcher
            .find_at_with_meta("검증했다 권한을".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn phrase_find_all_selects_non_overlapping_matches_in_order() {
    let first = atom(BoundaryPolicy::Smart, vec![exact_branch("권한", true)]);
    let second = atom(BoundaryPolicy::Smart, vec![exact_branch("검증", true)]);
    let matcher = matcher(vec![first, second], 1);
    let text = "권한 검증 권한 검증";

    let matches = matcher.find_all_with_meta(text.as_bytes());

    assert_eq!(matches.len(), 2);
    assert_eq!(&text[matches[0].span.clone()], "권한 검증");
    assert_eq!(&text[matches[1].span.clone()], "권한 검증");
    assert!(matches[0].span.end <= matches[1].span.start);
}

#[test]
fn phrase_find_all_applies_the_match_limit_during_selection() {
    let first = atom(BoundaryPolicy::Smart, vec![exact_branch("권한", true)]);
    let second = atom(BoundaryPolicy::Smart, vec![exact_branch("검증", true)]);
    let matcher = matcher(vec![first, second], 1);
    let text = "권한 검증 권한 검증";

    let error = matcher
        .find_all_with_meta_limit(text.as_bytes(), 1)
        .unwrap_err();

    assert_eq!(error.limit(), 1);
}

#[test]
fn phrase_find_all_bounds_repeated_span_combinations() {
    let mut repeated_branch = exact_branch("가", false);
    repeated_branch.set_boundary(proof(false, false, true));
    let repeated_atom = atom(BoundaryPolicy::Any, vec![repeated_branch]);
    let matcher = matcher(vec![repeated_atom; 8], 128);
    let text = "가".repeat(128);

    let matches = matcher.find_all_with_meta(text.as_bytes());

    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].span, 0..text.len());
    assert_eq!(matches[0].atoms.len(), 8);
}

#[test]
fn phrase_join_ignores_invalid_utf8_outside_the_candidate_range() {
    let first = atom(
        BoundaryPolicy::Smart,
        vec![nominal_branch("권한", rules(&["particle.object"]))],
    );
    let second = atom(BoundaryPolicy::Smart, vec![exact_branch("검증했다", true)]);
    let matcher = matcher(vec![first, second], 4);
    let mut bytes = b"prefix".to_vec();
    bytes.push(0xff);
    let phrase_start = bytes.len();
    bytes.extend_from_slice(" 권한을 먼저 검증했다 suffix".as_bytes());
    bytes.push(0xfe);

    let matched = matcher
        .find_at_with_meta(&bytes, 0)
        .expect("invalid bytes outside the phrase must not suppress the match");
    assert_eq!(
        matched.span,
        phrase_start + " ".len()..phrase_start + " 권한을 먼저 검증했다".len()
    );
}

#[test]
fn phrase_join_does_not_cross_an_invalid_utf8_gap() {
    let first = atom(
        BoundaryPolicy::Smart,
        vec![nominal_branch("권한", rules(&["particle.object"]))],
    );
    let second = atom(BoundaryPolicy::Smart, vec![exact_branch("검증했다", true)]);
    let matcher = matcher(vec![first, second], 24);
    let mut bytes = "권한을 ".as_bytes().to_vec();
    bytes.push(0xff);
    bytes.extend_from_slice(" 검증했다".as_bytes());

    assert!(matcher.find_at_with_meta(&bytes, 0).is_none());
}

#[test]
fn grep_matcher_adapter_returns_verified_token_range() {
    let matcher = matcher(
        vec![atom(
            BoundaryPolicy::Smart,
            vec![nominal_branch("사용자", rules(&["particle.topic"]))],
        )],
        24,
    );

    let matched = Matcher::find(&matcher, "사용자는".as_bytes())
        .unwrap()
        .expect("grep matcher should find a token");
    assert_eq!((matched.start(), matched.end()), (0, "사용자는".len()));
}

#[test]
fn span_only_search_matches_the_metadata_range() {
    let matcher = matcher(
        vec![atom(
            BoundaryPolicy::Smart,
            vec![nominal_branch("사용자", rules(&["particle.topic"]))],
        )],
        24,
    );
    let text = "사용자는".as_bytes();

    let span = matcher.find_span_at(text, 0).expect("span-only match");
    let matched = matcher.find_at_with_meta(text, 0).expect("metadata match");

    assert_eq!(span, matched.span);
    assert!(!matched.atoms[0].origins.is_empty());
}

#[test]
fn grep_matcher_advertises_raw_anchor_candidates_for_line_local_plans() {
    let matcher = matcher(
        vec![atom(
            BoundaryPolicy::Smart,
            vec![exact_branch("권한", true)],
        )],
        24,
    );
    let text = "사용자권한\n권한";

    assert_eq!(
        Matcher::line_terminator(&matcher),
        Some(LineTerminator::byte(b'\n'))
    );
    assert!(matches!(
        Matcher::find_candidate_line(&matcher, text.as_bytes()).unwrap(),
        Some(LineMatchKind::Candidate(at)) if at == "사용자".len()
    ));
    assert!(
        Matcher::find(&matcher, "사용자권한".as_bytes())
            .unwrap()
            .is_none()
    );
    assert!(
        Matcher::find(&matcher, "권한".as_bytes())
            .unwrap()
            .is_some()
    );
}

#[test]
fn grep_matcher_requires_every_phrase_atom_on_the_same_candidate_line() {
    let matcher = matcher(
        vec![
            atom(BoundaryPolicy::Any, vec![exact_branch("권한", true)]),
            atom(BoundaryPolicy::Any, vec![exact_branch("검증", true)]),
        ],
        24,
    );
    let missing_per_line = "권한 권한\n검증 검증";
    assert!(
        Matcher::find_candidate_line(&matcher, missing_per_line.as_bytes())
            .unwrap()
            .is_none()
    );

    let candidate = "권한 권한\n검증 권한";
    assert!(matches!(
        Matcher::find_candidate_line(&matcher, candidate.as_bytes()).unwrap(),
        Some(LineMatchKind::Candidate(at)) if at == "권한 권한\n".len()
    ));
}

#[test]
fn grep_matcher_keeps_newline_literal_plans_on_the_safe_path() {
    let matcher = matcher(
        vec![atom(
            BoundaryPolicy::Any,
            vec![exact_branch("권한\n검증", false)],
        )],
        24,
    );

    assert_eq!(Matcher::line_terminator(&matcher), None);
}

#[test]
fn malformed_neighbors_do_not_panic_or_extend_the_match() {
    let matcher = matcher(
        vec![atom(
            BoundaryPolicy::Token,
            vec![exact_branch("권한", true)],
        )],
        24,
    );
    let bytes = [0xff, 0xea, 0xb6, 0x8c, 0xed, 0x95, 0x9c, 0xff];

    let matched = matcher.find_at_with_meta(&bytes, 0).unwrap();
    assert_eq!(matched.span, 1..7);
}

#[test]
fn nfd_branches_verify_nfc_morphology_and_preserve_original_offsets() {
    let predicate_anchor = "걸었".nfd().collect::<String>();
    let predicate_core_len = "걸".nfd().collect::<String>().len();
    let predicate = predicate_branch(
        &predicate_anchor,
        predicate_core_len,
        ContinuationState::Past,
        rules(&["ending.polite-declarative"]),
        vec![origin(0, &["ending.past"])],
    );
    let predicate_matcher = matcher(vec![atom(BoundaryPolicy::Smart, vec![predicate])], 24);
    let text = "걸었습니다".nfd().collect::<String>();
    let matched = predicate_matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("NFD predicate should use NFC rule tables");
    assert_eq!(matched.span, 0..text.len());

    let nominal_anchor = "사용자".nfd().collect::<String>();
    let nominal = nominal_branch(
        &nominal_anchor,
        rules(&["particle.dative", "particle.plural"]),
    );
    let matcher = matcher(vec![atom(BoundaryPolicy::Smart, vec![nominal])], 24);
    let text = "사용자들에게".nfd().collect::<String>();
    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("NFD particle chain should use NFC rule tables");
    assert_eq!(matched.span, 0..text.len());
    assert_eq!(matched.atoms[0].core.end, nominal_anchor.len());
}

#[test]
fn exact_nfd_branch_preserves_the_compiled_anchor_span() {
    let anchor = "권한".nfd().collect::<String>();
    let matcher = matcher(
        vec![atom(
            BoundaryPolicy::Smart,
            vec![exact_branch(&anchor, true)],
        )],
        24,
    );
    let text = "권한 확인".nfd().collect::<String>();

    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("exact NFD anchor should match without extending the token");

    assert_eq!(matched.span, 0..anchor.len());
}

#[test]
fn contracted_vowel_environment_checks_left_context_without_lemma_special_cases() {
    let mut branch = predicate_branch(
        "여서",
        "여".len(),
        ContinuationState::Terminal,
        rules(&[]),
        vec![origin(0, &["lexical.copula", "ending.aoeo-seo"])],
    );
    let CandidateConsumption::PredicateContinuation { left_context, .. } = &mut branch.consumption
    else {
        unreachable!("predicate branch helper returned another verifier")
    };
    *left_context = CandidateLeftContext::ContractedAfterVowel {
        uncontracted_prefix: "이".into(),
    };
    let matcher = matcher(vec![atom(BoundaryPolicy::Smart, vec![branch])], 24);

    assert!(
        matcher
            .find_at_with_meta("학교여서".as_bytes(), 0)
            .is_some()
    );
    assert!(
        matcher
            .find_at_with_meta("학생이여서".as_bytes(), 0)
            .is_none()
    );
    assert!(matcher.find_at_with_meta("여서".as_bytes(), 0).is_none());

    let mut malformed = vec![0xff];
    malformed.extend_from_slice("학교여서".as_bytes());
    assert!(matcher.find_at_with_meta(&malformed, 0).is_some());
}

fn matcher(atoms: Vec<AtomPlan>, max_gap: usize) -> MorphMatcher {
    MorphMatcher::new(Arc::new(QueryPlan {
        raw_query: "test".into(),
        explicit_literal: false,
        atoms,
        composition: QueryComposition::Phrase,
        graph: None,
        phrase_policy: PhrasePolicy { max_gap },
        normalization: kfind_query::NormalizationMode::Nfc,
        limits: PlanLimits::default(),
        diagnostics: Vec::new(),
        particle_allomorphs: Arc::from([]),
        particle_transitions: Arc::from([]),
        auxiliary_particle_rules: Arc::from([]),
        predicate_ending_initial_particle_rules: Arc::from([]),
        estimated_matcher_bytes: 0,
    }))
    .unwrap()
}

fn component_matcher(anchor: &str, resource: Arc<ComponentResource>) -> MorphMatcher {
    component_matcher_with_analysis(anchor, nominal_analysis(anchor), resource)
}

fn component_matcher_with_analysis(
    anchor: &str,
    analysis: Analysis,
    resource: Arc<ComponentResource>,
) -> MorphMatcher {
    component_matcher_with_analysis_and_particle_rules(anchor, analysis, Arc::from([]), resource)
}

fn component_matcher_with_particle_rules(
    anchor: &str,
    allowed_rule_ids: Arc<[RuleId]>,
    resource: Arc<ComponentResource>,
) -> MorphMatcher {
    component_matcher_with_analysis_and_particle_rules(
        anchor,
        nominal_analysis(anchor),
        allowed_rule_ids,
        resource,
    )
}

fn component_matcher_with_analysis_and_particle_rules(
    anchor: &str,
    analysis: Analysis,
    allowed_rule_ids: Arc<[RuleId]>,
    resource: Arc<ComponentResource>,
) -> MorphMatcher {
    let mut branch = if matches!(&analysis.morphology, Morphology::Nominal(_)) {
        nominal_branch(anchor, allowed_rule_ids)
    } else {
        exact_branch(anchor, true)
    };
    mark_structural(&mut branch);
    let mut atom = atom(BoundaryPolicy::Smart, vec![branch]);
    atom.analyses.push(analysis);
    materialize_structural_programs(&mut atom);
    let plan = QueryPlan {
        raw_query: anchor.into(),
        explicit_literal: false,
        atoms: vec![atom],
        composition: QueryComposition::Phrase,
        graph: None,
        phrase_policy: PhrasePolicy { max_gap: 24 },
        normalization: kfind_query::NormalizationMode::Nfc,
        limits: PlanLimits::default(),
        diagnostics: Vec::new(),
        particle_allomorphs: Arc::from([]),
        particle_transitions: Arc::from([
            ParticleTransition::new(
                "particle.restrictive.ppun",
                vec![RuleId::from("particle.only")].into_boxed_slice(),
            ),
            ParticleTransition::new("particle.only", Vec::<RuleId>::new().into_boxed_slice()),
        ]),
        auxiliary_particle_rules: Arc::from([]),
        predicate_ending_initial_particle_rules: Arc::from([]),
        estimated_matcher_bytes: 0,
    };
    MorphMatcher::with_component_resource(Arc::new(plan), resource).unwrap()
}

fn contextual_matcher(
    branches: Vec<CandidateProgram>,
    resource: Arc<ComponentResource>,
) -> MorphMatcher {
    let mut query_atom = atom(BoundaryPolicy::Smart, branches);
    query_atom.analyses = vec![
        non_predicate_analysis("이다", CoarsePos::Adjective, FinePos::Copula),
        nominal_analysis("일"),
    ];
    materialize_structural_programs(&mut query_atom);
    let plan = QueryPlan {
        raw_query: "test".into(),
        atoms: vec![query_atom],
        explicit_literal: false,
        composition: QueryComposition::Phrase,
        graph: None,
        phrase_policy: PhrasePolicy { max_gap: 24 },
        normalization: kfind_query::NormalizationMode::Nfc,
        limits: PlanLimits::default(),
        diagnostics: Vec::new(),
        particle_allomorphs: Arc::from([]),
        particle_transitions: Arc::from([]),
        auxiliary_particle_rules: Arc::from([]),
        predicate_ending_initial_particle_rules: Arc::from([]),
        estimated_matcher_bytes: 0,
    };
    MorphMatcher::with_component_resource(Arc::new(plan), resource).unwrap()
}

fn structural_predicate_matcher(
    anchor: &str,
    core_len: usize,
    continuation: ContinuationState,
    origins: Vec<Origin>,
    analysis: Analysis,
    resource: Arc<ComponentResource>,
) -> MorphMatcher {
    structural_predicate_matcher_with_rules(
        anchor,
        core_len,
        continuation,
        Arc::from([]),
        origins,
        analysis,
        resource,
    )
}

fn structural_predicate_matcher_with_rules(
    anchor: &str,
    core_len: usize,
    continuation: ContinuationState,
    allowed_rule_ids: Arc<[RuleId]>,
    origins: Vec<Origin>,
    analysis: Analysis,
    resource: Arc<ComponentResource>,
) -> MorphMatcher {
    let mut branch = predicate_branch(anchor, core_len, continuation, allowed_rule_ids, origins);
    mark_structural(&mut branch);
    let mut query_atom = atom(BoundaryPolicy::Smart, vec![branch]);
    query_atom.analyses.push(analysis);
    materialize_structural_programs(&mut query_atom);
    let plan = QueryPlan {
        raw_query: "test".into(),
        atoms: vec![query_atom],
        explicit_literal: false,
        composition: QueryComposition::Phrase,
        graph: None,
        phrase_policy: PhrasePolicy { max_gap: 24 },
        normalization: kfind_query::NormalizationMode::Nfc,
        limits: PlanLimits::default(),
        diagnostics: Vec::new(),
        particle_allomorphs: Arc::from([]),
        particle_transitions: Arc::from([]),
        auxiliary_particle_rules: Arc::from([]),
        predicate_ending_initial_particle_rules: Arc::from([]),
        estimated_matcher_bytes: 0,
    };
    MorphMatcher::with_component_resource(Arc::new(plan), resource).unwrap()
}

fn nominal_analysis(lemma: &str) -> Analysis {
    Analysis {
        lemma: lemma.into(),
        coarse_pos: CoarsePos::Noun,
        fine_pos: FinePos::CommonNoun,
        morphology: Morphology::Nominal(NominalMorphology::default()),
        source: AnalysisSource::Forced,
    }
}

fn non_predicate_analysis(lemma: &str, coarse_pos: CoarsePos, fine_pos: FinePos) -> Analysis {
    Analysis {
        lemma: lemma.into(),
        coarse_pos,
        fine_pos,
        morphology: if matches!(coarse_pos, CoarsePos::Pronoun | CoarsePos::Numeral) {
            Morphology::Nominal(NominalMorphology::default())
        } else {
            Morphology::Exact
        },
        source: AnalysisSource::Forced,
    }
}

fn predicate_analysis(lemma: &str, alternation: LexicalAlternation) -> Analysis {
    Analysis {
        lemma: lemma.into(),
        coarse_pos: CoarsePos::Verb,
        fine_pos: FinePos::Verb,
        morphology: Morphology::Predicate(PredicateEntry::new(
            lemma,
            PredicatePos::Verb,
            alternation,
        )),
        source: AnalysisSource::Forced,
    }
}

fn component_resource() -> ComponentResource {
    let entries = [
        component_entry("사용자", "NNG", -5_000),
        component_entry("권한", "NNG", -5_000),
        component_entry("사용자권한", "NNG", 5_000),
        component_entry("대", "XPN", 5_000),
        component_entry("학교", "NNG", 5_000),
        component_expression_entry("대학교", "XPN+NNG", "대/XPN/*+학교/NNG/*", -5_000),
        component_entry("역", "NNG", 5_000),
        component_entry("목", "NNG", 5_000),
        component_entry("수", "NNG", 0),
        component_entry("수", "MM", 0),
        component_entry("시간", "NNBC", 0),
        component_entry("역사", "NNG", -5_000),
        component_entry("사과", "NNG", 5_000),
        component_entry("과목", "NNG", -5_000),
        component_entry("역사과목", "NNG", -5_000),
        component_entry("을", "JKO", 0),
        component_entry("매", "NNG", 500),
        component_entry("일", "VCP", 500),
        component_entry("매일", "MAG", 0),
        component_entry("교사", "NNG", -5_000),
        component_entry("학생", "NNG", -5_000),
        component_entry("책", "NNG", -5_000),
        component_entry("학생일", "NNG+VCP+ETM", -5_000),
        component_entry("는", "JX", 0),
        component_entry("는관리", "NNG", -5_000),
        component_entry("자기", "NP", -5_000),
        component_entry("견해", "NNG", -5_000),
        component_entry("둘", "NR", -5_000),
        component_entry("다", "MAG", -5_000),
        component_entry("두", "MM", -5_000),
        component_entry("두", "NNG", 0),
        component_entry("사람", "NNG", -5_000),
        component_entry("경계", "NNG", 0),
        component_entry("안", "NNG", 1_500),
        component_entry("밖", "NNG", 1_501),
        component_entry("경계안", "NNG", 0),
        component_entry("경계밖", "NNG", 0),
        component_entry("결과", "NNG", 0),
        component_entry("고체", "NNG", 0),
        component_entry("대학", "NNG", 0),
        component_entry("이", "VCP", 0),
        component_entry("다", "EF", 0),
        component_entry("긴", "ETN+JX", 0),
    ];
    let bytes = encode_component_resource([7; 32], &entries).unwrap();
    decode_component_resource("fixture", bytes, &[7; 32]).unwrap()
}

fn component_entry(surface: &str, pos: &str, word_cost: i32) -> MecabSourceMorphologyEntry {
    component_expression_entry(surface, pos, "*", word_cost)
}

fn component_expression_entry(
    surface: &str,
    pos: &str,
    expression: &str,
    word_cost: i32,
) -> MecabSourceMorphologyEntry {
    MecabSourceMorphologyEntry {
        surface: surface.to_owned(),
        pos: pos.to_owned(),
        left_id: 1,
        right_id: 1,
        word_cost,
        analysis_type: "*".to_owned(),
        start_pos: "*".to_owned(),
        end_pos: "*".to_owned(),
        expression: expression.to_owned(),
    }
}

fn atom(boundary: BoundaryPolicy, branches: Vec<CandidateProgram>) -> AtomPlan {
    AtomPlan {
        analyses: Vec::new(),
        programs: branches,
        boundary,
    }
}

fn exact_branch(anchor: &str, require_left: bool) -> CandidateProgram {
    let boundary = proof(require_left, true, anchor.chars().count() == 1);
    CandidateProgram {
        anchor: anchor.as_bytes().into(),
        consumption: CandidateConsumption::Anchor,
        core_mapping: CoreMapping::WholeAnchor,
        origins: vec![origin(0, &[])],
        decision: CandidateDecision::Boundary(boundary),
    }
}

fn nominal_branch(anchor: &str, allowed_rule_ids: Arc<[RuleId]>) -> CandidateProgram {
    let boundary = proof(true, true, anchor.chars().count() == 1);
    CandidateProgram {
        anchor: anchor.as_bytes().into(),
        consumption: CandidateConsumption::NominalParticleChain {
            initial_allowed_rule_ids: Arc::clone(&allowed_rule_ids),
            allowed_rule_ids,
            blocked_rule_ids: Arc::from([]),
        },
        core_mapping: CoreMapping::WholeAnchor,
        origins: vec![origin(0, &[])],
        decision: CandidateDecision::Boundary(boundary),
    }
}

fn predicate_branch(
    anchor: &str,
    core_len: usize,
    continuation: ContinuationState,
    allowed_rule_ids: Arc<[RuleId]>,
    origins: Vec<Origin>,
) -> CandidateProgram {
    let boundary = proof(false, true, anchor.chars().count() == 1);
    CandidateProgram {
        anchor: anchor.as_bytes().into(),
        consumption: CandidateConsumption::PredicateContinuation {
            continuation,
            pos: kfind_morph::PredicatePos::Verb,
            source_positions: kfind_morph::PredicatePosSet::one(kfind_morph::PredicatePos::Verb),
            allowed_rule_ids,
            nominal_particle_transition: false,
            left_context: CandidateLeftContext::Any,
        },
        core_mapping: CoreMapping::PrefixBytes(core_len),
        origins,
        decision: CandidateDecision::Boundary(boundary),
    }
}

fn mark_structural(program: &mut CandidateProgram) {
    program.decision = CandidateDecision::Structural(StructuralConstraint {
        patterns: Vec::new(),
        boundary: program.boundary(),
    });
}

fn materialize_structural_programs(atom: &mut AtomPlan) {
    let analyses = atom.analyses.clone();
    for program in &mut atom.programs {
        if program.decision.is_structural() {
            program.apply_structural_constraint(
                &analyses,
                kfind_morph::ComponentCapability::SourceAndRuntime,
            );
        }
    }
}

fn proof(require_left: bool, require_right: bool, one_scalar_anchor: bool) -> BoundaryProof {
    BoundaryProof {
        require_left,
        require_right,
        one_scalar_anchor,
    }
}

fn rules(values: &[&str]) -> Arc<[RuleId]> {
    let mut rules = values.iter().copied().map(RuleId::from).collect::<Vec<_>>();
    rules.sort();
    rules.into()
}

fn origin(analysis_index: u16, rule_path: &[&str]) -> Origin {
    Origin {
        analysis_index,
        rule_path: rule_path.iter().copied().map(RuleId::from).collect(),
    }
}
