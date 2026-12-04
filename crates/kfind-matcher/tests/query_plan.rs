use std::sync::{Arc, OnceLock};

use grep_matcher::Matcher as _;
use kfind_data::{
    COMPONENT_RESOURCE_SOURCE_DIGEST, ComponentResource, DataAlternation, DataFinePos, LexiconData,
    MecabSourceMorphologyEntry, NominalRecord, PredicateRecord, collect_pos_entries,
    decode_component_resource, encode_component_resource, encode_pos_lexicon,
};
use kfind_matcher::MorphMatcher;
use kfind_morph::CoarsePos;
use kfind_query::{
    BoundaryPolicy, CompileOptions, ExpandMode, LexiconQueryAnalyzer, Lexicons, NormalizationMode,
    compile_query,
};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Copy)]
struct VcpBoundaryFixture {
    case_name: &'static str,
    text: &'static str,
    gold_vcp: bool,
}

const VCP_BOUNDARY_FIXTURES: [VcpBoundaryFixture; 7] = [
    VcpBoundaryFixture {
        case_name: "ud-korean-ksl/dev/KH-B100001-32-1-8",
        text: "매일 양복이 입고 너무 비싼 장소를 돌어간다.",
        gold_vcp: false,
    },
    VcpBoundaryFixture {
        case_name: "constructed/student+VCP-ETM",
        text: "학생일 가능성이 있다.",
        gold_vcp: true,
    },
    VcpBoundaryFixture {
        case_name: "constructed/book+VCP-ETM",
        text: "책일 가능성이 있다.",
        gold_vcp: true,
    },
    VcpBoundaryFixture {
        case_name: "ud-korean-ksl/dev/KH-B200000-2-3224",
        text: "고전소설인 책에서 생각보다 심한 사회 문제가 반영했다.",
        gold_vcp: true,
    },
    VcpBoundaryFixture {
        case_name: "ud-korean-ksl/dev/KH-C100007-2-5589",
        text: "근데, 가장 의미가 있은 날은 고등학교 출업한 날이다.",
        gold_vcp: true,
    },
    VcpBoundaryFixture {
        case_name: "ud-korean-ksl/dev/KH-B200085-42-2-12",
        text: "하지만, 보고 나니까 우정에 대한 영화인 것을 알게 됐다.",
        gold_vcp: true,
    },
    VcpBoundaryFixture {
        case_name: "ud-korean-ksl/dev/KH-B100002-32-1-3",
        text: "고향은 12월부터 3월까지 겨울입니다.",
        gold_vcp: true,
    },
];

#[cfg(all(feature = "robust", feature = "contextual-evidence"))]
#[test]
fn advanced_source_prefix_can_discard_verified_negative_candidates() {
    use kfind_matcher::structured::{InputScope, RawPrefixProgress, SearchFeatures, SearchProgram};

    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions::default();
    let plan = compile_query("n:사용자", &options, &analyzer).unwrap();
    let features =
        SearchFeatures::validate(options.boundary, options.normalization, true, true).unwrap();
    let program =
        SearchProgram::compile(Arc::new(plan), Some(component_resource()), features, None).unwrap();
    let padding = "x사용자문서 ".repeat(9_000);
    let raw = InputScope::Raw.for_extension("");
    let Some(RawPrefixProgress::Advance {
        discard,
        next_start,
        matched: false,
        ..
    }) = program.raw_prefix_progress(&padding, 0, raw, false, false)
    else {
        panic!("the fully verified negative prefix must advance");
    };
    assert!(discard > padding.len() / 2 && discard < next_start);
    let with_match = format!("사용자가 입력을 검증했다. {padding}");
    assert!(matches!(
        program.raw_prefix_progress(&with_match, 0, raw, false, false),
        Some(RawPrefixProgress::Advance { matched: true, .. }),
    ));
}

#[test]
#[cfg(all(feature = "robust", feature = "contextual-evidence"))]
fn precise_raw_count_commits_candidates_with_settled_verification_limits() {
    use kfind_matcher::SearchStatus;
    use kfind_matcher::structured::{InputScope, RawPrefixProgress, SearchFeatures, SearchProgram};

    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions::default();
    let raw = InputScope::Raw.for_extension("");
    let source = "사용자가 검증할 입력 ".repeat(2_500);
    for query in ["v:검증하다", "n:사용자 v:검증하다"] {
        let plan = Arc::new(compile_query(query, &options, &analyzer).unwrap());
        for fuzzy in [false, true] {
            let features =
                SearchFeatures::validate(options.boundary, options.normalization, fuzzy, true)
                    .unwrap();
            let program = SearchProgram::compile(
                Arc::clone(&plan),
                Some(component_resource()),
                features,
                None,
            )
            .unwrap();
            let Some(RawPrefixProgress::Advance {
                discard,
                next_start,
                matched,
                verification,
            }) = program.raw_prefix_progress(&source, 0, raw, false, false)
            else {
                panic!("the verification limit should allow input progress for {query}");
            };
            assert!(matched, "{query}");
            assert!(discard > source.len() / 2 && discard < next_start);
            assert_eq!(verification, SearchStatus::VerificationLimit);
            assert!(matches!(
                program.raw_prefix_progress(&source, 0, raw, false, true),
                Some(RawPrefixProgress::NeedsLaterBoundary)
            ));
        }
    }
}

#[test]
#[cfg(feature = "robust")]
fn fuzzy_count_commits_window_limits_for_rejected_anchors_in_identity_prefixes() {
    use kfind_matcher::SearchStatus;
    use kfind_matcher::structured::{InputScope, RawPrefixProgress, SearchFeatures, SearchProgram};

    let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
    let options = CompileOptions::default();
    let features =
        SearchFeatures::validate(options.boundary, options.normalization, true, false).unwrap();
    let plan = compile_query("adj:아니다", &options, &analyzer).unwrap();
    let program =
        SearchProgram::compile(Arc::new(plan), Some(component_resource()), features, None).unwrap();
    let unit = format!("아니다면{} ", "가".repeat(256));
    let source = unit.repeat(120);
    for scope in [InputScope::Raw, InputScope::Auto, InputScope::Text] {
        let Some(RawPrefixProgress::Advance {
            discard,
            next_start,
            matched: false,
            verification: SearchStatus::VerificationLimit,
        }) = program.raw_prefix_progress(&source, 0, scope.for_extension(""), false, false)
        else {
            panic!("a settled recovery window limit should allow input progress");
        };
        assert!(discard > source.len() / 2 && discard < next_start);
    }
}

#[test]
fn smart_verb_keeps_an_adnominal_at_a_supported_word_boundary() {
    let matcher = compile_embedded_with_resource(
        "v:울다",
        CompileOptions::default(),
        component_resource_from_entries([
            component_entry("어려", "VA+EC"),
            component_entry("어려운", "VA+ETM"),
            component_entry("서", "VV"),
            component_entry("러", "EC"),
            component_entry("서러운", "VA+ETM"),
            component_entry("운", "VV+ETM"),
        ]),
    );
    let text = "어려운 일이 생겼다. 서러운 아이가 운 흔적이 남았다.";
    assert_eq!(
        matcher
            .find_all_with_meta(text.as_bytes())
            .iter()
            .map(|found| &text[found.span.clone()])
            .collect::<Vec<_>>(),
        ["운"],
    );
}

#[test]
fn structural_present_declarative_requires_an_untensed_verb() {
    let resource = component_resource_from_entries([
        component_entry("막", "VV"),
        component_entry("접", "VV"),
        component_entry("막았", "VV+EP"),
        component_entry("막겠", "VV+EP"),
        component_entry("접었", "VV+EP"),
        component_entry("접겠", "VV+EP"),
        component_entry("았", "EP"),
        component_entry("었", "EP"),
        component_entry("겠", "EP"),
        component_entry("는다", "EF"),
        component_entry("는다고", "EC"),
        component_entry("는다며", "EC"),
        component_entry("는데", "EC"),
        component_entry("는지", "EC"),
        component_entry("는가", "EF"),
    ]);
    let mut lexicons = Lexicons::embedded().expect("embedded lexicons must be valid");
    let full_data = LexiconData {
        predicates: ["막다", "접다"]
            .into_iter()
            .map(|lemma| PredicateRecord {
                lemma: lemma.to_owned(),
                pos: DataFinePos::Vv,
                alternation: DataAlternation::Regular,
                flags: Default::default(),
                overrides: Vec::new(),
                derivations: Vec::new(),
            })
            .collect(),
        ..LexiconData::default()
    };
    lexicons
        .load_full_pos(
            &encode_pos_lexicon(&collect_pos_entries(&full_data)).expect("valid test POS"),
        )
        .expect("test full-POS lexicon must load");
    let lexicons = Arc::new(lexicons);
    for (lemma, negative, positive) in [
        (
            "막다",
            ["막았는다", "막겠는다", "막았는다고"],
            ["막는다", "막았는데", "막았다고"],
        ),
        (
            "접다",
            ["접었는다", "접겠는다", "접겠는다며"],
            ["접는다", "접었는지", "접었는가"],
        ),
    ] {
        for query in [format!("v:{lemma}"), lemma.to_owned()] {
            let matcher = compile_with_lexicons_and_resource(
                &query,
                CompileOptions {
                    normalization: NormalizationMode::Canonical,
                    ..CompileOptions::default()
                },
                Arc::clone(&lexicons),
                Arc::clone(&resource),
            );
            for (surface, expected) in negative
                .into_iter()
                .map(|surface| (surface, false))
                .chain(positive.into_iter().map(|surface| (surface, true)))
            {
                let input = format!("먼저 ({surface}).");
                for (text, token) in [
                    (input.clone(), surface.to_owned()),
                    (input.nfd().collect(), surface.nfd().collect()),
                ] {
                    let start = text.find(&token).expect("expected source token");
                    let span = start..start + token.len();
                    let actual: Vec<_> = matcher
                        .find_all_with_meta(text.as_bytes())
                        .into_iter()
                        .map(|matched| matched.span)
                        .collect();
                    let expected: Vec<_> = expected.then_some(span).into_iter().collect();
                    assert_eq!(actual, expected, "{query}: {text}");
                }
            }
        }
    }
}

#[test]
fn nominal_components_keep_declared_boundaries_and_independent_matches() {
    let compound = |surface, expression| {
        let mut entry = component_expression_entry(surface, "NNG", expression);
        entry.analysis_type = "Compound".to_owned();
        entry.start_pos = "NNG".to_owned();
        entry.end_pos = "NNG".to_owned();
        entry
    };
    let resource = component_resource_from_entries([
        component_entry("중", "NNG"),
        component_entry("태", "NNG"),
        component_entry("국어", "NNG"),
        component_entry("중국", "NNG"),
        component_entry("태국", "NNG"),
        component_entry("표준", "NNG"),
        component_entry("어", "NNG"),
        component_entry("를", "JKO"),
        compound("중국어", "중국/NNG/*+어/NNG/*"),
        compound("태국어", "태국/NNG/*+어/NNG/*"),
        compound("표준국어", "표준/NNG/*+국어/NNG/*"),
    ]);
    let matcher = compile_with_full_pos_and_resource(
        "n:국어",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        resource,
    );
    let input = "중국어를 배웠다. 태국어를 배웠다. 국어를 읽었다. 표준국어를 익혔다.";
    for (text, token) in [
        (input.to_owned(), "국어를".to_owned()),
        (input.nfd().collect(), "국어를".nfd().collect()),
    ] {
        let expected: Vec<_> = text
            .match_indices(&token)
            .skip(2)
            .map(|(start, surface)| start..start + surface.len())
            .collect();
        let actual: Vec<_> = matcher
            .find_all_with_meta(text.as_bytes())
            .into_iter()
            .map(|matched| matched.span)
            .collect();
        assert_eq!(actual, expected, "{text}");
    }
}

#[test]
fn counted_approximation_suffixes_keep_the_unit_and_independent_noun() {
    let resource = component_resource_from_entries([
        component_entry("병", "NNBC"),
        component_entry("권", "NNBC"),
        component_entry("쯤", "XSN"),
        component_entry("쯤", "NNG"),
        component_entry("가량", "XSN"),
        component_entry("가량", "NNG"),
        component_entry("도", "JX"),
        component_entry("은", "JX"),
        component_entry("이", "JKS"),
    ]);
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    for (unit, count) in [("병", "세 "), ("권", "7")] {
        for (suffix, particle, separate_noun) in [("쯤", "도", ""), ("가량", "은", "가량이")]
        {
            let independent = if separate_noun.is_empty() {
                ""
            } else {
                " 남은 양에 대한 가량이 틀렸다."
            };
            let input =
                format!("먼저 {count}{unit}{suffix}{particle} 감당할 수 있다.{independent}");
            for (query, expected) in [(suffix, separate_noun), (unit, unit)] {
                let matcher = compile_embedded_with_resource(
                    &format!("n:{query}"),
                    options.clone(),
                    Arc::clone(&resource),
                );
                let decomposed: String = input.nfd().collect();
                for (text, target) in [
                    (input.as_str(), expected.to_owned()),
                    (decomposed.as_str(), expected.nfd().collect()),
                ] {
                    let expected_span = (!target.is_empty()).then(|| {
                        let start = text.find(&target).expect("expected open-class word");
                        start..start + target.len()
                    });
                    let matches = matcher.find_all_with_meta(text.as_bytes());
                    assert_eq!(
                        matches
                            .iter()
                            .map(|matched| matched.span.clone())
                            .collect::<Vec<_>>(),
                        expected_span.as_slice(),
                        "{query}: {text}",
                    );
                }
            }
        }
    }
}

#[test]
fn percentage_approximation_preserves_the_surface_search_contract() {
    for boundary in [
        BoundaryPolicy::Smart,
        BoundaryPolicy::Token,
        BoundaryPolicy::Any,
    ] {
        let matcher = compile_embedded_with_component(
            "n:가량",
            CompileOptions {
                boundary,
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
        );
        for sign in ['%', '％'] {
            let input = format!("목표의 30{sign}가량을 남겼다.");
            let decomposed: String = input.nfd().collect();
            for (text, target) in [
                (input.as_str(), "가량을".to_owned()),
                (decomposed.as_str(), "가량을".nfd().collect()),
            ] {
                let expected = (boundary != BoundaryPolicy::Smart).then(|| {
                    let start = text.find(&target).expect("suffix after the percentage");
                    start..start + target.len()
                });
                let matches = matcher.find_all_with_meta(text.as_bytes());
                assert_eq!(
                    matches
                        .iter()
                        .map(|matched| matched.span.clone())
                        .collect::<Vec<_>>(),
                    expected.as_slice(),
                    "{boundary:?}: {text}",
                );
            }
        }
    }
}

#[test]
fn compiled_predicate_plan_matches_irregular_and_homonymous_surfaces() {
    let matcher = compile("걷다", CompileOptions::default());

    for text in [
        "길을 걸어 갔다.",
        "손님이 오래 걸었습니다.",
        "천천히 걸으셨다.",
        "천천히 걸으시겠습니다.",
        "전화를 걸어 봤다.",
    ] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "compiled 걷다 plan rejected {text}"
        );
    }
}

#[test]
fn dictionary_voice_derivation_matches_the_complete_passive_predicate() {
    let mut lexicons = Lexicons::embedded().expect("embedded lexicons must be valid");
    lexicons
        .load_enriched_predicates(
            "fixture.tsv",
            concat!(
                "lemma\tpos\talternation\tflags\toverrides\tderivations\n",
                "밀다\tVV\tSurfaceOnly\t\t\tlexical.dictionary-voice=밀리다\n",
            ),
        )
        .unwrap();
    let full_data = LexiconData {
        predicates: vec![PredicateRecord {
            lemma: "밀다".to_owned(),
            pos: DataFinePos::Vv,
            alternation: DataAlternation::Regular,
            flags: Default::default(),
            overrides: Vec::new(),
            derivations: Vec::new(),
        }],
        ..LexiconData::default()
    };
    lexicons
        .load_full_pos(&encode_pos_lexicon(&collect_pos_entries(&full_data)).unwrap())
        .unwrap();
    let matcher = compile_with_lexicons_and_resource(
        "밀다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        Arc::new(lexicons),
        component_resource_from_entries([component_entry("밀려", "VV+EC")]),
    );

    let text = "강대국의 압력에 밀려 시장을 열었다.";
    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("dictionary-backed passive surface must match");
    assert_eq!(&text[matched.span], "밀려");
}

#[test]
fn derived_nominal_prefix_matches_before_a_complete_predicate_nominalization() {
    let matcher = compile_embedded_with_resource(
        "잠식당",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("잠식", "NNG"),
            component_entry("당", "XSN"),
            component_entry("당하", "XSV"),
            component_entry("하", "XSV"),
            component_entry("기", "ETN"),
        ]),
    );
    let text = "시장이 잠식당하기 시작했다.";
    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("derived nominal prefix must match");

    assert_eq!(&text[matched.span], "잠식당");

    let internal = compile_embedded_with_resource(
        "식당",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("잠식", "NNG"),
            component_entry("당", "XSN"),
            component_entry("하", "XSV"),
            component_entry("기", "ETN"),
        ]),
    );
    assert!(internal.find_at_with_meta(text.as_bytes(), 0).is_none());
}

#[test]
fn attached_nominal_suffix_matches_only_the_complete_particle_path() {
    let resource = component_resource_from_entries([
        component_entry("책임", "NNG"),
        component_entry("하", "NNG"),
        component_entry("하", "JKV"),
        component_entry("에서", "JKB"),
        component_entry("날", "NNG"),
        component_entry("씨", "NNG"),
        component_entry("날씨", "NNG"),
        component_entry("는", "JX"),
        component_entry("빙원", "NNG"),
        component_entry("옆", "NNG"),
        component_entry("에", "JKB"),
    ]);
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Noun),
        ..CompileOptions::default()
    };
    let matcher = compile_with_full_pos_and_resource("하", options.clone(), Arc::clone(&resource));
    let text = "기업도 자신의 책임하에서 자유롭게 업종을 선택했다.";
    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("the terminal source noun and its particle must match");
    assert_eq!(&text[matched.span], "하에서");
    assert_eq!(&text[matched.atoms[0].core.clone()], "하");

    let lexicalized =
        compile_with_full_pos_and_resource("씨", options.clone(), Arc::clone(&resource));
    assert!(
        lexicalized
            .find_at_with_meta("날씨는 맑다.".as_bytes(), 0)
            .is_none(),
        "a syllable inside a lexicalized whole noun must remain rejected"
    );

    let independent = compile_with_full_pos_and_resource("옆", options, resource);
    assert!(
        independent
            .find_at_with_meta("빙원옆에".as_bytes(), 0)
            .is_none(),
        "an independent noun must not inherit the suffix-only exception"
    );
}

#[test]
fn compiled_predicate_plan_matches_a_prospective_final() {
    let matcher = compile(
        "않다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );

    assert!(
        matcher
            .find_at_with_meta("투명하지는 않으리라 생각된다.".as_bytes(), 0)
            .is_some(),
        "compiled 않다 plan rejected the prospective final"
    );
}

#[test]
fn nikl_attested_endings_require_complete_source_paths() {
    let resource = component_resource_from_entries([
        component_entry("섬나라", "NNG"),
        component_entry("이", "VCP"),
        component_entry("므로", "EC"),
        component_expression_entry("아닐세", "VCN+EF", "아니/VCN/*+ᆯ세/EF/*"),
    ]);
    let copula =
        compile_embedded_with_resource("이다", CompileOptions::default(), Arc::clone(&resource));
    let negative_copula =
        compile_embedded_with_resource("아니다", CompileOptions::default(), resource);

    assert!(
        copula
            .find_at_with_meta("섬나라이므로".as_bytes(), 0)
            .is_some()
    );
    assert!(
        copula
            .find_at_with_meta("섬나라므로".as_bytes(), 0)
            .is_none()
    );
    for (text, expected) in [
        ("이건 내 것이 아닐세.", "아닐세"),
        ("약속한 날이 아닐새 문을 닫았다.", "아닐새"),
        ("참새가 아닐 새를 골랐다.", "아닐"),
    ] {
        let matches = negative_copula.find_all_with_meta(text.as_bytes());
        assert_eq!(
            matches
                .iter()
                .map(|matched| &text[matched.span.clone()])
                .collect::<Vec<_>>(),
            [expected],
            "{text}"
        );
    }
}

#[test]
fn full_pos_smart_predicate_plan_preserves_a_same_pos_homograph_union() {
    for query in ["걷다", "걸다"] {
        let matcher = compile_with_full_pos(
            query,
            CompileOptions {
                global_pos: Some(CoarsePos::Verb),
                ..CompileOptions::default()
            },
        );

        assert!(
            matcher
                .find_at_with_meta("전화를 걸었어.".as_bytes(), 0)
                .is_some(),
            "compiled {query} plan rejected the shared homographic form"
        );
    }
}

#[test]
fn contracted_aoeo_program_consumes_a_proven_auxiliary_sequence() {
    let matcher = compile_with_full_pos(
        "빼다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );

    assert!(
        matcher
            .find_at_with_meta("빼놓을 수 없다.".as_bytes(), 0)
            .is_some()
    );
    assert!(
        matcher
            .find_at_with_meta("빼문서는 없다.".as_bytes(), 0)
            .is_none()
    );

    let contracted = compile_with_full_pos(
        "비추다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );
    assert!(
        contracted
            .find_at_with_meta("매출액에 비춰볼 때.".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn attached_auxiliary_span_survives_an_independent_nominal_analysis() {
    let mut differences = Vec::new();
    for (lemma, host, tail, tail_pos, token) in [
        ("빼다", "빼", "놓을", "VX+ETM", "빼놓을"),
        ("보다", "봐", "버렸던", "VX+EP+ETM", "봐버렸던"),
        ("쓰다", "써", "두었겠다", "VX+EP+EP+EF", "써두었겠다"),
        ("하다", "해", "보세요", "VX+EP+EF", "해보세요"),
        ("보다", "봐", "줬다", "VX+EP+EF", "봐줬다"),
        ("쓰다", "써", "두었다", "VX+EP+EF", "써두었다"),
    ] {
        for boundary in [BoundaryPolicy::Any, BoundaryPolicy::Smart] {
            let options = CompileOptions {
                global_pos: Some(CoarsePos::Verb),
                boundary,
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            };
            for nominal in [false, true] {
                let entries = [
                    Some(component_entry(host, "VV+EC")),
                    Some(component_entry(tail, tail_pos)),
                    nominal.then(|| component_entry(token, "NNG")),
                ];
                let resource = component_resource_from_entries(entries.into_iter().flatten());
                let matcher = if boundary == BoundaryPolicy::Any {
                    compile_embedded_with_resource(lemma, options.clone(), resource)
                } else {
                    compile_with_full_pos_and_resource(lemma, options.clone(), resource)
                };
                let decomposed: String = token.nfd().collect();
                for surface in [token, decomposed.as_str()] {
                    let span = matcher
                        .find_at_with_meta(surface.as_bytes(), 0)
                        .map(|m| m.span);
                    if span != Some(0..surface.len()) {
                        differences.push((lemma, token, boundary, nominal, span));
                    }
                }
            }
        }
    }
    assert!(differences.is_empty(), "{differences:?}");
}

#[test]
fn generated_predicate_branch_consumes_a_complete_source_ending_path() {
    let matcher = compile_with_full_pos(
        "오다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );

    for text in [
        "눈이 왔으니까.",
        "오래전부터 왔었다.",
        "그가 왔다는 말이다.",
    ] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "complete source ending path was rejected for {text}"
        );
    }
    assert!(
        matcher
            .find_at_with_meta("문서에는 왔다를 적었다.".as_bytes(), 0)
            .is_none()
    );
    assert!(
        matcher
            .find_at_with_meta("친구가 먼저 들어왔었다.".as_bytes(), 0)
            .is_none()
    );

    let prefix = compile_with_full_pos(
        "말다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );
    assert!(
        prefix
            .find_at_with_meta("만들려 한다.".as_bytes(), 0)
            .is_none()
    );

    let other_pos = compile_with_full_pos(
        "하다",
        CompileOptions {
            global_pos: Some(CoarsePos::Adjective),
            ..CompileOptions::default()
        },
    );
    assert!(
        other_pos
            .find_at_with_meta("겨울이 없을 거라고 한다.".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn geon_connective_keeps_its_range_when_a_whole_nominal_competes() {
    let resource = component_resource_from_entries([
        component_entry("물건", "NNG"),
        component_entry("비싼", "VA+ETM"),
        component_entry("사건", "NNG"),
        component_entry("말", "VV"),
        component_entry("말", "NNG"),
        component_entry("건", "JX"),
    ]);
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        ..CompileOptions::default()
    };
    let bite = compile_with_full_pos_and_resource("물다", options.clone(), Arc::clone(&resource));
    for (text, span) in [
        ("비싼 물건 하나를 샀다.", 7..13),
        ("개가 물건 말건 상관없다.", 7..13),
    ] {
        assert_eq!(
            bite.find_at_with_meta(text.as_bytes(), 0).unwrap().span,
            span,
            "{text}"
        );
    }
    let buy = compile_with_full_pos_and_resource("사다", options, resource);
    assert!(
        buy.find_at_with_meta("네가 사건 말건 상관없어.".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn derived_predicate_root_requires_its_own_nominal_evidence() {
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Noun),
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let resource = component_resource_from_entries([
        component_entry("튼튼", "XR"),
        component_entry("깨끗", "XR"),
        component_entry("진실", "XR"),
        component_entry("진실", "NNG"),
        component_entry("시작", "NNG"),
        component_entry("한", "XSA+ETM"),
        component_entry("한다", "XSV+EF"),
    ]);
    for (query, text, expected) in [
        ("튼튼", "튼튼한", None),
        ("깨끗", "깨끗한", None),
        ("진실", "진실한", Some("진실")),
        ("시작", "시작한다", Some("시작")),
    ] {
        let matcher =
            compile_with_full_pos_and_resource(query, options.clone(), Arc::clone(&resource));
        for (input, expected) in [
            (text.to_owned(), expected.map(|value| value.len())),
            (
                text.nfd().collect(),
                expected.map(|value| value.nfd().collect::<String>().len()),
            ),
        ] {
            assert_eq!(
                matcher
                    .find_at_with_meta(input.as_bytes(), 0)
                    .map(|found| found.span),
                expected.map(|end| 0..end),
                "{query}: {input}"
            );
        }
    }
}

#[test]
fn source_ending_path_composes_split_prefinal_and_nominalizer_particle_edges() {
    let split_prefinal = compile_with_full_pos_and_resource(
        "오다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("왔", "VV+EP"),
            component_entry("었", "EP"),
            component_entry("다", "EF"),
        ]),
    );
    assert!(
        split_prefinal
            .find_at_with_meta("왔었다".as_bytes(), 0)
            .is_some()
    );

    let nominalized = compile_with_full_pos_and_resource(
        "바꾸다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("바꾸", "VV"),
            component_entry("었", "EP"),
            component_entry("음", "ETN"),
            component_entry("을", "JKO"),
        ]),
    );
    assert!(
        nominalized
            .find_at_with_meta("바꾸었음을".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn past_after_gess_uses_eoss_in_a_source_ending_path() {
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let resource = component_resource_from_entries([
        component_entry("닫았", "VV+EP"),
        component_entry("보냈", "VV+EP"),
        component_entry("읽겠", "VV+EP"),
        component_entry("겠", "EP"),
        component_entry("았", "EP"),
        component_entry("였", "EP"),
        component_entry("었", "EP"),
        component_entry("다", "EF"),
    ]);
    for (query, invalid_a, invalid_yeo, valid) in [
        ("닫다", "닫았겠았다", "닫았겠였다", "닫았겠다"),
        ("보내다", "보냈겠았다", "보냈겠였다", "보냈겠다"),
        ("읽다", "읽겠았다", "읽겠였다", "읽겠다"),
    ] {
        let matcher =
            compile_with_full_pos_and_resource(query, options.clone(), Arc::clone(&resource));
        for text in [invalid_a, invalid_yeo, valid] {
            for input in [text.to_owned(), text.nfd().collect()] {
                assert_eq!(
                    matcher
                        .find_at_with_meta(input.as_bytes(), 0)
                        .map(|found| found.span),
                    (text == valid).then_some(0..input.len()),
                    "{query}: {input}"
                );
            }
        }
    }
}

#[test]
fn source_prefinal_tail_checks_the_same_syllable_in_nfc_and_nfd() {
    let resource = component_resource_from_entries([
        component_entry("접", "VV"),
        component_entry("접었", "VV+EP"),
        component_entry("가", "VV"),
        component_entry("갔", "VV+EP"),
        component_entry("었", "EP"),
        component_entry("으시", "EP"),
        component_entry("겠", "EP"),
        component_entry("니", "EF"),
        component_entry("으니까", "EC"),
    ]);
    for (lemma, invalid, valid) in [
        ("접다", "접었으시겠니", "접었으니까"),
        ("가다", "갔으시겠니", "갔으니까"),
    ] {
        let matcher = compile_with_full_pos_and_resource(
            lemma,
            CompileOptions {
                global_pos: Some(CoarsePos::Verb),
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
            Arc::clone(&resource),
        );
        let text = format!("먼저 ({invalid}). 이미 ({valid}) 확인하자.");
        for (form, expected) in [
            (text.clone(), valid.to_owned()),
            (text.nfd().collect(), valid.nfd().collect()),
        ] {
            let start = form.find(&expected).expect("expected source token");
            let expected = start..start + expected.len();
            let matches: Vec<_> = matcher
                .find_all_with_meta(form.as_bytes())
                .into_iter()
                .map(|matched| matched.span)
                .collect();
            assert_eq!(
                matches.as_slice(),
                std::slice::from_ref(&expected),
                "{form}"
            );
        }
    }
}

#[test]
fn contracted_and_visible_auxiliary_paths_keep_complete_resultative_sources() {
    let visible = compile_with_full_pos_and_resource(
        "생기다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("생겨", "VV+EC"),
            component_entry("생겨났", "VV+EC+VX+EP"),
            component_entry("던", "ETM"),
        ]),
    );
    assert!(
        visible
            .find_at_with_meta("생겨났던".as_bytes(), 0)
            .is_some()
    );

    let resultative = compile_with_full_pos_and_resource(
        "극심하다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("극심해", "VV+EC"),
            component_entry("지", "VX"),
            component_entry("겠지만", "EP+EC"),
        ]),
    );
    assert!(
        resultative
            .find_at_with_meta("극심해지겠지만".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn prospective_quotative_accepts_only_a_topic_particle_source_tail() {
    let matcher = compile_with_full_pos_and_resource(
        "이기다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("이기", "VV"),
            component_entry("리라고", "EC"),
            component_entry("는", "JX"),
            component_entry("도", "JX"),
        ]),
    );

    assert!(
        matcher
            .find_at_with_meta("이기리라고는".as_bytes(), 0)
            .is_some()
    );
    assert!(
        matcher
            .find_at_with_meta("이기리라고도".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn declarative_adnominal_uses_a_complete_source_ending_path() {
    for (query, text) in [
        ("오다", "그가 왔다는 말이다."),
        ("있다", "문제가 있다는 뜻이다."),
        ("않다", "쉽지 않다는 결론이다."),
    ] {
        let matcher = compile_with_full_pos(
            query,
            CompileOptions {
                global_pos: Some(CoarsePos::Verb),
                ..CompileOptions::default()
            },
        );

        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "declarative adnominal source path was rejected for {query} in {text}"
        );
    }
}

#[test]
fn connective_topic_returns_the_complete_ending_and_particle() {
    for (query, pos, text, surface) in [
        (
            "위하다",
            CoarsePos::Verb,
            "취업하기 위해서는 준비가 필요하다.",
            "위해서는",
        ),
        (
            "대하다",
            CoarsePos::Verb,
            "그 문제에 대해서는 의견이 다르다.",
            "대해서는",
        ),
        (
            "걷다",
            CoarsePos::Verb,
            "도로로 걸어서는 안 된다.",
            "걸어서는",
        ),
    ] {
        let matcher = compile_with_full_pos(
            query,
            CompileOptions {
                global_pos: Some(pos),
                ..CompileOptions::default()
            },
        );

        let matched = matcher.find_at_with_meta(text.as_bytes(), 0).unwrap();
        assert_eq!(&text[matched.span], surface);
    }

    let negative_connective = compile_with_full_pos(
        "없다",
        CompileOptions {
            global_pos: Some(CoarsePos::Adjective),
            ..CompileOptions::default()
        },
    );
    assert!(
        negative_connective
            .find_at_with_meta("문제가 없지는 않다.".as_bytes(), 0)
            .is_some()
    );

    for (query, pos, text) in [
        ("위하다", CoarsePos::Verb, "문서에 위해서를 적었다."),
        ("없다", CoarsePos::Adjective, "문서에 없지를 적었다."),
    ] {
        let matcher = compile_with_full_pos(
            query,
            CompileOptions {
                global_pos: Some(pos),
                ..CompileOptions::default()
            },
        );

        assert!(matcher.find_at_with_meta(text.as_bytes(), 0).is_none());
    }
}

#[test]
fn predicate_endings_accept_only_source_backed_auxiliary_particle_chains() {
    let resource = component_resource_from_entries([
        component_entry("먹", "VV"),
        component_entry("고", "EC"),
        component_entry("는", "JX"),
        component_entry("도", "JX"),
        component_entry("만", "JX"),
        component_entry("조차", "JX"),
        component_entry("커녕", "JX"),
        component_entry("뿐", "JX"),
        component_entry("를", "JKO"),
    ]);
    let matcher = compile_with_full_pos_and_resource(
        "먹다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        resource,
    );

    for text in ["먹고는", "먹고도", "먹고만", "먹고조차", "먹고는커녕"] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "source-backed auxiliary particle chain was rejected in {text}"
        );
    }
    for text in ["먹고를", "먹고뿐", "먹고도는"] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
            "unlicensed predicate-ending particle chain was accepted in {text}"
        );
    }

    let without_particle_source = compile_with_full_pos_and_resource(
        "먹다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        component_resource_from_entries([component_entry("먹", "VV"), component_entry("고", "EC")]),
    );
    assert!(
        without_particle_source
            .find_at_with_meta("먹고도".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn adverbial_ge_uses_an_ending_then_auxiliary_particle_source_path() {
    let matcher = compile_with_full_pos(
        "이렇다",
        CompileOptions {
            global_pos: Some(CoarsePos::Adjective),
            ..CompileOptions::default()
        },
    );

    for text in ["또 이렇게도 비판하고 있다.", "또 이렇게는 비판하지 않는다."]
    {
        let matched = matcher
            .find_at_with_meta(text.as_bytes(), 0)
            .expect("adverbial -게 plus auxiliary particle source path was rejected");
        assert_eq!(&text[matched.atoms[0].core.clone()], "이렇");
        assert_eq!(&text[matched.atoms[0].token.clone()], "이렇게");
    }

    assert!(
        matcher
            .find_at_with_meta("문서에 이렇게를 적었다.".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn complete_ending_particle_path_survives_a_whole_modifier_analysis() {
    let resource = component_resource_from_entries([
        component_entry("이렇", "VA"),
        component_entry("먹", "VV"),
        component_entry("게", "EC"),
        component_entry("도", "JX"),
        component_entry("만", "JX"),
        component_entry("를", "JKO"),
        // Competing whole entries exercise the same tokens as the split paths.
        component_entry("이렇게도", "MAG"),
        component_entry("먹게만", "MAG"),
        component_entry("이렇게를", "MAG"),
    ]);
    for (query, pos, text, expected) in [
        (
            "이렇다",
            CoarsePos::Adjective,
            "또 이렇게도 바꿔 봤다.",
            Some("이렇게"),
        ),
        ("먹다", CoarsePos::Verb, "아이가 먹게만 했다.", Some("먹게")),
        (
            "이렇다",
            CoarsePos::Adjective,
            "문서에 이렇게를 적었다.",
            None,
        ),
    ] {
        let matcher = compile_with_full_pos_and_resource(
            query,
            CompileOptions {
                global_pos: Some(pos),
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
            Arc::clone(&resource),
        );
        for decomposed in [false, true] {
            let text = if decomposed {
                text.nfd().collect()
            } else {
                text.to_owned()
            };
            let expected = expected.map(|word| {
                if decomposed {
                    word.nfd().collect::<String>()
                } else {
                    word.to_owned()
                }
            });
            let matches = matcher.find_all_with_meta(text.as_bytes());
            assert_eq!(
                matches
                    .iter()
                    .map(|matched| &text[matched.span.clone()])
                    .collect::<Vec<_>>(),
                expected.as_deref().into_iter().collect::<Vec<_>>(),
                "{text}",
            );
        }
    }
}

#[test]
fn object_pronoun_contraction_does_not_require_an_adjacent_predicate() {
    let resource = component_resource_from_entries([
        component_expression_entry("날", "NP+JKO", "나/NP/*+ᆯ/JKO/*"),
        component_expression_entry("널", "NP+JKO", "너/NP/*+ᆯ/JKO/*"),
        component_entry("기다렸다", "VV+EP+EF"),
        component_entry("믿는다", "VV+EF"),
    ]);
    for (query, input, expected) in [
        ("나", "날 기다렸다.", Some("날")),
        ("나", "날 오래 기다렸다.", Some("날")),
        ("나", "아버지는 날 결코 좋아하지 않아.", Some("날")),
        ("너", "널 아이들이 진심으로 믿는다.", Some("널")),
        ("너", "네가 만든 터널을 걸었다.", Some("네가")),
        ("나", "그는 이날 오래 기다렸다.", None),
    ] {
        for boundary in [BoundaryPolicy::Smart, BoundaryPolicy::Any] {
            let matcher = compile_embedded_with_resource(
                query,
                CompileOptions {
                    global_pos: Some(CoarsePos::Pronoun),
                    normalization: NormalizationMode::Canonical,
                    boundary,
                    ..CompileOptions::default()
                },
                Arc::clone(&resource),
            );
            let decomposed: String = input.nfd().collect();
            for source in [input, &decomposed] {
                let spans = matcher.find_all_with_meta(source.as_bytes());
                let surfaces: Vec<String> = spans
                    .iter()
                    .map(|matched| source[matched.span.clone()].nfc().collect())
                    .collect();
                assert_eq!(
                    surfaces,
                    expected.into_iter().collect::<Vec<_>>(),
                    "{boundary:?} {source}"
                );
            }
        }
    }
}

#[test]
fn independent_adverb_survives_a_competing_nominal_and_adnominal() {
    let resource = component_resource_from_entries([
        component_entry("나는", "NP+JX"),
        component_entry("나는", "VV+ETM"),
        component_entry("우리는", "NP+JX"),
        component_entry("실제로", "MAG"),
        component_entry("실제", "NNG"),
        component_entry("제대로", "MAG"),
        component_entry("제대", "NNG"),
        component_entry("로", "JKB"),
        component_entry("보고", "VV+EC"),
        component_entry("보", "VV"),
        component_entry("고", "EC"),
    ]);
    for (query, input) in [
        ("실제로", "나는 실제로 보고 싶었다."),
        ("실제로", "우리는 실제로 보고 싶었다."),
        ("제대로", "나는 제대로 보고 싶었다."),
    ] {
        let matcher = compile_with_full_pos_and_resource(
            query,
            CompileOptions {
                global_pos: Some(CoarsePos::Adverb),
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
            Arc::clone(&resource),
        );
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            let hits = matcher.find_all_with_meta(source.as_bytes());
            assert_eq!(
                hits.iter()
                    .map(|hit| source[hit.span.clone()].nfc().collect::<String>())
                    .collect::<Vec<_>>(),
                [query],
                "{source}",
            );
        }
    }
}

#[test]
fn structural_suffix_checks_completion_without_removing_generated_forms() {
    let resource = component_resource_from_entries([
        component_entry("먹", "VV"),
        component_entry("먹었", "VV+EP"),
        component_entry("었", "EP"),
        component_entry("겠", "EP"),
        component_entry("다", "EF"),
    ]);
    let matcher = compile_with_full_pos_and_resource(
        "먹다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        resource,
    );
    for (text, expected) in [
        ("‘먹었겠’이라고 적었다.", None),
        ("‘먹었겠다’라고 적었다.", Some("먹었겠다")),
        ("‘먹겠’이라고 적었다.", Some("먹겠")),
    ] {
        for decomposed in [false, true] {
            let text = if decomposed {
                text.nfd().collect()
            } else {
                text.to_owned()
            };
            let expected = expected.map(|word| {
                if decomposed {
                    word.nfd().collect::<String>()
                } else {
                    word.to_owned()
                }
            });
            let matches = matcher.find_all_with_meta(text.as_bytes());
            assert_eq!(
                matches
                    .iter()
                    .map(|matched| &text[matched.span.clone()])
                    .collect::<Vec<_>>(),
                expected.as_deref().into_iter().collect::<Vec<_>>(),
                "{text}",
            );
        }
    }
}

#[test]
fn attached_predicate_particle_shape_is_checked_in_both_normalizations() {
    let resource = component_resource_from_entries([
        component_expression_entry("걸어", "VV+EC", "걷/VV/*+어/EC/*"),
        component_entry("걸어가", "VV"),
        component_entry("가", "VV"),
        component_entry("가", "VX"),
        component_entry("는", "EC"),
        component_entry("는", "ETM"),
        component_entry("도", "EC"),
        component_entry("도", "JX"),
    ]);
    let matcher = compile_with_full_pos_and_resource(
        "가다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        resource,
    );
    for (text, expected) in [
        ("원고에 ‘걸어가는도’라고 적혀 있다.", None),
        ("걸어가는 이도 멈춰 섰다.", Some("가는")),
    ] {
        let decomposed: String = text.nfd().collect();
        for (source, expected) in [
            (text, expected.map(str::to_owned)),
            (
                decomposed.as_str(),
                expected.map(|word| word.nfd().collect()),
            ),
        ] {
            let spans = matcher.find_all_with_meta(source.as_bytes());
            assert_eq!(
                spans
                    .iter()
                    .map(|matched| &source[matched.span.clone()])
                    .collect::<Vec<_>>(),
                expected.as_deref().into_iter().collect::<Vec<_>>(),
                "{source}",
            );
        }
    }
}

#[test]
fn adnominal_dependent_noun_particle_uses_a_complete_source_path() {
    let matcher = compile_with_full_pos(
        "오다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );
    let text = "지금의 세계를 만들어 온지를 배운다.";
    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("adnominal dependent-noun source path was rejected");

    assert_eq!(&text[matched.atoms[0].core.clone()], "온");
    for rejected in ["온지", "온를"] {
        assert!(
            matcher.find_at_with_meta(rejected.as_bytes(), 0).is_none(),
            "accepted incomplete adnominal dependent-noun path {rejected}"
        );
    }

    let exact_resource = component_resource_from_entries([
        component_expression_entry("올", "VV+ETM", "오/VV/*+ᆯ/ETM/*"),
        component_entry("지", "NNB"),
        component_entry("올지", "VV+EC"),
    ]);
    let exact_ending = compile_with_full_pos_and_resource(
        "오다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        exact_resource,
    );
    assert!(
        exact_ending
            .find_at_with_meta("올지".as_bytes(), 0)
            .is_some(),
        "exact whole predicate ending path was rejected"
    );
}

#[test]
fn interrogative_ending_requires_the_complete_eojeol() {
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Adjective),
        ..CompileOptions::default()
    };
    for matcher in [
        compile("어떻다", CompileOptions::default()),
        compile_embedded_with_component("어떻다", options.clone()),
        compile_with_full_pos("어떻다", options),
    ] {
        let text = "반면 미국은 어떤가.";
        let matched = matcher
            .find_at_with_meta(text.as_bytes(), 0)
            .expect("the complete interrogative was rejected");

        assert_eq!(&text[matched.atoms[0].core.clone()], "어떤");
        assert_eq!(&text[matched.span], "어떤가");

        let object_clause = "그 노래가 어떤가를 알아보자.";
        let matched = matcher
            .find_at_with_meta(object_clause.as_bytes(), 0)
            .expect("the interrogative clause with an object particle was rejected");
        assert_eq!(&object_clause[matched.atoms[0].core.clone()], "어떤");
        assert_eq!(&object_clause[matched.span], "어떤가를");

        // A vowel-final interrogative takes 를, so 을 leaves the token unverified.
        assert!(
            matcher
                .find_at_with_meta("어떤가을".as_bytes(), 0)
                .is_none()
        );
    }
}

#[test]
fn embedded_interrogative_with_genitive_returns_the_whole_eojeol() {
    for (query, text, expected) in [
        ("v:택하다", "어떤 것을 택하는가의 문제다.", "택하는가의"),
        ("v:읽다", "무엇을 읽었는지의 문제다.", "읽었는지의"),
        ("adj:작다", "얼마나 작은지의 차이가 있다.", "작은지의"),
        ("v:달다", "누가 방울을 달지의 문제다.", "달지의"),
        ("v:놓다", "어디에 놓을는지의 문제다.", "놓을는지의"),
        ("v:떠나다", "언제 떠나느냐의 문제다.", "떠나느냐의"),
        ("adj:멀다", "얼마나 머냐의 차이가 중요하다.", "머냐의"),
        ("v:굴다", "아이가 얼마나 거칠게 굴지의 문제다.", "굴지의"),
        (
            "adj:달다",
            "이 차가 얼마나 단지의 기록이 남아 있다.",
            "단지의",
        ),
        ("v:읽다", "무엇을 읽었는지 물었다.", "읽었는지"),
        ("v:읽다", "무엇을 읽을지에 초점을 두었다.", "읽을지에"),
    ] {
        for boundary in [BoundaryPolicy::Smart, BoundaryPolicy::Token] {
            let matcher = compile_embedded_with_component(
                query,
                CompileOptions {
                    boundary,
                    normalization: NormalizationMode::Canonical,
                    ..CompileOptions::default()
                },
            );
            let nfd_text: String = text.nfd().collect();
            let nfd_expected: String = expected.nfd().collect();
            for (text, expected) in [(text, expected), (&nfd_text, &nfd_expected)] {
                let start = text.find(expected).expect("annotated source range");
                let matches = matcher.find_all_with_meta(text.as_bytes());
                assert_eq!(matches.len(), 1, "{query}, {boundary:?}, {text}");
                assert_eq!(
                    matches[0].span,
                    start..start + expected.len(),
                    "{query}, {boundary:?}, {text}"
                );
                if expected.nfc().last() == Some('의') {
                    assert!(
                        matches[0]
                            .atoms
                            .iter()
                            .flat_map(|atom| &atom.origins)
                            .any(|origin| {
                                origin
                                    .rule_path
                                    .last()
                                    .is_some_and(|rule| rule.as_str() == "particle.genitive")
                            }),
                        "{query}, {boundary:?}, {text}"
                    );
                }
            }
        }
    }
    let matcher = compile_embedded_with_component(
        "adj:이다",
        CompileOptions {
            boundary: BoundaryPolicy::Smart,
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
    );
    for (text, expected) in [
        ("목표가 무엇인가의 기준을 확인했다.", "인가의"),
        ("직책이 회장인지의 기준을 확인했다.", "인지의"),
    ] {
        let nfd_text: String = text.nfd().collect();
        let nfd_expected: String = expected.nfd().collect();
        for (text, expected) in [(text, expected), (&nfd_text, &nfd_expected)] {
            let start = text.find(expected).expect("annotated source range");
            let matches = matcher.find_all_with_meta(text.as_bytes());
            assert_eq!(matches.len(), 1, "{text}");
            assert_eq!(matches[0].span, start..start + expected.len(), "{text}");
        }
    }
}

#[test]
fn embedded_interrogative_consumes_a_complete_clause_particle_chain() {
    for (query, text, expected, last_rule) in [
        (
            "v:가다",
            "언제 갔는지를 알려 달라.",
            "갔는지를",
            Some("particle.object"),
        ),
        (
            "v:먹다",
            "뭘 먹었는지까지 확인했다.",
            "먹었는지까지",
            Some("particle.limit.ggaji"),
        ),
        (
            "v:앉다",
            "어디에 앉을지부터는 내가 정한다.",
            "앉을지부터는",
            Some("particle.topic"),
        ),
        (
            "adj:작다",
            "얼마나 작은지가 궁금하다.",
            "작은지가",
            Some("particle.subject"),
        ),
        (
            "v:떠나다",
            "언제 떠나느냐에 따라 달라진다.",
            "떠나느냐에",
            Some("particle.locative"),
        ),
        (
            "v:읽다",
            "언제 읽었는지에조차 관심이 없다.",
            "읽었는지에조차",
            Some("particle.even.jocha"),
        ),
        (
            "v:밟다",
            "무엇을 밟았는지와는 관계없다.",
            "밟았는지와는",
            Some("particle.topic"),
        ),
        (
            "v:팔다",
            "어디서 팔지만 알려 주세요.",
            "팔지만",
            Some("particle.only"),
        ),
        (
            "v:짓다",
            "어디에 지으시겠느냐고 여쭈었다.",
            "지으시겠느냐고",
            Some("ending.quotative-go"),
        ),
        ("v:읽다", "책을 읽은 지부터 계산한다.", "읽은", None),
    ] {
        for boundary in [BoundaryPolicy::Smart, BoundaryPolicy::Token] {
            let matcher = compile_embedded_with_component(
                query,
                CompileOptions {
                    boundary,
                    normalization: NormalizationMode::Canonical,
                    ..CompileOptions::default()
                },
            );
            let nfd_text: String = text.nfd().collect();
            let nfd_expected: String = expected.nfd().collect();
            for (text, expected) in [(text, expected), (&nfd_text, &nfd_expected)] {
                let start = text.find(expected).expect("annotated source range");
                let matches = matcher.find_all_with_meta(text.as_bytes());
                assert_eq!(matches.len(), 1, "{query} {boundary:?} {text}");
                assert_eq!(
                    matches[0].span,
                    start..start + expected.len(),
                    "{query} {boundary:?} {text}"
                );
                if let Some(last_rule) = last_rule {
                    assert!(
                        matches[0]
                            .atoms
                            .iter()
                            .flat_map(|atom| &atom.origins)
                            .any(|origin| {
                                origin
                                    .rule_path
                                    .last()
                                    .is_some_and(|rule| rule.as_str() == last_rule)
                            }),
                        "{query} {boundary:?} {text}"
                    );
                }
            }
        }
    }
}

#[test]
fn smart_vowel_connective_topic_requires_an_adjacent_complete_auxiliary() {
    let options = CompileOptions {
        boundary: BoundaryPolicy::Smart,
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let resource = component_resource_from_entries([
        component_entry("해", "NNG"),
        component_entry("그", "MM"),
        component_expression_entry("떠오르는", "VV+ETM", "떠오르/VV/*+는/ETM/*"),
    ]);
    for (query, text, expected) in [
        ("v:먹다", "과자를 먹어는 보았다.", Some("먹어는")),
        ("v:쓰다", "편지를 써는 보았다.", Some("써는")),
        ("v:접다", "동생에게 접어는 주었다.", Some("접어는")),
        ("v:쓰다", "양파를 써는 사람을 보았다.", None),
        ("v:하다", "떠오르는 해는 보았다.", None),
        ("v:하다", "그 해는 보았다.", None),
    ] {
        let matcher = compile_embedded_with_resource(query, options.clone(), Arc::clone(&resource));
        let nfd: String = text.nfd().collect();
        let nfd_expected: Option<String> = expected.map(|text| text.nfd().collect());
        for (source, target) in [(text, expected), (&nfd, nfd_expected.as_deref())] {
            let hits = matcher.find_all_with_meta(source.as_bytes());
            let surfaces: Vec<_> = hits.iter().map(|hit| &source[hit.span.clone()]).collect();
            assert_eq!(surfaces, target.into_iter().collect::<Vec<_>>(), "{source}");
            if target.is_some_and(|target| target.nfc().last() == Some('는')) {
                assert!(
                    hits[0]
                        .atoms
                        .iter()
                        .flat_map(|atom| &atom.origins)
                        .any(|origin| {
                            origin
                                .rule_path
                                .last()
                                .is_some_and(|rule| rule.as_str() == "particle.topic")
                        })
                );
            }
        }
    }
    let matcher = compile_embedded_with_resource("v:먹다", options, resource);
    for text in ["먹어는\u{2028}보았다.", "먹어는, 보았다.", "먹어는 보았."] {
        let nfd: String = text.nfd().collect();
        for source in [text, &nfd] {
            assert!(
                matcher
                    .find_all_with_meta(source.as_bytes())
                    .iter()
                    .all(|hit| !source[hit.span.clone()].nfc().eq("먹어는".chars())),
                "{source}"
            );
        }
    }
}

#[test]
fn smart_auxiliary_query_accepts_a_complete_attached_source_path() {
    let matcher = compile_with_full_pos(
        "지다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );

    for text in [
        "수입으로 메꾸어졌다.",
        "축구장에서 떨어진 공이다.",
        "낮시간이 길어진 기분이다.",
        "사정이 달라졌다.",
    ] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "attached auxiliary source path was rejected for {text}"
        );
    }
    assert!(
        matcher
            .find_at_with_meta("사진을 걸었다.".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn forced_main_verb_query_preserves_a_source_backed_auxiliary_path() {
    let resource = component_resource_from_entries([
        component_expression_entry("먹어가", "VV+EC+VX", "먹/VV/*+어/EC/*+가/VX/*"),
        component_entry("사과", "NNG"),
    ]);
    let matcher = compile_with_full_pos_and_resource(
        "가다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        resource,
    );

    assert!(matcher.find_at_with_meta("먹어가".as_bytes(), 0).is_some());
    assert!(matcher.find_at_with_meta("사과".as_bytes(), 0).is_none());
}

#[test]
fn forced_verb_query_keeps_source_aligned_compound_tails() {
    let resource = component_resource_from_entries([
        component_entry("올라가", "VV"),
        component_entry("올라", "VV+EC"),
        component_entry("가", "VV"),
        component_entry("생겨나", "VV"),
        component_entry("생겨", "VV+EC"),
        component_entry("나", "VV"),
        component_entry("들어와서", "NNG"),
        component_entry("들어", "VV+EC"),
        component_entry("와", "VV"),
        component_entry("서", "EC"),
        component_entry("는", "JX"),
        component_entry("그러나", "MAJ"),
        component_entry("그러", "VV+EC"),
        component_entry("나", "VV+EF"),
    ]);
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Verb),
        ..CompileOptions::default()
    };

    for (query, text) in [
        ("가다", "올라가"),
        ("나다", "생겨나"),
        ("오다", "들어와서는"),
    ] {
        let matcher =
            compile_with_full_pos_and_resource(query, options.clone(), Arc::clone(&resource));
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "source-aligned compound tail was rejected for {query} in {text}"
        );
    }

    let matcher = compile_with_full_pos_and_resource("나다", options, resource);
    assert!(
        matcher.find_at_with_meta("그러나".as_bytes(), 0).is_none(),
        "a whole modifier must outrank a graph-built predicate tail"
    );
}

#[test]
fn declared_compound_predicate_tails_survive_competing_modifiers() {
    let resource = component_resource_from_entries([
        component_entry("돌아오는", "MAG"),
        component_expression_entry(
            "돌아오는",
            "VV+EC+VV+ETM",
            "돌/VV/*+아/EC/*+오/VV/*+는/ETM/*",
        ),
        component_entry("걸어가는", "MAJ"),
        component_expression_entry(
            "걸어가는",
            "VV+EC+VV+ETM",
            "걸/VV/*+어/EC/*+가/VV/*+는/ETM/*",
        ),
    ]);
    for (query, text, surface) in [
        ("오다", "돌아오는 학생을 만났다.", "오는"),
        ("가다", "걸어가는 사람을 불렀다.", "가는"),
    ] {
        let matcher = compile_with_full_pos_and_resource(
            query,
            CompileOptions {
                global_pos: Some(CoarsePos::Verb),
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
            Arc::clone(&resource),
        );
        let nfd_text = text.nfd().collect::<String>();
        let nfd_surface = surface.nfd().collect::<String>();
        for (text, surface) in [(text, surface), (&nfd_text, &nfd_surface)] {
            let expected = text.find(surface).expect("fixture contains the tail");
            let matches = matcher.find_all_with_meta(text.as_bytes());
            assert_eq!(matches.len(), 1, "{text}");
            assert_eq!(
                matches[0].span,
                expected..expected + surface.len(),
                "{text}",
            );
        }
    }
}

#[test]
fn compound_predicate_tail_rejects_a_terminal_adnominal_prefix() {
    let resource = component_resource_from_entries([
        component_entry("친", "VV+ETM"),
        component_entry("구", "EC"),
        component_entry("친구", "NNG"),
        component_entry("가", "JKS"),
        component_entry("가", "VV"),
    ]);
    let matcher = compile_with_full_pos_and_resource(
        "가다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        resource,
    );

    assert!(
        matcher.find_at_with_meta("친구가".as_bytes(), 0).is_none(),
        "a terminal adnominal ending must not continue into a connective ending"
    );

    let text = "그래 네가 가.";
    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("a token-initial imperative verb must remain searchable");
    let start = text
        .rfind('가')
        .expect("fixture must contain the imperative");
    assert_eq!(matched.span, start..start + "가".len());
}

#[test]
fn smart_auxiliary_query_accepts_an_unaligned_whole_source_path() {
    let resource = component_resource_from_entries([
        component_expression_entry("빨라져", "VA+EC+VX+EC", "빠르/VA/*+아/EC/*+지/VX/*+어/EC/*"),
        component_expression_entry("알려진", "VV+EC+VX+ETM", "알리/VV/*+어/EC/*+지/VX/*+ᆫ/ETM/*"),
        component_expression_entry(
            "뚜렷해졌다",
            "XR+XSA+EC+VX+EP+EF",
            "뚜렷/XR/*+하/XSA/*+어/EC/*+지/VX/*+었/EP/*+다/EF/*",
        ),
        component_entry("사진", "NNG"),
    ]);
    let matcher = compile_with_full_pos_and_resource(
        "지다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        resource,
    );

    for text in ["빨라져", "알려진", "뚜렷해졌다"] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "unaligned attached auxiliary source path was rejected for {text}"
        );
    }
    assert!(matcher.find_at_with_meta("사진".as_bytes(), 0).is_none());
}

#[test]
fn smart_auxiliary_query_accepts_a_split_derivational_source_path() {
    let resource = component_resource_from_entries([
        component_entry("뚜렷", "XR"),
        component_expression_entry("해졌", "XSA+EC+VX+EP", "하/XSA/*+어/EC/*+지/VX/*+었/EP/*"),
        component_entry("다", "EF"),
        component_entry("사진", "NNG"),
    ]);
    let matcher = compile_with_full_pos_and_resource(
        "지다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
        resource,
    );

    assert!(
        matcher
            .find_at_with_meta("뚜렷해졌다".as_bytes(), 0)
            .is_some()
    );
    assert!(matcher.find_at_with_meta("사진".as_bytes(), 0).is_none());
}

#[test]
fn adjacent_layout_preserves_competing_whole_analyses() {
    let noun = compile_with_full_pos(
        "새",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
    );
    let determiner = compile_with_full_pos(
        "새",
        CompileOptions {
            global_pos: Some(CoarsePos::Determiner),
            ..CompileOptions::default()
        },
    );
    let connective = compile_with_full_pos(
        "주다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );
    let connective_any = compile_with_full_pos(
        "주다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            boundary: BoundaryPolicy::Any,
            ..CompileOptions::default()
        },
    );
    let abbot = compile_with_full_pos(
        "주지",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
    );
    let emerge = compile_with_full_pos(
        "나다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );
    let adnominal = compile_with_full_pos(
        "걸다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );
    let particle_host = compile_with_full_pos(
        "학교",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
    );
    let adverb = compile_with_full_pos(
        "너무",
        CompileOptions {
            global_pos: Some(CoarsePos::Adverb),
            ..CompileOptions::default()
        },
    );
    let only = compile_with_full_pos(
        "단지",
        CompileOptions {
            global_pos: Some(CoarsePos::Adverb),
            ..CompileOptions::default()
        },
    );
    let pronoun = compile_with_full_pos(
        "제",
        CompileOptions {
            global_pos: Some(CoarsePos::Pronoun),
            ..CompileOptions::default()
        },
    );
    let numeral = compile_with_full_pos(
        "한",
        CompileOptions {
            global_pos: Some(CoarsePos::Numeral),
            ..CompileOptions::default()
        },
    );
    let hammer = compile_with_full_pos(
        "박다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );
    let hammer_any = compile_with_full_pos(
        "박다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            boundary: BoundaryPolicy::Any,
            ..CompileOptions::default()
        },
    );
    let beat = compile_with_full_pos(
        "박자",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
    );

    assert_eq!(
        noun.find_at_with_meta("새 기능".as_bytes(), 0)
            .unwrap()
            .span,
        0.."새".len()
    );
    assert!(
        determiner
            .find_at_with_meta("새 기능".as_bytes(), 0)
            .is_some()
    );
    assert_eq!(
        connective
            .find_at_with_meta("주지 스님".as_bytes(), 0)
            .unwrap()
            .span,
        0.."주지".len()
    );
    assert!(
        connective_any
            .find_at_with_meta("주지 스님".as_bytes(), 0)
            .is_some()
    );
    assert!(
        connective
            .find_at_with_meta("사탕을 주지 말자".as_bytes(), 0)
            .is_some()
    );
    assert!(abbot.find_at_with_meta("주지 스님".as_bytes(), 0).is_some());
    assert!(
        emerge
            .find_at_with_meta("나서 흥화문".as_bytes(), 0)
            .is_some()
    );
    assert!(
        adnominal
            .find_at_with_meta("건 사람".as_bytes(), 0)
            .is_some()
    );
    assert!(
        particle_host
            .find_at_with_meta("학교에서 새 문서".as_bytes(), 0)
            .is_some()
    );
    assert!(
        adverb
            .find_at_with_meta("너무 빨라도".as_bytes(), 0)
            .is_some()
    );
    assert!(only.find_at_with_meta("단지 바람".as_bytes(), 0).is_some());
    assert!(pronoun.find_at_with_meta("제 나라".as_bytes(), 0).is_some());
    assert!(numeral.find_at_with_meta("한 사람".as_bytes(), 0).is_some());
    assert!(numeral.find_at_with_meta("한 군데".as_bytes(), 0).is_some());
    // The count phrase and a verb with the connective -자 share this span.
    assert_eq!(
        hammer
            .find_at_with_meta("값이 한 박자 늦게 저장된다.".as_bytes(), 0)
            .unwrap()
            .span,
        "값이 한 ".len().."값이 한 박자".len()
    );
    assert!(
        hammer
            .find_at_with_meta("못을 박자 바로 고정됐다.".as_bytes(), 0)
            .is_some()
    );
    assert!(
        hammer_any
            .find_at_with_meta("값이 한 박자 늦게 저장된다.".as_bytes(), 0)
            .is_some()
    );
    assert!(
        beat.find_at_with_meta("값이 한 박자 늦게 저장된다.".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn determiner_accepts_a_complete_derived_nominal_phrase_in_the_next_token() {
    let resource = component_resource_from_entries([
        component_entry("전", "MM"),
        component_entry("전", "NNG"),
        component_entry("전", "NNB"),
        component_entry("가구", "NNG"),
        component_entry("별", "XSN"),
        component_entry("로", "JKB"),
        component_entry("는", "ETM"),
        component_entry("한다고", "VV+EF+EC"),
    ]);
    let matcher = compile_with_full_pos_and_resource(
        "전",
        CompileOptions {
            global_pos: Some(CoarsePos::Determiner),
            ..CompileOptions::default()
        },
        resource,
    );

    assert!(
        matcher
            .find_at_with_meta("경우에는 전 가구별로".as_bytes(), 0)
            .is_some()
    );
    // A trailing surface shared with an adnominal ending does not select the next token's POS.
    assert_eq!(
        matcher
            .find_at_with_meta("경우에는 전 한다고".as_bytes(), 0)
            .unwrap()
            .span,
        "경우에는 ".len().."경우에는 전".len()
    );
}

#[test]
fn preceding_temporal_reference_preserves_the_determiner_and_noun() {
    let resource = component_resource_from_entries([
        component_entry("전", "MM"),
        component_entry("전", "NNG"),
        component_entry("방송", "NNG"),
        component_entry("국민", "NNG"),
        component_entry("배송", "NNG"),
        component_entry("직원", "NNG"),
        component_entry("이틀", "NNG"),
        component_entry("회원", "NNG"),
        component_entry("이", "JKS"),
        component_entry("끝나기", "VV+ETN"),
    ]);
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    for pos in [CoarsePos::Determiner, CoarsePos::Noun] {
        let matcher = compile_with_full_pos_and_resource(
            "전",
            CompileOptions {
                global_pos: Some(pos),
                ..options.clone()
            },
            Arc::clone(&resource),
        );
        for text in [
            "이번 방송 전 국민이 시청했다.",
            "배송 전 직원이 확인했다.",
            "이틀 전 회원이 모였다.",
            "회의가 끝나기 전 직원이 바랐다.",
            "전 국민이 시청했다.",
        ] {
            let decomposed: String = text.nfd().collect();
            let decomposed_jeon: String = "전".nfd().collect();
            for (source, surface) in [(text, "전"), (&decomposed, &decomposed_jeon)] {
                let start = source.find(surface).unwrap();
                let ranges: Vec<_> = matcher
                    .find_all_with_meta(source.as_bytes())
                    .into_iter()
                    .map(|hit| hit.span)
                    .collect();
                let expected = start..start + surface.len();
                assert_eq!(ranges, std::slice::from_ref(&expected), "{pos:?} {source}");
            }
        }
    }
}

#[test]
fn attached_gopeuda_preserves_the_verb_beside_a_lexical_adjective() {
    let resource = component_resource_from_entries([
        component_entry("배", "VV"),
        component_entry("배고프", "VA"),
        component_entry("배고팠", "VA+EP"),
        component_entry("고", "EC"),
        component_entry("다", "EF"),
    ]);
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    for (query, text, surface) in [
        ("v:배다", "새끼를 배고프다.", "배고프다"),
        ("v:배다", "아기를 배고팠다.", "배고팠다"),
        ("v:배다", "향이 배고 싶다.", "배고"),
        ("adj:배고프다", "어제 배고팠다.", "배고팠다"),
        ("v:먹다", "빵을 먹고프다.", "먹고프다"),
        ("v:보다", "친구를 보고프면 연락해.", "보고프면"),
    ] {
        let matcher =
            compile_with_full_pos_and_resource(query, options.clone(), Arc::clone(&resource));
        let decomposed: String = text.nfd().collect();
        let decomposed_surface: String = surface.nfd().collect();
        for (source, needle) in [(text, surface), (&decomposed, &decomposed_surface)] {
            let start = source.find(needle).unwrap();
            let expected = start..start + needle.len();
            let ranges: Vec<_> = matcher
                .find_all_with_meta(source.as_bytes())
                .into_iter()
                .map(|hit| hit.span)
                .collect();
            assert_eq!(ranges, std::slice::from_ref(&expected), "{query} {source}");
        }
    }
}

#[test]
fn determiner_rejects_a_component_inside_a_derived_nominal_predicate() {
    let resource = component_resource_from_entries([
        component_entry("전", "MM"),
        component_entry("망", "NNG"),
        component_entry("전망", "NNG"),
        component_entry("해야", "XSV+EC"),
        component_expression_entry(
            "전망해야",
            "MM+NNG+XSV+EC",
            "전/MM/*+망/NNG/*+해야/XSV+EC/*",
        ),
        component_entry("가구", "NNG"),
        component_entry("별", "XSN"),
        component_entry("로", "JKB"),
    ]);
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Determiner),
        ..CompileOptions::default()
    };
    let full_pos = compile_with_full_pos_and_resource("전", options.clone(), Arc::clone(&resource));
    let embedded = compile_embedded_with_resource("전", options, resource);

    for matcher in [&full_pos, &embedded] {
        assert!(
            matcher
                .find_at_with_meta("시대를 전망해야 한다.".as_bytes(), 0)
                .is_none()
        );
        assert!(
            matcher
                .find_at_with_meta("전 가구별로 조사했다.".as_bytes(), 0)
                .is_some()
        );
    }
}

#[test]
fn determiner_accepts_a_dependent_counter_in_embedded_and_full_pos_profiles() {
    let resource = component_resource_from_entries([
        component_entry("몇", "MM"),
        component_entry("몇", "NR"),
        component_entry("몇몇", "MM"),
        component_entry("년", "NNB"),
        component_entry("년", "NNBC"),
        component_entry("년", "XSN"),
        component_entry("년", "XR"),
        component_entry("사람", "NNG"),
    ]);
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Determiner),
        ..CompileOptions::default()
    };
    let matchers = [
        compile_embedded_with_resource("몇", options.clone(), Arc::clone(&resource)),
        compile_with_full_pos_and_resource("몇", options, resource),
    ];

    for matcher in matchers {
        assert!(
            matcher
                .find_at_with_meta("그러나 지난 몇 년 동안 기다렸다.".as_bytes(), 0)
                .is_some()
        );
        assert!(
            matcher
                .find_at_with_meta("몇몇 사람이 왔다.".as_bytes(), 0)
                .is_none()
        );
    }
}

#[test]
fn runtime_nominal_component_remains_available_without_a_source_decomposition() {
    let matcher = compile_with_full_pos(
        "명사",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
    );

    assert!(
        matcher
            .find_at_with_meta("복합명사를".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn independent_mot_analyses_preserve_the_written_boundary() {
    let resource = component_resource_from_entries([
        component_entry("못", "MAG"),
        component_entry("못", "NNG"),
        component_entry("못했", "VA"),
        component_entry("못하", "VA"),
        component_entry("하다", "NNG"),
        component_entry("다", "EF"),
        component_entry("하", "VV"),
        component_entry("했", "VV+EP"),
        component_entry("겠", "EP"),
        component_entry("어요", "EF"),
        component_entry("박", "VV"),
        component_entry("았", "EP"),
    ]);
    let matches = |query: &str, text: &str| {
        compile_embedded_with_resource(query, CompileOptions::default(), Arc::clone(&resource))
            .find_at_with_meta(text.as_bytes(), 0)
            .is_some()
    };

    assert!(!matches("adv:못", "일을 못했다"));
    assert!(!matches("n:못", "일을 못했다"));
    assert!(!matches("n:못", "형보다 못하다"));
    assert!(matches("adv:못", "못 하겠어요"));
    assert!(matches("n:못", "못 하겠어요"));
    assert!(matches("adv:못", "일을 못 했다"));
    assert!(matches("n:못", "일을 못 했다"));
    assert!(matches("n:못", "못 박았어요"));
}

#[test]
fn smart_components_require_matching_pos_and_typed_token_paths() {
    let resource = component_resource_from_entries([
        component_entry("그", "NP"),
        component_entry("그", "MM"),
        component_entry("때", "NNG"),
        component_entry("그때", "NP"),
        component_entry("남", "NNG"),
        component_entry("남", "VV+EC"),
        component_entry("아있", "VV"),
        component_entry("는", "ETM"),
        component_entry("그러했", "VA+EP"),
        component_entry("던", "ETM"),
        component_entry("그", "VV"),
        component_entry("러", "EC"),
        component_entry("나", "VX+EF"),
        component_entry("그러나", "MAJ"),
        component_entry("진출", "NNG"),
        component_entry("한", "NNG"),
        component_entry("한", "XSV+ETM"),
        component_entry("일본기업들", "NNG"),
        component_entry("이", "JKS"),
    ]);
    let matches = |query: &str, pos, text: &str| {
        compile_embedded_with_resource(
            query,
            CompileOptions {
                global_pos: Some(pos),
                ..CompileOptions::default()
            },
            Arc::clone(&resource),
        )
        .find_at_with_meta(text.as_bytes(), 0)
        .is_some()
    };

    assert!(!matches(
        "남",
        CoarsePos::Pronoun,
        "그때부터 남아있는 사람들이 왔다."
    ));
    assert!(!matches(
        "그",
        CoarsePos::Determiner,
        "그러했던 것처럼 달라졌다."
    ));
    assert!(!matches(
        "나다",
        CoarsePos::Verb,
        "그러나 중남미 경제는 회복했다."
    ));
    assert!(!matches(
        "한",
        CoarsePos::Noun,
        "진출한 일본기업들이 늘었다."
    ));
    assert!(matches("그", CoarsePos::Pronoun, "그때부터 달라졌다."));
}

#[test]
fn whole_nominal_source_component_survives_a_shorter_particle_split() {
    let matcher = compile_embedded_with_component(
        "주의",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
    );
    let crossing = compile_embedded_with_component(
        "본주",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
    );

    assert!(
        matcher
            .find_at_with_meta("자본주의".as_bytes(), 0)
            .is_some()
    );
    assert!(
        crossing
            .find_at_with_meta("자본주의".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn unambiguous_source_compound_keeps_a_leading_component_before_particles() {
    let resource = component_resource_from_entries([
        component_entry("물", "NNG"),
        component_expression_entry("물줄기", "NNG", "물/NNG/*+줄기/NNG/*"),
        component_entry("는", "JX"),
    ]);
    let matcher = compile_embedded_with_resource(
        "물",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        resource,
    );

    assert!(
        matcher
            .find_at_with_meta("물줄기는".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn modifier_led_nominal_path_keeps_exact_tail_but_not_a_whole_adverb_component() {
    let resource = component_resource_from_entries([
        component_entry("어", "VV"),
        component_entry("느", "NNG"),
        component_entry("어느", "MM"),
        component_entry("어느", "NP"),
        component_entry("날", "NNG"),
        component_entry("날", "JKO"),
        component_entry("매", "MM"),
        component_entry("매", "NNG"),
        component_entry("일", "NNG"),
        component_entry("일", "JKO"),
        component_entry("매일", "MAG"),
        component_entry("아무", "MM"),
        component_entry("아무", "NP"),
        component_entry("나", "NP"),
        component_entry("나", "JKO"),
        component_entry("칠", "MM"),
        component_entry("칠", "NR"),
        component_entry("월", "NNG"),
        component_entry("월", "NNBC"),
        component_entry("소", "MM"),
        component_entry("소", "NNG"),
        component_entry("년", "NNG"),
        component_entry("년", "NNB"),
        component_entry("은", "JX"),
    ]);
    let day = compile_embedded_with_resource(
        "날",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        Arc::clone(&resource),
    );
    let every_day = compile_embedded_with_resource(
        "일",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        Arc::clone(&resource),
    );
    let anyone = compile_embedded_with_resource(
        "나",
        CompileOptions {
            global_pos: Some(CoarsePos::Pronoun),
            ..CompileOptions::default()
        },
        Arc::clone(&resource),
    );
    let month = compile_embedded_with_resource(
        "월",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        Arc::clone(&resource),
    );
    let year = compile_embedded_with_resource(
        "년",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        resource,
    );

    assert!(day.find_at_with_meta("어느날".as_bytes(), 0).is_some());
    assert!(every_day.find_at_with_meta("매일".as_bytes(), 0).is_none());
    assert!(anyone.find_at_with_meta("아무나".as_bytes(), 0).is_none());
    assert!(month.find_at_with_meta("칠월".as_bytes(), 0).is_some());
    assert!(year.find_at_with_meta("소년은".as_bytes(), 0).is_none());
}

#[test]
fn numeric_unit_path_keeps_only_a_dependent_noun_tail() {
    let resource = component_resource_from_entries([
        component_entry("년", "NNBC"),
        component_entry("간", "NNB"),
        component_entry("시", "NNBC"),
        component_entry("시간", "NNBC"),
        component_entry("명", "NNBC"),
        component_entry("사", "NNG"),
        component_entry("명사", "NNG"),
        component_entry("의", "JKG"),
    ]);
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Noun),
        ..CompileOptions::default()
    };
    let year = compile_embedded_with_resource("년", options.clone(), Arc::clone(&resource));
    let period = compile_embedded_with_resource("간", options.clone(), Arc::clone(&resource));
    let time = compile_embedded_with_resource("시간", options.clone(), Arc::clone(&resource));
    let ordinary_tail = compile_embedded_with_resource("사", options, resource);

    assert!(year.find_at_with_meta("1년간".as_bytes(), 0).is_some());
    assert_eq!(
        year.find_at_with_meta("1,500여 년간".as_bytes(), 0)
            .map(|matched| matched.span),
        Some("1,500여 ".len().."1,500여 년".len())
    );
    assert_eq!(
        year.find_at_with_meta("3 년간의".as_bytes(), 0)
            .map(|matched| matched.span),
        Some("3 ".len().."3 년".len())
    );
    // A comma between the number and the unit must not license the spaced path.
    assert!(year.find_at_with_meta("3, 년간".as_bytes(), 0).is_none());
    assert!(period.find_at_with_meta("1년간".as_bytes(), 0).is_some());
    assert!(period.find_at_with_meta("1년간의".as_bytes(), 0).is_some());
    assert!(time.find_at_with_meta("10시간".as_bytes(), 0).is_some());
    assert!(
        ordinary_tail
            .find_at_with_meta("197명사".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn compiled_predicate_plan_applies_ending_pos_requirements() {
    let verb = compile("가다", CompileOptions::default());
    let adjective = compile("예쁘다", CompileOptions::default());

    let imperative = verb.find_at_with_meta("어서 가라".as_bytes(), 0).unwrap();
    let exclamative = adjective
        .find_at_with_meta("꽃이 예뻐라".as_bytes(), 0)
        .unwrap();
    assert!(imperative.atoms[0].origins.iter().any(|origin| {
        origin
            .rule_path
            .iter()
            .any(|rule| rule.as_str() == "ending.imperative-ra")
    }));
    assert!(exclamative.atoms[0].origins.iter().any(|origin| {
        origin
            .rule_path
            .iter()
            .any(|rule| rule.as_str() == "ending.exclamative-aoeora")
    }));
}

#[test]
fn explicit_pos_smart_connective_ji_recovers_only_a_right_edge_suffix() {
    let explicit = compile(
        "주다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            ..CompileOptions::default()
        },
    );
    assert!(
        explicit
            .find_at_with_meta("나무를 심어주지".as_bytes(), 0)
            .is_some()
    );
    assert!(
        explicit
            .find_at_with_meta("나무를 심어주지는".as_bytes(), 0)
            .is_none()
    );

    let untagged = compile("주다", CompileOptions::default());
    assert!(
        untagged
            .find_at_with_meta("나무를 심어주지".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn compiled_predicate_plan_rejects_a_surface_attached_as_a_particle() {
    let matcher = compile("가다", CompileOptions::default());

    assert!(
        matcher
            .find_at_with_meta("친구가 먹었다.".as_bytes(), 0)
            .is_none()
    );
    assert!(
        matcher
            .find_at_with_meta("친구가 간다.".as_bytes(), 0)
            .is_some()
    );
    assert!(
        matcher
            .find_at_with_meta("어르신이 가셨다.".as_bytes(), 0)
            .is_some()
    );
    assert!(
        matcher
            .find_at_with_meta("내일 가십니다.".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn inflection_adverb_plan_matches_only_auxiliary_particles() {
    let matcher = compile("빨리", CompileOptions::default());

    for text in ["일을 빨리도 끝냈다.", "빨리는 끝냈다."] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "default inflection rejected the adverb-particle structure in {text}"
        );
    }
    assert!(
        matcher
            .find_at_with_meta("빨리가 답이다.".as_bytes(), 0)
            .is_none()
    );

    let literal = compile(
        "빨리",
        CompileOptions {
            expand: ExpandMode::Literal,
            ..CompileOptions::default()
        },
    );
    assert!(
        literal
            .find_at_with_meta("일을 빨리도 끝냈다.".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn dictionary_adverbial_i_requires_an_attested_adverb_structure() {
    let mut lexicons = Lexicons::embedded().expect("embedded lexicons must be valid");
    lexicons
        .load_enriched_predicates(
            "fixture.tsv",
            concat!(
                "lemma\tpos\talternation\tflags\toverrides\n",
                "빠르다\tVA\tSurfaceOnly\t\tlexical.dictionary-adverbial-i=빨리\n",
                "같다\tVA\tSurfaceOnly\t\tlexical.dictionary-adverbial-i=같이\n",
                "없다\tVA\tSurfaceOnly\t\tlexical.dictionary-adverbial-i=없이\n",
            ),
        )
        .expect("dictionary adverbial fixture must load");
    let lexicons = Arc::new(lexicons);
    let resource = component_resource_from_entries([
        component_entry("빨리", "MAG"),
        component_entry("같이", "MAG"),
        component_entry("없이", "MAG"),
        component_expression_entry("친구같이", "NNG+JKB", "친구/NNG/*+같이/JKB/*"),
    ]);
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Adjective),
        ..CompileOptions::default()
    };

    for (query, text) in [
        ("빠르다", "빨리 끝냈다."),
        ("같다", "같이 움직였다."),
        ("없다", "없이 진행했다."),
    ] {
        let matcher = compile_with_lexicons_and_resource(
            query,
            options.clone(),
            Arc::clone(&lexicons),
            Arc::clone(&resource),
        );
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "dictionary adverbial rejected {text}"
        );
    }

    let text = "친구같이 행동했다.";
    let matcher = compile_with_lexicons_and_resource(
        "같다",
        options,
        Arc::clone(&lexicons),
        Arc::clone(&resource),
    );
    assert!(
        matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
        "dictionary adverbial accepted a non-adverb structure in {text}"
    );
}

#[test]
fn adverb_particle_hosts_and_transitions_cover_complete_families() {
    let adverb_options = CompileOptions {
        global_pos: Some(CoarsePos::Adverb),
        ..CompileOptions::default()
    };
    let maybe = compile("혹시", adverb_options.clone());
    let far = compile("멀리", adverb_options.clone());
    let actually = compile("실제로", adverb_options);

    assert!(maybe.find_at_with_meta("혹시나".as_bytes(), 0).is_some());
    for text in ["멀리까지도", "멀리까지만", "멀리까지는"] {
        assert!(
            far.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "adverb particle graph rejected {text}"
        );
    }
    assert!(
        actually
            .find_at_with_meta("실제로는커녕".as_bytes(), 0)
            .is_some()
    );
    assert!(maybe.find_at_with_meta("혹시가".as_bytes(), 0).is_none());
    assert!(
        actually
            .find_at_with_meta("실제로커녕".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn adverb_particle_chain_survives_a_competing_nominal_particle_path() {
    let resource = component_resource_from_entries([
        component_entry("실제", "NNG"),
        component_entry("로", "JKB"),
        component_entry("는", "JX"),
        component_entry("가", "JKS"),
    ]);
    let matcher = compile_embedded_with_resource(
        "실제로",
        CompileOptions {
            global_pos: Some(CoarsePos::Adverb),
            ..CompileOptions::default()
        },
        resource,
    );

    assert!(
        matcher
            .find_at_with_meta("실제로는".as_bytes(), 0)
            .is_some()
    );
    assert!(
        matcher
            .find_at_with_meta("실제로가".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn compiled_plans_reject_unlicensed_predicate_and_particle_surfaces() {
    let pretty = compile("예쁘다", CompileOptions::default());
    assert!(
        pretty
            .find_at_with_meta("꽃이 예쁜 모습이다".as_bytes(), 0)
            .is_some()
    );
    assert!(
        pretty
            .find_at_with_meta("꽃이 예쁘어 보인다".as_bytes(), 0)
            .is_none()
    );

    let see = compile(
        "보다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            boundary: BoundaryPolicy::Any,
            ..CompileOptions::default()
        },
    );
    assert!(
        see.find_at_with_meta("방을 보로 가다".as_bytes(), 0)
            .is_none()
    );

    let road = compile("길", CompileOptions::default());
    assert!(
        road.find_at_with_meta("길로 들어섰다".as_bytes(), 0)
            .is_some()
    );
    assert!(
        road.find_at_with_meta("길으로 들어섰다".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn compiled_nominal_plan_keeps_core_and_consumed_particle_span() {
    let matcher = compile("사용자", CompileOptions::default());
    let text = "사용자들에게 알렸다.";
    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("compiled nominal plan should consume a particle chain");

    assert_eq!(&text[matched.atoms[0].core.clone()], "사용자");
    assert_eq!(&text[matched.atoms[0].token.clone()], "사용자들에게");
    assert!(
        matched.atoms[0].origins[0]
            .rule_path
            .iter()
            .any(|rule| rule.as_str() == "particle.plural")
    );
}

#[test]
fn compiled_nominal_plan_enforces_particle_transitions() {
    let matcher = compile("사용자", CompileOptions::default());

    for text in ["사용자는은", "사용자도만"] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
            "accepted forbidden particle chain {text}"
        );
    }
}

#[test]
fn compiled_nominal_plan_covers_particle_transition_families() {
    let matcher = compile("사용자", CompileOptions::default());

    for text in [
        "사용자까지도 왔다.",
        "사용자까지만 왔다.",
        "사용자까지는 왔다.",
        "사용자까지만은 허용한다.",
        "사용자로부터의 요청이다.",
        "사용자에게로 보냈다.",
        "사용자에서부터 시작했다.",
        "사용자에의 의존이다.",
        "사용자조차도 동의했다.",
        "사용자마저도 동의했다.",
        "사용자들로부터의 요청이다.",
        "사용자로서도 참여했다.",
        "사용자로써는 부족하다.",
    ] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "rejected particle transition family: {text}"
        );
    }
    for text in [
        "사용자는에게",
        "사용자도까지",
        "사용자까지도만",
        "사용자들로부터까지만",
    ] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
            "accepted forbidden or overlong particle chain: {text}"
        );
    }
}

#[test]
fn forced_nominal_host_consumes_a_complete_particle_chain_without_a_dictionary_entry() {
    let resource = component_resource_from_entries([
        component_entry("신", "NNG"),
        component_entry("조", "NNG"),
        component_entry("어", "NNG"),
        component_entry("는", "JX"),
    ]);
    let matcher = compile_with_full_pos_and_resource(
        "신조어",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        resource,
    );

    for valid in ["신조어는 늘어난다.", "신조어로써도 쓰인다."] {
        assert!(
            matcher.find_at_with_meta(valid.as_bytes(), 0).is_some(),
            "rejected forced nominal particle host {valid:?}"
        );
    }
    for invalid in ["신조어하다", "옛신조어는"] {
        assert!(
            matcher.find_at_with_meta(invalid.as_bytes(), 0).is_none(),
            "accepted invalid forced nominal continuation {invalid:?}"
        );
    }
}

#[test]
fn any_nominal_phrase_keeps_a_particle_free_path_at_the_next_atom() {
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Noun),
        boundary: BoundaryPolicy::Any,
        ..CompileOptions::default()
    };
    for query in ["예금 이자", "예금 (이자 | 이론)"] {
        let matcher = compile_with_full_pos(query, options.clone());
        for (text, first_end, second_start, end) in [
            ("예금이자를 받았다.", 6, 6, 15),
            ("예금이 이자를 낳았다.", 9, 10, 19),
        ] {
            let matched = matcher.find_at_with_meta(text.as_bytes(), 0).unwrap();
            assert_eq!(matched.atoms[0].token, 0..first_end, "{query}: {text}");
            assert_eq!(matched.atoms[1].token, second_start..end, "{query}: {text}");
        }
        assert!(
            matcher
                .find_at_with_meta("예금이자".as_bytes(), 0)
                .is_some()
        );
        assert!(
            matcher
                .find_at_with_meta("예금이 자를".as_bytes(), 0)
                .is_none()
        );
    }
}

#[test]
fn smart_phrase_matches_a_joined_nominal_modifier_at_its_exact_boundary() {
    let resource = component_resource_from_entries([
        component_entry("따뜻", "XR"),
        component_entry("한", "XSA+ETM"),
        component_entry("강조", "NNG"),
        component_entry("의", "JKG"),
        component_entry("구름", "NNG"),
        component_entry("허위", "NNG"),
        component_entry("말", "NNG"),
        component_entry("는", "JX"),
        component_entry("은", "JX"),
        component_entry("강조의말", "NNP"),
    ]);
    for (query, joined, spaced, joined_head_end, spaced_head_end) in [
        ("따뜻한 구름", "따뜻한구름은", "따뜻한 구름은", 18, 19),
        ("강조의 허위", "강조의허위는", "강조의 허위는", 18, 19),
    ] {
        let matcher = compile_with_full_pos_and_resource(
            query,
            CompileOptions::default(),
            Arc::clone(&resource),
        );
        for (text, head_start, head_end) in
            [(joined, 9, joined_head_end), (spaced, 10, spaced_head_end)]
        {
            let matched = matcher.find_at_with_meta(text.as_bytes(), 0).unwrap();
            assert_eq!(matched.atoms[0].token, 0..9, "{text}");
            assert_eq!(matched.atoms[1].token, head_start..head_end, "{text}");
        }
    }
    let competing_name = compile_with_full_pos_and_resource(
        "강조의 말",
        CompileOptions::default(),
        Arc::clone(&resource),
    );
    assert!(
        competing_name
            .find_at_with_meta("강조의 말".as_bytes(), 0)
            .is_some()
    );
    assert!(
        competing_name
            .find_at_with_meta("강조의말".as_bytes(), 0)
            .is_none()
    );
    let modifier =
        compile_with_full_pos_and_resource("강조의 허위", CompileOptions::default(), resource);
    // An unrelated prefix or a non-nominal tail cannot establish this modifier.
    for text in ["재강조의허위", "강조의허위뿜"] {
        assert!(
            modifier.find_at_with_meta(text.as_bytes(), 0).is_none(),
            "{text}"
        );
    }
}

#[test]
fn smart_nominal_phrase_preserves_a_noun_that_overlaps_the_particle_path() {
    let matcher = compile_with_full_pos_and_resource(
        "상대성 이론",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("상대성", "NNG"),
            component_entry("이론", "NNG"),
            component_entry("이", "JKS"),
            component_entry("론", "JKB+JX"),
            component_entry("을", "JKO"),
        ]),
    );
    for (text, second_start, end) in [
        ("상대성이론", 9, 15),
        ("상대성이론을", 9, 18),
        ("상대성 이론", 10, 16),
    ] {
        let found = matcher.find_at_with_meta(text.as_bytes(), 0).unwrap();
        assert_eq!(found.atoms[0].token, 0..9);
        assert_eq!(found.atoms[1].token, second_start..end);
    }
    assert!(
        matcher
            .find_at_with_meta("상대성이 론".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn composed_nominal_query_matches_a_contiguous_multi_node_subpath() {
    let prefix = compile_with_full_pos_and_resource(
        "경영전략",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("경영", "NNG"),
            component_entry("전략", "NNG"),
            component_entry("시스템", "NNG"),
        ]),
    );
    let internal = compile_with_full_pos_and_resource(
        "회사측",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("선박", "NNG"),
            component_entry("회사", "NNG"),
            component_entry("측", "NNG"),
            component_entry("에서", "JKB"),
            component_entry("는", "JX"),
        ]),
    );

    assert!(
        prefix
            .find_at_with_meta("경영전략시스템".as_bytes(), 0)
            .is_some()
    );
    assert!(
        internal
            .find_at_with_meta("선박회사측에서는".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn composed_nominal_query_rejects_one_node_and_predicate_suffix_paths() {
    let one_node = compile_with_full_pos_and_resource(
        "옆",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("빙원", "NNG"),
            component_entry("옆", "NNG"),
            component_entry("에", "JKB"),
        ]),
    );
    let predicate_suffix = compile_with_full_pos_and_resource(
        "잠식당",
        CompileOptions {
            global_pos: Some(CoarsePos::Noun),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("잠식", "NNG"),
            component_entry("당", "NNG"),
            component_entry("하", "XSV"),
            component_entry("기", "ETN"),
            component_entry("잠식당하기", "NNP"),
        ]),
    );

    assert!(
        one_node
            .find_at_with_meta("빙원옆에".as_bytes(), 0)
            .is_none()
    );
    assert!(
        predicate_suffix
            .find_at_with_meta("잠식당하기".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn compiled_nominal_plan_composes_particle_chains_with_copula_grammar() {
    let matcher = compile("사용자", CompileOptions::default());

    for text in [
        "대상은 사용자뿐이다.",
        "대상은 사용자뿐만이다.",
        "범위는 사용자까지다.",
        "범위는 사용자로부터였다.",
        "대상은 사용자뿐이었다.",
    ] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "rejected nominal-particle-copula structure: {text}"
        );
    }
    for text in [
        "대상은 사용자뿐다.",
        "대상은 사용자뿐였다.",
        "대상은 사용자뿐이.",
        "대상은 사용자뿐도만이다.",
        "범위는 사용자까지였.",
    ] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
            "accepted invalid nominal-particle-copula structure: {text}"
        );
    }
}

#[test]
fn compiled_nominal_plan_covers_dictionary_consensus_particle_families() {
    let matcher = compile("사용자", CompileOptions::default());

    for text in [
        "사용자께서 오셨다.",
        "사용자같이 처리한다.",
        "사용자대로 둔다.",
        "사용자더러 말했다.",
        "사용자마다 다르다.",
        "사용자만큼 빠르다.",
        "사용자밖에 없다.",
        "사용자보고 말했다.",
        "사용자보다 빠르다.",
        "사용자뿐 남았다.",
        "사용자처럼 행동한다.",
        "사용자커녕 아무도 없다.",
        "사용자께서는 오셨다.",
        "사용자뿐만 남았다.",
        "사용자는커녕 아무도 없다.",
        "사용자들마다 다르다.",
        "사용자보다도 빠르다.",
        "사용자나 관리자가 처리한다.",
        "사용자나마 남았다.",
        "사용자라도 처리한다.",
        "관리자와 같은 권한을 가진 사용자이라도 본인 확인은 필요하다.",
        "사용자랑 관리자가 처리한다.",
    ] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "rejected dictionary particle family: {text}"
        );
    }
    for text in [
        "사용자이나",
        "사용자이나마",
        "사용자이랑",
        "사용자은커녕",
        "사용자ㄴ커녕",
    ] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
            "accepted invalid dictionary particle allomorph: {text}"
        );
    }
}

#[test]
fn compiled_gi_nominalizer_consumes_only_valid_particle_chains() {
    for boundary in [BoundaryPolicy::Smart, BoundaryPolicy::Token] {
        let matcher = compile(
            "걷다",
            CompileOptions {
                boundary,
                ..CompileOptions::default()
            },
        );
        for (text, token) in [
            ("매일 걷기가 즐겁다.", "걷기가"),
            ("오래 걷기를 권했다.", "걷기를"),
            ("걷기에서도 배운다.", "걷기에서도"),
        ] {
            let matched = matcher
                .find_at_with_meta(text.as_bytes(), 0)
                .unwrap_or_else(|| panic!("rejected nominalized particle chain {text}"));
            let atom = &matched.atoms[0];
            assert_eq!(&text[atom.token.clone()], token);
            assert!(
                atom.origins[0]
                    .rule_path
                    .iter()
                    .any(|rule| rule.as_str() == "ending.nominalizer-gi")
            );
            assert!(
                atom.origins[0]
                    .rule_path
                    .iter()
                    .any(|rule| rule.as_str().starts_with("particle."))
            );
        }

        for text in [
            "걷기이 어렵다.",
            "걷기을 권했다.",
            "걷기으로 충분하다.",
            "걷기가를 권했다.",
        ] {
            assert!(
                matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
                "accepted invalid nominalized particle chain {text}"
            );
        }
    }
}

#[test]
fn compiled_mieum_nominalizer_consumes_only_valid_particle_chains() {
    for boundary in [BoundaryPolicy::Smart, BoundaryPolicy::Token] {
        let matcher = compile(
            "걷다",
            CompileOptions {
                boundary,
                ..CompileOptions::default()
            },
        );
        for (text, token) in [
            ("매일 걸음이 이어진다.", "걸음이"),
            ("오랜 걸음을 기록했다.", "걸음을"),
            ("걸음에서도 특징이 드러난다.", "걸음에서도"),
            ("걸음으로 건강을 지킨다.", "걸음으로"),
        ] {
            let matched = matcher
                .find_at_with_meta(text.as_bytes(), 0)
                .unwrap_or_else(|| panic!("rejected nominalized particle chain {text}"));
            let atom = &matched.atoms[0];
            assert_eq!(&text[atom.token.clone()], token);
            assert!(
                atom.origins[0]
                    .rule_path
                    .iter()
                    .any(|rule| rule.as_str() == "ending.nominalizer")
            );
            assert!(
                atom.origins[0]
                    .rule_path
                    .iter()
                    .any(|rule| rule.as_str().starts_with("particle."))
            );
        }

        for text in [
            "걸음가 이어진다.",
            "걸음를 기록했다.",
            "걸음로 건강을 지킨다.",
            "걸음이를 기록했다.",
        ] {
            assert!(
                matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
                "accepted invalid nominalized particle chain {text}"
            );
        }
    }
}

#[test]
fn compiled_mieum_nominalizer_keeps_same_syllable_composition() {
    let resource = component_resource_from_entries([
        component_entry("봄", "NNG"),
        component_entry("이름", "NNG"),
        component_entry("으로써", "JKB"),
    ]);
    for (query, text) in [("보다", "봄으로써"), ("이르다", "이름으로써")] {
        let matcher = compile_with_full_pos_and_resource(
            query,
            CompileOptions::default(),
            Arc::clone(&resource),
        );
        let matched = matcher
            .find_at_with_meta(text.as_bytes(), 0)
            .unwrap_or_else(|| panic!("rejected composed nominalizer {query:?} in {text:?}"));
        assert_eq!(&text[matched.atoms[0].token.clone()], text);
        assert!(matched.atoms[0].origins.iter().any(|origin| {
            origin
                .rule_path
                .iter()
                .any(|rule| rule.as_str() == "ending.nominalizer")
        }));
    }

    let matcher = compile_with_full_pos_and_resource(
        "보다",
        CompileOptions::default(),
        Arc::clone(&resource),
    );
    for invalid in ["봄가", "봄으로써를"] {
        assert!(
            matcher.find_at_with_meta(invalid.as_bytes(), 0).is_none(),
            "accepted invalid composed nominalizer chain {invalid:?}"
        );
    }
}

#[test]
fn any_boundary_keeps_invalid_suffix_candidates_and_extends_valid_tokens() {
    let matcher = compile(
        "걷다",
        CompileOptions {
            boundary: BoundaryPolicy::Any,
            ..CompileOptions::default()
        },
    );
    let valid = "걷기가";
    let matched = matcher
        .find_at_with_meta(valid.as_bytes(), 0)
        .expect("any boundary should retain a valid nominalizer candidate");
    assert_eq!(&valid[matched.atoms[0].token.clone()], valid);
    assert!(matcher.find_at_with_meta("걷기을".as_bytes(), 0).is_some());
}

#[test]
fn compiled_phrase_plan_joins_verified_atoms_without_a_surface_product() {
    let mut options = CompileOptions::default();
    options.phrase.max_gap = 4;
    let matcher = compile("권한 검증하다", options);
    let text = "권한을 먼저 검증했다";
    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("compiled phrase should join atom spans");

    assert_eq!(matched.atoms.len(), 2);
    assert_eq!(matched.span, 0..text.len());
}

#[test]
fn compiled_canonical_plan_matches_nfd_inflection() {
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let matcher = compile("걷다", options);
    let text = "천천히 걸었습니다".nfd().collect::<String>();

    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("canonical plan should verify an NFD continuation");
    assert_eq!(matched.span.end, text.len());
}

#[test]
fn compiled_vcp_plan_accepts_corpus_attestations_and_licensed_contraction() {
    let matcher = compile("이다", CompileOptions::default());

    for fixture in VCP_BOUNDARY_FIXTURES
        .iter()
        .filter(|fixture| fixture.gold_vcp)
    {
        assert!(
            matcher
                .find_at_with_meta(fixture.text.as_bytes(), 0)
                .is_some(),
            "compiled VCP plan rejected {} ({})",
            fixture.case_name,
            fixture.text
        );
    }
    assert!(
        matcher
            .find_at_with_meta("학생이여서 참석했다.".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn compiled_vcp_plan_uses_complete_nominal_and_particle_hosts() {
    let resource = component_resource_from_entries([
        component_entry("상표", "NNG"),
        component_entry("구경거리", "NNG"),
        component_entry("학교", "NNG"),
        component_entry("대학", "NNG"),
        component_entry("매", "NNG"),
        component_entry("매일", "MAG"),
    ]);
    let matcher = compile_with_full_pos_and_resource("이다", CompileOptions::default(), resource);

    for text in [
        "버버리는 회사 상표다.",
        "끔찍한 구경거리였다.",
        "범위는 학교까지였다.",
        "대상은 대학뿐이다.",
        "대상은 대학뿐이었다.",
    ] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
            "rejected complete copula frame: {text}"
        );
    }
    for text in [
        "대학다.",
        "대학였다.",
        "대학여서 갔다.",
        "매일 만났다.",
        "다.",
        "학교다른.",
    ] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
            "accepted invalid copula frame: {text}"
        );
    }
}

#[test]
fn smart_vcp_corpus_fixtures_apply_component_evidence() {
    let matcher = compile("이다", CompileOptions::default());
    assert!(
        matcher.plan().atoms[0]
            .programs
            .iter()
            .all(|branch| branch.decision.is_structural())
    );

    for fixture in VCP_BOUNDARY_FIXTURES {
        assert_eq!(
            matcher
                .find_at_with_meta(fixture.text.as_bytes(), 0)
                .is_some(),
            fixture.gold_vcp,
            "component-aware result differed for {} ({})",
            fixture.case_name,
            fixture.text
        );
    }
}

#[test]
fn smart_predicate_component_preserves_nominalizer_particle_validation() {
    let matcher = compile("걷다", CompileOptions::default());

    for text in ["걷기이 어렵다.", "걷기을 권했다.", "걷기가를 권했다."] {
        assert!(
            matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
            "component evidence bypassed nominalizer particle validation for {text}"
        );
    }
    assert!(
        matcher
            .find_at_with_meta("걷기가 어렵다.".as_bytes(), 0)
            .is_some()
    );
}

#[test]
fn local_analysis_candidates_preserve_window_limit_errors() {
    let matcher = compile("권한", CompileOptions::default());
    let text = format!("{}권한", "가".repeat(90));
    let candidates = matcher.local_analysis_candidates(text.as_bytes());

    assert!(!candidates.is_empty());
    assert!(candidates.iter().all(|candidate| matches!(
        candidate.window,
        Err(kfind_matcher::AnalysisWindowError::RawBytes { .. })
    )));
}

#[test]
fn canonical_vcp_corpus_fixtures_preserve_union_without_an_exact_resource_surface() {
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let matcher = compile("이다", options);

    for fixture in VCP_BOUNDARY_FIXTURES {
        let decomposed = fixture.text.nfd().collect::<String>();
        assert_eq!(
            matcher
                .find_at_with_meta(decomposed.as_bytes(), 0)
                .is_some(),
            fixture.gold_vcp,
            "canonical union result differed for {} ({})",
            fixture.case_name,
            fixture.text
        );
    }
    assert!(
        matcher.plan().atoms[0]
            .programs
            .iter()
            .all(|branch| branch.decision.is_structural())
    );
}

#[test]
fn compiled_vcp_environment_is_canonical_normalization_safe() {
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let matcher = compile("이다", options);
    let accepted = "학교여서".nfd().collect::<String>();
    let rejected = "학생이여서".nfd().collect::<String>();

    assert!(matcher.find_at_with_meta(accepted.as_bytes(), 0).is_some());
    assert!(matcher.find_at_with_meta(rejected.as_bytes(), 0).is_none());
}

#[test]
fn nominal_overrides_preserve_replacement_and_alias_contracts() {
    for (query, override_form, rejected) in [
        ("나", "내가", "나가"),
        ("너", "네가", "너가"),
        ("저", "제가", "저가"),
    ] {
        let matcher = compile(query, CompileOptions::default());
        assert!(
            matcher
                .find_at_with_meta(override_form.as_bytes(), 0)
                .is_some(),
            "{query} must accept {override_form}"
        );
        assert!(
            matcher.find_at_with_meta(rejected.as_bytes(), 0).is_none(),
            "{query} must reject {rejected}"
        );
        let topic = format!("{query}는");
        assert!(matcher.find_at_with_meta(topic.as_bytes(), 0).is_some());
    }

    for (query, override_form, base_form) in [
        ("저", "제 생각", "저의 생각"),
        ("누구", "누가 왔다", "누구를 기다렸다"),
    ] {
        let matcher = compile(query, CompileOptions::default());
        assert!(
            matcher
                .find_at_with_meta(override_form.as_bytes(), 0)
                .is_some()
        );
        assert!(matcher.find_at_with_meta(base_form.as_bytes(), 0).is_some());
    }
}

#[test]
fn nominal_topic_contraction_covers_the_pronoun_family() {
    for (query, contracted, full) in [
        ("이거", "이건", "이거는"),
        ("그거", "그건", "그거는"),
        ("저거", "저건", "저거는"),
    ] {
        let matcher = compile(
            query,
            CompileOptions {
                global_pos: Some(CoarsePos::Pronoun),
                ..CompileOptions::default()
            },
        );
        assert!(
            matcher
                .find_at_with_meta(contracted.as_bytes(), 0)
                .is_some(),
            "{query} must accept contracted topic form {contracted}"
        );
        assert!(
            matcher.find_at_with_meta(full.as_bytes(), 0).is_some(),
            "{query} must preserve full topic form {full}"
        );
        let compound = format!("{contracted}물");
        assert!(
            matcher.find_at_with_meta(compound.as_bytes(), 0).is_none(),
            "{query} must not leak the contraction into {compound}"
        );
    }

    let other_pronoun = compile(
        "누구",
        CompileOptions {
            global_pos: Some(CoarsePos::Pronoun),
            ..CompileOptions::default()
        },
    );
    assert!(
        other_pronoun.plan().atoms[0]
            .programs
            .iter()
            .all(|branch| branch.anchor.as_ref() != "누건".as_bytes())
    );
}

#[test]
fn pronoun_copula_ending_contractions_require_source_structure() {
    for (query, text, expected) in [
        ("누구", "누군가가 왔다.", "누군가가"),
        ("무어", "무언가 새롭다.", "무언가"),
        ("무엇", "무언가는 남았다.", "무언가는"),
    ] {
        let matcher = compile_embedded_with_component(
            query,
            CompileOptions {
                global_pos: Some(CoarsePos::Pronoun),
                ..CompileOptions::default()
            },
        );
        let matched = matcher
            .find_at_with_meta(text.as_bytes(), 0)
            .unwrap_or_else(|| panic!("{query} must match {text}"));
        assert_eq!(&text[matched.span], expected);
    }

    let unsupported = compile_embedded_with_resource(
        "누구",
        CompileOptions {
            global_pos: Some(CoarsePos::Pronoun),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("누군가", "NP"),
            component_entry("가", "JKS"),
        ]),
    );
    assert!(
        unsupported
            .find_at_with_meta("누군가가 왔다.".as_bytes(), 0)
            .is_none()
    );
}

#[test]
fn lost_span_copula_anchor_requires_the_complete_source_structure() {
    let matcher = compile_embedded_with_resource(
        "이다",
        CompileOptions {
            global_pos: Some(CoarsePos::Adjective),
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_expression_entry("걸까", "NNB+VCP+EC", "것/NNB/*+이/VCP/*+ᆯ까/EC/*"),
            component_expression_entry("걸까", "NNB+VCP+EF", "것/NNB/*+이/VCP/*+ᆯ까/EF/*"),
        ]),
    );
    let text = "아니면 주변 어디에 남아있는 걸까?";
    let matched = matcher
        .find_at_with_meta(text.as_bytes(), 0)
        .expect("source-backed lost copula span must match");

    assert_eq!(&text[matched.span], "걸까");
    assert!(matched.atoms[0].origins.iter().any(|origin| {
        origin
            .rule_path
            .iter()
            .any(|rule| rule.as_str() == "contraction.geos-copula-rieul-kka")
    }));

    for pos in ["VV+EC", "NNB+VCP+ETM", "NNB+VCP+EC+VCP"] {
        let unsupported = compile_embedded_with_resource(
            "이다",
            CompileOptions {
                global_pos: Some(CoarsePos::Adjective),
                ..CompileOptions::default()
            },
            component_resource_from_entries([component_entry("걸까", pos)]),
        );
        assert!(
            unsupported
                .find_at_with_meta("걸까".as_bytes(), 0)
                .is_none(),
            "accepted invalid source path {pos}"
        );
    }
}

#[test]
fn fused_copula_endings_restore_the_whole_token_in_search_order() {
    let resource = component_resource_from_entries([
        component_entry("누굴까", "NP+VCP+EF"),
        component_entry("얼만데", "NNG+VCP+EC"),
        component_entry("갈까", "VV+EF"),
        component_entry("게", "NNB+VCP+EC"),
        component_entry("게", "NNB+JKS"),
        component_entry("언젠가", "NP+VCP+EC"),
        component_entry("언젠가", "MAG"),
    ]);
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Adjective),
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let matcher = compile_embedded_with_resource("이다", options, resource.clone());
    let text = "갈까? 꽃을 든 게 누굴까? 출발 날짜가 언젠가 물어봤어. 그래서 얼만데?";
    let nfd: String = text.nfd().collect();
    let expected = ["누굴까", "언젠가", "얼만데"];
    let expected_nfd: Vec<String> = expected
        .iter()
        .map(|surface| surface.nfd().collect())
        .collect();
    let expected_nfd: Vec<_> = expected_nfd.iter().map(String::as_str).collect();
    for (text, expected) in [(text, expected.as_slice()), (&nfd, expected_nfd.as_slice())] {
        let matches = matcher.find_all_with_meta(text.as_bytes());
        assert_eq!(
            matches
                .iter()
                .map(|matched| &text[matched.span.clone()])
                .collect::<Vec<_>>(),
            expected,
        );
        let next = matcher
            .find_at_with_meta(text.as_bytes(), matches[0].span.start + 1)
            .unwrap();
        assert_eq!(next.span, matches[1].span);
    }

    let phrase =
        compile_embedded_with_resource("\"정답\" adj:이다", CompileOptions::default(), resource);
    let text = "정답 누굴까?";
    let matched = phrase.find_at_with_meta(text.as_bytes(), 0).unwrap();
    assert_eq!(&text[matched.span], "정답 누굴까");
    assert!(
        phrase
            .find_candidate_line(text.as_bytes())
            .unwrap()
            .is_some()
    );
}

#[test]
fn fused_copula_question_survives_a_competing_object_boundary() {
    let matcher = compile_embedded_with_resource(
        "adj:이다",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("먹을", "VV+ETM"),
            component_entry("먹", "NNG"),
            component_entry("접을", "VV+ETM"),
            component_entry("접", "NNG"),
            component_entry("을", "JKO"),
            component_entry("걸", "VV"),
            component_entry("까", "EF"),
            component_entry("까요", "EF"),
            component_entry("걸까", "NNB+VCP+EF"),
            component_entry("걸까요", "NNB+VCP+EF"),
            component_entry("갈까", "VV+EF"),
        ]),
    );
    for (input, expected) in [
        ("저건 고양이가 먹을 걸까요?", Some("걸까요")),
        ("이건 나중에 접을 걸까?", Some("걸까")),
        ("집에 갈까?", None),
    ] {
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            let spans = matcher.find_all_with_meta(source.as_bytes());
            let surfaces: Vec<String> = spans
                .iter()
                .map(|matched| source[matched.span.clone()].nfc().collect())
                .collect();
            assert_eq!(
                surfaces,
                expected.into_iter().collect::<Vec<_>>(),
                "{source}"
            );
        }
    }
}

#[test]
fn omitted_copula_retains_nominal_analyses_alongside_competing_context() {
    let matcher = compile_embedded_with_resource(
        "adj:이다",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("차", "NNG"),
            component_entry("차", "VV"),
            component_entry("배", "NNG"),
            component_entry("배", "VV"),
            component_entry("실제", "NNG"),
            component_entry("진짜", "NNG"),
            component_entry("로", "JKB"),
            component_entry("과연", "MAG"),
            component_entry("분명", "MAG"),
            component_entry("먹을", "VV+ETM"),
            component_entry("먹", "NNG"),
            component_entry("을", "JKO"),
            component_entry("거", "NNB"),
            component_entry("거더군", "NNB+VCP+EF"),
            component_entry("거더군요", "NNB+VCP+EF"),
            component_entry("가", "VV"),
        ]),
    );
    for (input, expected) in [
        ("저게 과연 실제로 차랴?", Some("차랴")),
        ("저것이 과연 진짜로 배랴?", Some("배랴")),
        ("저건 실제로 분명 차렷다.", Some("차렷다")),
        ("저것이 실제로 분명 배렷다.", Some("배렷다")),
        ("알고 보니 강아지가 먹을 거더군.", Some("거더군")),
        ("알고 보니 강아지가 먹을 거더군요.", Some("거더군요")),
        ("누가 관아로 곧장 가랴?", None),
    ] {
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            let spans = matcher.find_all_with_meta(source.as_bytes());
            let surfaces: Vec<String> = spans
                .iter()
                .map(|matched| source[matched.span.clone()].nfc().collect())
                .collect();
            assert_eq!(
                surfaces,
                expected.into_iter().collect::<Vec<_>>(),
                "{source}"
            );
        }
    }
}

#[test]
fn aspirated_negative_connectives_keep_their_verified_particles() {
    for (query, text, expected) in [
        ("v:정하다", "아직 정치도 않았다.", Some("정치도")),
        ("v:정하다", "아직 정치는 않았다.", Some("정치는")),
        ("v:정하다", "아직 정칠 않았다.", Some("정칠")),
        ("adj:흔하다", "그런 이름은 흔친 않다.", Some("흔친")),
        ("adj:흔하다", "그런 이름은 흔치도 않다.", Some("흔치도")),
        ("v:정하다", "정치도 참여 대상이다.", None),
        ("v:정하다", "정치는 어렵다.", None),
        ("v:정하다", "정치도. 않았다.", None),
    ] {
        let matcher = compile_embedded_with_component(
            query,
            CompileOptions {
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
        );
        let decomposed: String = text.nfd().collect();
        for source in [text, &decomposed] {
            let expected: Vec<_> = expected
                .into_iter()
                .map(|part| {
                    let normalized: String = if source == text {
                        part.to_owned()
                    } else {
                        part.nfd().collect()
                    };
                    let start = source.find(&normalized).expect("expected surface in text");
                    start..start + normalized.len()
                })
                .collect();
            let returned: Vec<_> = matcher
                .find_all_with_meta(source.as_bytes())
                .into_iter()
                .map(|found| found.span)
                .collect();
            assert_eq!(returned, expected, "{query}, {source}");
        }
    }
}

#[test]
fn aspirated_negative_connective_needs_a_following_auxiliary_in_smart_search() {
    for (query, bare, licensed, interrupted) in [
        (
            "v:정하다",
            "정치 참여를 삼갔다.",
            "기한을 정치 도무지 못한다.",
            "정치. 않았다.",
        ),
        (
            "v:원하다",
            "원치 주민이 찾아왔다.",
            "그런 결과를 원치 마라.",
            "원치. 말았다.",
        ),
        (
            "adj:간단하다",
            "간단치 뒤에 단어가 온다.",
            "경로가 간단치 (결코) 않다.",
            "간단치. 않았다.",
        ),
    ] {
        for boundary in [
            BoundaryPolicy::Smart,
            BoundaryPolicy::Token,
            BoundaryPolicy::Any,
        ] {
            let matcher = compile_embedded_with_component(
                query,
                CompileOptions {
                    boundary,
                    normalization: NormalizationMode::Canonical,
                    ..CompileOptions::default()
                },
            );
            let contraction = bare
                .split_whitespace()
                .next()
                .expect("contracted form")
                .trim_end_matches('.');
            for (input, has_auxiliary) in [(bare, false), (licensed, true), (interrupted, false)] {
                let decomposed: String = input.nfd().collect();
                for (text, target) in [
                    (input, contraction.to_owned()),
                    (decomposed.as_str(), contraction.nfd().collect()),
                ] {
                    let expected =
                        (has_auxiliary || boundary != BoundaryPolicy::Smart).then(|| {
                            let start = text.find(&target).expect("contracted form");
                            start..start + target.len()
                        });
                    let matches = matcher.find_all_with_meta(text.as_bytes());
                    assert_eq!(
                        matches
                            .iter()
                            .map(|matched| matched.span.clone())
                            .collect::<Vec<_>>(),
                        expected.as_slice(),
                        "{boundary:?}: {query}, {text}",
                    );
                }
            }
        }
    }
}

#[test]
fn negative_connective_span_does_not_support_a_runtime_noun() {
    let resource = component_resource_from_entries([
        component_entry("반영", "NNG"),
        component_entry("변경", "NNG"),
        component_entry("되", "XSV"),
        component_entry("되", "NNG"),
        component_entry("덮이", "VV"),
        component_entry("지", "EC"),
        component_entry("지", "NNG"),
        component_entry("지", "NNB"),
        component_entry("나온", "VV+ETM"),
    ]);
    for text in [
        "설계에 반영되지 않았다. 밖에 나온 지 오래됐다.",
        "순서가 변경되지 못했다. 밖에 나온 지 오래됐다.",
        "덮이지 않았다. 밖에 나온 지 오래됐다.",
    ] {
        for boundary in [
            BoundaryPolicy::Smart,
            BoundaryPolicy::Token,
            BoundaryPolicy::Any,
        ] {
            let matcher = compile_embedded_with_resource(
                "n:지",
                CompileOptions {
                    boundary,
                    normalization: NormalizationMode::Canonical,
                    ..CompileOptions::default()
                },
                Arc::clone(&resource),
            );
            let decomposed: String = text.nfd().collect();
            for (source, target) in [
                (text, "지".to_owned()),
                (decomposed.as_str(), "지".nfd().collect()),
            ] {
                let expected: Vec<_> = source
                    .match_indices(&target)
                    .filter(|(start, _)| {
                        boundary == BoundaryPolicy::Any || source[..*start].ends_with(' ')
                    })
                    .map(|(start, _)| start..start + target.len())
                    .collect();
                let matches = matcher.find_all_with_meta(source.as_bytes());
                assert_eq!(
                    matches
                        .iter()
                        .map(|matched| matched.span.clone())
                        .collect::<Vec<_>>(),
                    expected,
                    "{boundary:?}: {source}",
                );
            }
        }
    }
}

#[test]
fn possibility_subject_keeps_independent_itda_roles() {
    let resource = component_resource_from_entries([
        component_entry("옮길", "VV+ETM"),
        component_entry("미끄러지는", "VV+ETM"),
        component_entry("어긴", "VV+ETM"),
        component_entry("있", "VV"),
        component_entry("있", "VA"),
        component_entry("다", "EF"),
    ]);
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let verb = compile_embedded_with_resource("v:있다", options.clone(), Arc::clone(&resource));
    let adjective = compile_embedded_with_resource("adj:있다", options, resource);
    for (text, modal) in [
        ("짐을 옮길 수가 있다. 잠시 거기 있자.", "있다"),
        (
            "여기서는 미끄러지는 수도 있습니다. 잠시 거기 있자.",
            "있습니다",
        ),
        ("먼저 약속을 어긴 수는 있었다. 잠시 거기 있자.", "있었다"),
    ] {
        let decomposed: String = text.nfd().collect();
        for (source, expected_adjective, expected_verb) in [
            (text, modal.to_owned(), "있자".to_owned()),
            (
                decomposed.as_str(),
                modal.nfd().collect(),
                "있자".nfd().collect(),
            ),
        ] {
            for (matcher, expected) in [(&verb, expected_verb), (&adjective, expected_adjective)] {
                let start = source.find(&expected).expect("expected predicate form");
                let expected_span = start..start + expected.len();
                let spans = matcher
                    .find_all_with_meta(source.as_bytes())
                    .into_iter()
                    .map(|matched| matched.span)
                    .collect::<Vec<_>>();
                assert_eq!(
                    spans.as_slice(),
                    std::slice::from_ref(&expected_span),
                    "{expected}: {source}",
                );
            }
        }
    }
}

#[test]
fn speculative_auxiliary_requires_a_predicate_host() {
    let resource = component_resource_from_entries([
        component_entry("찬", "VA+ETM"),
        component_entry("짠", "VA+ETM"),
        component_entry("좁은", "VA+ETM"),
        component_entry("찬가", "NNG"),
        component_entry("짠가", "NNP"),
        component_entry("좁은가", "NNP"),
        component_entry("를", "JKO"),
    ]);
    for (query, input, separate) in [
        (
            "찬가",
            "물이 찬가 싶었다. 찬가를 부르고 싶다.",
            Some("찬가를"),
        ),
        ("짠가", "국물이 짠가 싶어서 간을 봤다.", None),
        ("좁은가", "이 방이 좁은가 싶은데 다시 보자.", None),
    ] {
        let matcher = compile_embedded_with_resource(
            &format!("n:{query}"),
            CompileOptions {
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
            Arc::clone(&resource),
        );
        let decomposed: String = input.nfd().collect();
        for (text, noun) in [
            (input, separate.map(str::to_owned)),
            (
                decomposed.as_str(),
                separate.map(|word| word.nfd().collect::<String>()),
            ),
        ] {
            let expected = noun.map(|target| {
                let start = text.find(&target).expect("independent noun");
                start..start + target.len()
            });
            let spans: Vec<_> = matcher
                .find_all_with_meta(text.as_bytes())
                .into_iter()
                .map(|matched| matched.span)
                .collect();
            assert_eq!(spans, expected.as_slice(), "{query}: {text}");
        }
    }
}

#[test]
fn negative_auxiliary_requires_a_possible_preceding_connective() {
    let resource = component_resource_from_entries([
        component_entry("세수", "NNG"),
        component_entry("깊", "VA"),
        component_entry("같", "VA"),
        component_entry("지", "EC"),
        component_entry("는", "JX"),
    ]);
    // A long prefix places the start of the line outside the analysis window.
    let outside_window =
        "기록 ".repeat(kfind_matcher::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let incomplete = format!("{outside_window}꼬마가 세수를 않고 밥을 먹었다.");
    for (query, input, expected) in [
        ("adj:않다", "꼬마가 세수를 않고 밥을 먹었다.", None),
        ("v:않다", "꼬마가 세수를 않고 밥을 먹었다.", Some("않고")),
        ("adj:않다", "나는 ‘지금’ 말을 않고 떠났다.", None),
        ("v:않다", "나는 ‘지금’ 말을 않고 떠났다.", Some("않고")),
        ("adj:않다", "나는 (친구 앞에서) 말을 않고 있었다.", None),
        ("adj:않다", "그는 \"질문\"을 않고 돌아갔다.", None),
        (
            "adj:않다",
            "그는 “물이 깊지 않았다”라고 말했다.",
            Some("않았다"),
        ),
        ("adj:않다", "물이 깊지 않았다.", Some("않았다")),
        ("adj:않다", "예전과 같진 결코 않다.", Some("않다")),
        ("adj:아니하다", "물이 깊지 아니하다.", Some("아니하다")),
        ("adj:못하다", "성적은 예전만 못하다.", Some("못하다")),
        ("adj:않다", incomplete.as_str(), Some("않고")),
    ] {
        let matcher = compile_embedded_with_resource(
            query,
            CompileOptions {
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
            Arc::clone(&resource),
        );
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            let spans = matcher.find_all_with_meta(source.as_bytes());
            let surfaces: Vec<String> = spans
                .iter()
                .map(|matched| source[matched.span.clone()].nfc().collect())
                .collect();
            assert_eq!(
                surfaces,
                expected.into_iter().collect::<Vec<_>>(),
                "{source}"
            );
        }
    }
}

#[test]
fn indirect_ga_question_includes_its_particles() {
    let resource = component_resource_from_entries([
        component_entry("학생", "NNG"),
        component_entry("친구", "NNG"),
        component_entry("인가", "NNG"),
        component_entry("성공", "NNG"),
        component_entry("오해", "NNG"),
    ]);
    for (query, input, expected) in [
        ("adj:이다", "그가 학생인가는 모르겠다.", Some("인가는")),
        ("adj:이다", "그가 친구인가는 모르겠다.", Some("인가는")),
        (
            "adj:좋다",
            "어느 쪽이 좋은가는 아직 모른다.",
            Some("좋은가는"),
        ),
        (
            "v:읽다",
            "그가 책을 읽는가는 아직 모른다.",
            Some("읽는가는"),
        ),
        ("adj:이다", "인가는 곧 나온다.", None),
        ("n:인가", "인가는 곧 나온다.", Some("인가는")),
        ("adj:이다", "학생인가요?", Some("인가요")),
        (
            "adj:이다",
            "이 일이 성공인가에 따라 달라진다.",
            Some("인가에"),
        ),
        (
            "adj:이다",
            "그 결과가 성공인가에도 의문이 남았다.",
            Some("인가에도"),
        ),
        (
            "adj:좋다",
            "어느 쪽이 좋은가에는 이견이 있다.",
            Some("좋은가에는"),
        ),
        ("v:읽다", "책을 읽는가에도 관심이 있다.", Some("읽는가에도")),
        ("adj:이다", "그 판단이 오해인가도 모르겠다.", Some("인가도")),
        (
            "adj:공평하다",
            "공평한가와 공정한가를 따져 보자.",
            Some("공평한가와"),
        ),
    ] {
        let matcher = compile_embedded_with_resource(
            query,
            CompileOptions {
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
            Arc::clone(&resource),
        );
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            let spans = matcher.find_all_with_meta(source.as_bytes());
            let surfaces: Vec<String> = spans
                .iter()
                .map(|matched| source[matched.span.clone()].nfc().collect())
                .collect();
            assert_eq!(
                surfaces,
                expected.into_iter().collect::<Vec<_>>(),
                "{source}"
            );
        }
    }
}

#[test]
fn bare_adnominal_keeps_its_boundary_before_particle_like_continuations() {
    let matcher = compile_embedded_with_resource(
        "adj:이다",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("내", "NNG"),
            component_entry("매", "NNG"),
            component_entry("내일", "NNG"),
            component_entry("매일", "NNG"),
            component_entry("친구", "NNG"),
            component_entry("학생", "NNG"),
            component_entry("일", "NNG"),
            component_entry("은", "JX"),
            component_entry("에도", "JKB+JX"),
        ]),
    );
    for (input, expected) in [
        ("내일은 다시 와.", None),
        ("매일에도 예외는 있어.", None),
        ("학생일 가능성이 있다.", Some("일")),
        ("친구일 수도 있다.", Some("일")),
        ("학생인들 어떻게 알겠니?", Some("인들")),
        ("무슨 일인지 살펴봐.", Some("인지")),
    ] {
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            let spans = matcher.find_all_with_meta(source.as_bytes());
            let surfaces: Vec<String> = spans
                .iter()
                .map(|matched| source[matched.span.clone()].nfc().collect())
                .collect();
            assert_eq!(
                surfaces,
                expected.into_iter().collect::<Vec<_>>(),
                "{source}"
            );
        }
    }
}

#[test]
fn copula_quotative_checks_nominal_hosts_independently_of_predicate_analyses() {
    let matcher = compile_embedded_with_resource(
        "adj:이다",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("먹을", "VV+ETM"),
            component_entry("먹", "NNG"),
            component_entry("접을", "VV+ETM"),
            component_entry("접", "NNG"),
            component_entry("찾을", "VV+ETM"),
            component_entry("을", "JKO"),
            component_entry("을", "ETM"),
            component_entry("걸", "VV"),
            component_entry("걷", "VV"),
            component_entry("지", "VV"),
            component_entry("짓", "VV"),
            component_entry("일", "VV"),
            component_entry("일", "NNG"),
            component_entry("하", "NNB"),
            component_entry("하", "VV"),
            component_entry("거", "NNB"),
            component_entry("거", "VV"),
            component_entry("가", "VV"),
            component_entry("가지", "NNG"),
            component_entry("가지", "VV"),
            component_entry("새", "NNG"),
            component_entry("새", "VV"),
            component_entry("토끼", "NNG"),
            component_entry("책", "NNG"),
            component_entry("출력하", "VV"),
            // The resource includes alternative whole-word analyses for both surfaces.
            component_entry("가지라고", "VV+EC"),
            component_entry("새라는", "NNG"),
            component_entry("거래", "NNG"),
            component_entry("정리하랍니다", "VV+EF"),
        ]),
    );
    for (input, expected) in [
        ("강아지가 먹을 거라나?", Some("거라나")),
        ("이 종이는 나중에 접을 거라나?", Some("거라나")),
        ("동생이 찾을 거라나?", Some("거라나")),
        ("강아지가 먹을 거라고요?", Some("거라고요")),
        ("강아지가 먹을 거라는 소문을 들었다.", Some("거라는")),
        ("그게 먹을 거란 소문이 돌았다.", Some("거란")),
        ("포장한 게 가지란 설명을 들었다.", Some("가지란")),
        ("그 동물이 새란 말을 처음 들었다.", Some("새란")),
        ("그 사람은 토끼라는군.", Some("토끼라는군")),
        ("그 동물이 새라는군요.", Some("새라는군요")),
        ("그게 가지라는군.", Some("가지라는군")),
        ("그 동물이 새라네.", Some("새라네")),
        ("그게 가지라지?", Some("가지라지")),
        ("포장한 게 가지라오.", Some("가지라오")),
        ("토끼라는데 귀가 짧다.", Some("토끼라는데")),
        ("그게 먹을 거라는데요.", Some("거라는데요")),
        ("그것이 책이라는군요.", Some("이라는군요")),
        ("그는 자료를 출력하란 지시를 내렸다.", None),
        ("그는 자료를 출력하라는군.", None),
        ("그는 자료를 출력하라네.", None),
        ("그는 자료를 출력하라지?", None),
        ("그는 자료를 출력하라오.", None),
        ("그는 자료를 출력하라는데요.", None),
        ("내일은 오래 걸을 거라나?", Some("거라나")),
        ("여기에 집을 지을 거라나?", Some("거라나")),
        ("그건 가지라고 했다.", Some("가지라고")),
        ("그게 가지라고요?", Some("가지라고요")),
        ("찾은 동물이 새라는 소식을 들었다.", Some("새라는")),
        ("그 동물이 새라나?", Some("새라나")),
        ("그게 가지래요.", Some("가지래요")),
        ("그게 가지다.", Some("다")),
        ("오늘 구조한 새라며?", Some("새라며")),
        ("그 동물이 새라면서 왜 자꾸 물어봐?", Some("새라면서")),
        ("이건 강아지가 먹을 거래요.", Some("거래요")),
        ("문제는 거래요.", None),
        ("조용히 정리하랍니다.", None),
        ("보람도 없는 일을 하라고 요구했다.", None),
        ("혼자 가라나?", None),
    ] {
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            let spans = matcher.find_all_with_meta(source.as_bytes());
            let ranges: Vec<_> = spans.iter().map(|matched| matched.span.clone()).collect();
            let expected: Vec<_> = expected
                .into_iter()
                .map(|surface| {
                    let decomposed: String = surface.nfd().collect();
                    let surface = if source == input {
                        surface
                    } else {
                        &decomposed
                    };
                    let start = source.find(surface).unwrap();
                    start..start + surface.len()
                })
                .collect();
            assert_eq!(ranges, expected, "{source}");
        }
    }
}

#[test]
fn negative_auxiliary_preserves_only_licensed_host_origins() {
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let compile = |query| {
        compile_embedded_with_resource(
            query,
            options.clone(),
            component_resource_from_entries([
                component_entry("끓", "VV"),
                component_entry("울", "VV"),
                component_entry("깊", "VA"),
                component_entry("적", "VV"),
                component_entry("적", "VA"),
                component_entry("울지", "NNP"),
                component_entry("울진", "NNP"),
                component_entry("지", "EC"),
                component_entry("지", "NNB"),
            ]),
        )
    };
    let adjective = compile("adj:않다");
    let verb = compile("v:않다");
    for (input, surface, adj, aux_verb) in [
        ("곰탕이 끓지 않고 식었다.", "않고", false, true),
        (
            "장지갑이 옆에 있어도 곰탕이 끓지 않고 식었다.",
            "않고",
            false,
            true,
        ),
        (
            "오징어를 넣었지만 우물이 깊지 않았다.",
            "않았다",
            true,
            true,
        ),
        ("흑진주를 건진 우물이 깊지 않았다.", "않았다", true, true),
        ("흑진주가 든 우물이 깊지 않았다.", "않았다", true, false),
        ("익진 곰탕이 끓지 않고 식었다.", "않고", true, true),
        ("곰탕은 끓지도 않았다.", "않았다", false, true),
        ("곰탕은 끓진 않았다.", "않았다", false, true),
        ("곰탕은 끓질 않았다.", "않았다", false, true),
        ("우물이 깊지 않고 좁다.", "않고", true, false),
        ("비가 적지 않았다.", "않았다", true, true),
        ("울지 않고 떠났다.", "않고", true, true),
        ("울진 않고 떠났다.", "않고", true, true),
        ("음식이 익지 않았다.", "않았다", true, true),
        ("끓지. 우물이 깊지 않았다.", "않았다", true, false),
    ] {
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            let needle = if source == input {
                surface.to_owned()
            } else {
                surface.nfd().collect()
            };
            let start = source.find(&needle).unwrap();
            let expected = start..start + needle.len();
            let matches = adjective.find_all_with_meta(source.as_bytes());
            assert_eq!(
                matches
                    .into_iter()
                    .map(|matched| matched.span)
                    .collect::<Vec<_>>(),
                adj.then_some(expected.clone())
                    .into_iter()
                    .collect::<Vec<_>>(),
                "{source}"
            );
            let matches = verb.find_all_with_meta(source.as_bytes());
            assert_eq!(matches[0].span, expected, "{source}");
            assert_eq!(
                matches[0].atoms[0].origins.iter().any(|origin| matches!(
                    verb.plan().atoms[0].analyses[usize::from(origin.analysis_index)].morphology,
                    kfind_query::Morphology::Predicate(ref predicate)
                        if predicate.pos == kfind_morph::PredicatePos::AuxiliaryVerb
                )),
                aux_verb,
                "{source}"
            );
        }
    }
}

#[test]
fn malda_preserves_auxiliary_origins_with_possible_hosts() {
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let matchers = [
        compile("v:말다", options.clone()),
        compile_embedded_with_resource(
            "v:말다",
            options,
            component_resource_from_entries([component_entry("걷", "VV")]),
        ),
    ];
    let incomplete = format!(
        "{} 그만 마.",
        "기록 ".repeat(kfind_matcher::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes)
    );
    for (input, expected) in [
        ("걱정 마.", Some(("마", false))),
        ("바닥이 미끄러우니 걷지 마요.", Some(("마요", true))),
        ("걷지는 마.", Some(("마", true))),
        ("그 파일은 건드리진 마요.", Some(("마요", true))),
        ("그는 끝내 웃고 말았다.", Some(("말았다", true))),
        (
            "이번만큼은 꼭 성공하고야 말겠어요.",
            Some(("말겠어요", true)),
        ),
        ("그림을 말았다.", Some(("말았다", false))),
        (incomplete.as_str(), Some(("마", true))),
        ("이건 마요네즈다.", None),
    ] {
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            for matcher in &matchers {
                let matches = matcher.find_all_with_meta(source.as_bytes());
                let spans_and_origins = matches
                    .iter()
                    .map(|matched| {
                        let surface = source[matched.span.clone()].nfc().collect::<String>();
                        let auxiliary = matched.atoms[0].origins.iter().any(|origin| {
                            matcher.plan().atoms[0].analyses[usize::from(origin.analysis_index)]
                                .fine_pos
                                == kfind_morph::FinePos::AuxiliaryVerb
                        });
                        (surface, auxiliary)
                    })
                    .collect::<Vec<_>>();
                let expected = expected.map(|(surface, auxiliary)| (surface.to_owned(), auxiliary));
                assert_eq!(
                    spans_and_origins,
                    expected.into_iter().collect::<Vec<_>>(),
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn negative_auxiliary_preserves_its_daga_construction() {
    let matcher = compile_embedded_with_resource(
        "adj:못하다",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        component_resource_from_entries([component_entry("붉", "VA")]),
    );
    for (input, surface, auxiliary) in [
        ("피는 붉다 못해 검은빛을 띠었다.", "못해", true),
        ("견디다 못한 그는 결국 사실을 털어놓았다.", "못한", true),
        ("더위에 참다가 못해 창문을 열었다.", "못해", true),
        ("사람이 성실하지 못하다.", "못하다", true),
        ("실력이 예전만 못하다.", "못하다", false),
        ("다 먹었다. 실력이 예전만 못하다.", "못하다", false),
    ] {
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            let matches = matcher.find_all_with_meta(source.as_bytes());
            assert_eq!(matches.len(), 1, "{source}");
            let matched = &matches[0];
            assert_eq!(
                source[matched.span.clone()].nfc().collect::<String>(),
                surface
            );
            assert_eq!(
                matched.atoms[0].origins.iter().any(|origin| matches!(
                    matcher.plan().atoms[0].analyses[usize::from(origin.analysis_index)].morphology,
                    kfind_query::Morphology::Predicate(ref predicate)
                        if predicate.pos == kfind_morph::PredicatePos::AuxiliaryAdjective
                )),
                auxiliary,
                "{source}"
            );
        }
    }
}

#[test]
fn attached_adjective_adnominal_preserves_a_complete_modifier_beside_nominal_paths() {
    let entries = [
        component_entry("고른", "VV+ETM"),
        component_entry("찾은", "VV+ETM"),
        component_entry("만든", "VV+ETM"),
        component_entry("만", "VV+ETM"),
        component_entry("좋", "VA"),
        component_entry("은", "ETM"),
        component_entry("좋은", "VA+ETM"),
        component_entry("물건", "NNG"),
    ];
    let competing_nouns = [
        component_entry("고른좋은", "NNG"),
        component_entry("찾은좋은", "NNG"),
        component_entry("기계좋은", "NNG"),
        component_entry("든좋은", "NNP"),
    ];
    for (with_nominal_paths, resource) in [
        (false, component_resource_from_entries(entries.clone())),
        (
            true,
            component_resource_from_entries(entries.into_iter().chain(competing_nouns)),
        ),
    ] {
        let matcher = compile_embedded_with_resource(
            "adj:좋다",
            CompileOptions {
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
            resource,
        );
        for (input, expected) in [
            ("고른좋은 물건", Some("좋은")),
            ("찾은좋은 물건", Some("좋은")),
            ("만든좋은 물건", Some("좋은")),
            ("기계좋은 물건", None),
        ] {
            let decomposed: String = input.nfd().collect();
            for source in [input, &decomposed] {
                let actual = matcher
                    .find_all_with_meta(source.as_bytes())
                    .into_iter()
                    .map(|matched| source[matched.span].nfc().collect::<String>())
                    .collect::<Vec<_>>();
                assert_eq!(
                    actual,
                    expected.into_iter().collect::<Vec<_>>(),
                    "{source}, competing nominal paths: {with_nominal_paths}"
                );
            }
        }
    }
}

#[test]
fn attached_adjective_adnominal_requires_a_complete_left_predicate() {
    let matcher = compile_embedded_with_resource(
        "adj:세다",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("게", "VCP+EC"),
            component_entry("인", "VCP+ETM"),
            component_entry("서약한", "VV+ETM"),
            component_entry("게셀", "NNP"),
            component_entry("셀", "VA+ETM"),
            component_entry("왕", "NNG"),
        ]),
    );
    for (input, expected) in [
        ("서약한셀 왕", Some("셀")),
        ("서약한게셀 왕", None),
        ("서약한 게셀 왕", None),
        ("인셀 왕", None),
    ] {
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            let actual = matcher
                .find_all_with_meta(source.as_bytes())
                .into_iter()
                .map(|matched| source[matched.span].nfc().collect::<String>())
                .collect::<Vec<_>>();
            assert_eq!(actual, expected.into_iter().collect::<Vec<_>>(), "{source}");
        }
    }
}

#[test]
fn directive_quotation_requires_a_head_for_the_preceding_adnominal() {
    let matcher = compile_embedded_with_resource(
        "v:가지다",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("넣", "VV"),
            component_entry("섞", "VV"),
            component_entry("을", "ETM"),
            component_entry("을", "JKO"),
            component_entry("을", "EC"),
            component_entry("볼", "VV+ETM"),
            component_entry("볼", "NNG"),
            component_entry("했다", "VV+EP+EF"),
            component_entry("부탁했다", "VV+EP+EF"),
            component_entry("곧바로", "MAG"),
            component_entry("분명히", "MAG"),
            component_entry("바로", "MAG"),
            component_entry("바", "NNB"),
            component_entry("로", "JKB"),
            component_entry("한", "VV+ETM"),
            component_entry("봤다", "VV+EP+EF"),
            component_entry("가지", "NNG"),
            component_entry("가지", "VV"),
            component_entry("것", "NNB"),
        ]),
    );
    for (input, matches) in [
        ("그건 볶음에 넣을 가지라고 했다.", false),
        ("소스에 섞을 가지라고 부탁했다.", false),
        ("그건 볶음에 넣을 가지라고 곧바로 했다.", false),
        ("“그건 볶음에 넣을 가지라고 곧바로 했다”라고 적었다.", false),
        (
            "\"그건 볶음에 넣을 가지라고 곧바로 했다\"라고 적었다.",
            false,
        ),
        (
            "‘소스에 섞을 가지라고 분명히 부탁했다’라는 기록이 있다.",
            false,
        ),
        ("“볶음에 넣을 것을 가지라고 곧바로 했다”라고 적었다.", true),
        ("볶음에 넣을 가지라고 곧바로 했다”라는 일부를 옮겼다.", true),
        ("소스에 섞을 가지라고 곧바로 분명히 부탁했다.", false),
        ("볶음에 넣을 것을 가지라고 곧바로 했다.", true),
        ("볶음에 넣을 가지라고 곧바로 한 사람을 봤다.", true),
        ("볶음에 넣을 가지라고 곧바로, 했다.", true),
        ("볶음에 넣을 가지라고 곧바로\u{2028}했다.", true),
        ("볶음에 넣을\u{2028}가지라고 곧바로 했다.", true),
        ("소스에 섞을\u{2029}가지라고 분명히 부탁했다.", true),
        ("소스에 섞을\n가지라고 분명히 부탁했다.", true),
        ("볶음에 넣을 가지라고 바로 했다.", true),
        ("볶음에 넣을 것을 가지라고 했다.", true),
        ("볶음에 넣을 가지라고 한 사람을 봤다.", true),
        ("넣을? 가지라고 했다.", true),
        ("인형 얼굴에 붙일 볼 가지라고 했다.", true),
        ("나중에 빚을 가지라고 했다.", true),
        ("그는 이 기회를 가지라고 했다.", true),
    ] {
        let decomposed: String = input.nfd().collect();
        for source in [input, &decomposed] {
            let needle = if source == input {
                "가지라고".to_owned()
            } else {
                "가지라고".nfd().collect()
            };
            let start = source.find(&needle).unwrap();
            let expected: Vec<_> = matches
                .then_some(start..start + needle.len())
                .into_iter()
                .collect();
            let spans: Vec<_> = matcher
                .find_all_with_meta(source.as_bytes())
                .into_iter()
                .map(|matched| matched.span)
                .collect();
            assert_eq!(spans, expected, "{source}");
        }
    }
}

#[test]
fn copula_omission_keeps_nominal_final_i_as_part_of_the_host() {
    let matcher = compile_embedded_with_resource(
        "adj:이다",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        component_resource_from_entries([
            component_entry("종", "NNG"),
            component_entry("종이", "NNG"),
            component_entry("오", "NR"),
            component_entry("오이", "NNG"),
            component_entry("차", "NNG"),
            component_entry("차이", "NNG"),
            component_entry("차이", "VV"),
            component_entry("사이", "NNG"),
            component_entry("사이죠", "NNP"),
            component_entry("연필", "NNG"),
            component_entry("이", "JKS"),
            component_entry("이", "JKB"),
            component_entry("이", "JX"),
            component_entry("한국", "NNP"),
            component_entry("에서", "JKB"),
        ]),
    );
    for (input, surface) in [
        ("요리 재료는 오이래요.", "오이래요"),
        ("이건 종이라고 했다.", "종이라고"),
        ("이건 차이라며 다시 확인했다.", "차이라며"),
        ("이게 오이라면 먹겠어요.", "오이라면"),
        ("그것이 종이라도 함부로 버릴 수는 없다.", "종이라도"),
        ("이게 종이라니 믿기지 않는다.", "종이라니"),
        ("재료가 종이라서 잘 찢어진다.", "종이라서"),
        ("재료가 종이네요.", "종이네요"),
        ("재료가 종이지만 제법 단단하다.", "종이지만"),
        ("그건 차이라서 다시 살펴봤어.", "차이라서"),
        ("우리는 친한 사이죠?", "사이죠"),
        ("이건 연필이래요.", "이래요"),
        ("이게 연필이라면 써 보겠어요.", "이라면"),
        ("한국에서라면 쉽게 해결된다.", "한국에서라면"),
    ] {
        let input_nfd: String = input.nfd().collect();
        let surface_nfd: String = surface.nfd().collect();
        for (source, expected) in [(input, surface), (&input_nfd, &surface_nfd)] {
            let start = source
                .find(expected)
                .expect("expected surface occurs in the text");
            let spans: Vec<_> = matcher
                .find_all_with_meta(source.as_bytes())
                .into_iter()
                .map(|matched| matched.span)
                .collect();
            let expected_span = start..start + expected.len();
            assert_eq!(
                spans.as_slice(),
                std::slice::from_ref(&expected_span),
                "{source}"
            );
        }
    }
}

#[test]
fn copula_ra_endings_keep_concessive_ambiguity_and_require_nominal_evidence() {
    let matcher = compile_embedded_with_resource(
        "adj:이다",
        CompileOptions::default(),
        component_resource_from_entries([
            component_entry("동생", "NNG"),
            component_entry("친구", "NNG"),
            component_entry("어머니", "NNG"),
            component_entry("가", "NNG"),
            component_entry("가", "VV"),
            component_entry("산책", "NNG"),
            component_entry("이라도", "JX"),
            component_entry("라면", "NNG"),
            component_entry("뭐", "NP"),
            component_entry("뭐", "MAG"),
            component_entry("하노", "NNP"),
            component_entry("하", "VV"),
            component_entry("노라", "EF"),
        ]),
    );
    let text = "동생이라네 친구라네 어머니시라니. 가라니? 산책이라도 하자. 뭐라고 해도 소용없다. 하노라. 라면을 먹자.";
    assert_eq!(
        matcher
            .find_all_with_meta(text.as_bytes())
            .iter()
            .map(|matched| &text[matched.span.clone()])
            .collect::<Vec<_>>(),
        ["이라네", "친구라네", "어머니시라니", "이라도", "뭐라고"],
    );
}

#[test]
fn retrospective_bieup_fusion_checks_nominal_hosts_and_competing_predicates() {
    let matcher = compile_embedded_with_resource(
        "adj:이다",
        CompileOptions::default(),
        component_resource_from_entries([
            component_entry("누구", "NP"),
            component_entry("의사", "NNG"),
            component_entry("거", "NNB"),
            component_entry("거", "VV"),
            component_entry("겁니다", "NNB+VCP+EF"),
            component_entry("가", "NNG"),
            component_entry("가", "VV"),
            component_entry("갑니다", "NNG+VCP+EF"),
            component_entry("갑니다", "VV+EF"),
            component_entry("아", "NNG"),
            component_entry("알", "VV"),
        ]),
    );
    let text = "누굽디까? 의삽디다. 겁디까? 갑디까? 압디까? 의사입디까?";
    assert_eq!(
        matcher
            .find_all_with_meta(text.as_bytes())
            .iter()
            .map(|matched| &text[matched.span.clone()])
            .collect::<Vec<_>>(),
        ["누굽디까", "의삽디다", "겁디까", "입디까"],
    );
}

#[test]
fn contracted_report_concessives_match_the_complete_connective() {
    let resource = component_resource_from_entries([
        component_entry("학생", "NNG"),
        component_entry("의사", "NNG"),
    ]);
    let cases = [
        (
            "v",
            "울다",
            "개똥이가 운대도 온 얼굴을 찡그릴 뿐이다. 아이가 운대도를 듣는다.",
            &["운대도"][..],
        ),
        (
            "v",
            "가다",
            "간대도 상관없다. 지금 가는대도 못 만난다.",
            &["간대도"],
        ),
        (
            "v",
            "읽다",
            "읽는대도, 읽었대도, 읽으시겠대도, 읽으래도, 읽는데도. 읽대도.",
            &[
                "읽는대도",
                "읽었대도",
                "읽으시겠대도",
                "읽으래도",
                "읽는데도",
            ],
        ),
        (
            "adj",
            "춥다",
            "춥대도 겉옷을 벗는다. 춥는대도 겉옷을 벗는다.",
            &["춥대도"],
        ),
        (
            "adj",
            "이다",
            "학생이래도 보호자가 필요하다. 의사래도 모를 수 있다.",
            &["이래도", "의사래도"],
        ),
        (
            "adj",
            "아니다",
            "오류가 아니래도 자세히 살펴본다.",
            &["아니래도"],
        ),
    ];
    let full_data = LexiconData {
        predicates: [
            ("울다", DataFinePos::Vv),
            ("가다", DataFinePos::Vv),
            ("읽다", DataFinePos::Vv),
            ("춥다", DataFinePos::Va),
            ("이다", DataFinePos::Vcp),
            ("아니다", DataFinePos::Vcn),
        ]
        .into_iter()
        .map(|(lemma, pos)| PredicateRecord {
            lemma: lemma.to_owned(),
            pos,
            alternation: DataAlternation::Regular,
            flags: Default::default(),
            overrides: Vec::new(),
            derivations: Vec::new(),
        })
        .collect(),
        ..LexiconData::default()
    };
    let mut lexicons = Lexicons::embedded().expect("embedded lexicons must be valid");
    lexicons
        .load_full_pos(
            &encode_pos_lexicon(&collect_pos_entries(&full_data)).expect("valid test POS"),
        )
        .expect("test full-POS lexicon must load");
    let lexicons = Arc::new(lexicons);
    for (pos, lemma, text, expected) in cases {
        let boundary = if lemma == "이다" {
            BoundaryPolicy::Smart
        } else {
            BoundaryPolicy::Token
        };
        for query in [format!("{pos}:{lemma}"), lemma.to_owned()] {
            let matcher = compile_with_lexicons_and_resource(
                &query,
                CompileOptions {
                    boundary,
                    ..CompileOptions::default()
                },
                Arc::clone(&lexicons),
                Arc::clone(&resource),
            );
            assert_eq!(
                matcher
                    .find_all_with_meta(text.as_bytes())
                    .iter()
                    .map(|matched| &text[matched.span.clone()])
                    .collect::<Vec<_>>(),
                expected,
                "{query}: {text}",
            );
        }
    }
}

#[test]
fn copula_reporting_and_ro_endings_preserve_explicit_and_omitted_spans() {
    let matcher = compile_embedded_with_resource(
        "adj:이다",
        CompileOptions::default(),
        component_resource_from_entries([
            component_entry("모양", "NNG"),
            component_entry("컴퓨터", "NNG"),
            component_entry("작가", "NNG"),
            component_entry("봄", "NNG"),
            component_entry("이야기", "NNG"),
            component_entry("이", "NP"),
            component_entry("이래", "VA+EF"),
            component_entry("미", "NNG"),
            component_entry("미래", "NNG"),
        ]),
    );
    let text = "모양이래? 컴퓨터래요. 작가시란다. 봄이로구나. 이야기로되. 이래? 성적은 미래요.";
    assert_eq!(
        matcher
            .find_all_with_meta(text.as_bytes())
            .iter()
            .map(|matched| &text[matched.span.clone()])
            .collect::<Vec<_>>(),
        [
            "이래",
            "컴퓨터래요",
            "작가시란다",
            "이로구나",
            "이야기로되",
            "이래",
            "미래요"
        ],
    );
}

#[test]
fn common_copula_endings_preserve_vowel_contraction_and_attached_alternatives() {
    let matcher = compile_embedded_with_resource(
        "adj:이다",
        CompileOptions::default(),
        component_resource_from_entries([
            component_entry("학생", "NNG"),
            component_entry("어디", "NP"),
            component_entry("모자", "NNG"),
            component_entry("영숙", "NNP"),
            component_entry("동생", "NNG"),
            component_entry("뭐야", "NP+VCP+EC"),
            component_entry("차례", "NNG"),
            component_entry("집", "NNG"),
            component_entry("아니", "VCN"),
            component_entry("철수", "NNP"),
            component_entry("친구", "NNG"),
            component_entry("하다", "NNG"),
            component_entry("하시", "NNG"),
            component_entry("하", "VV"),
            component_entry("다니", "EC"),
            component_entry("이자", "NNG"),
        ]),
    );
    // 철수야 can be an address or a predicate with an omitted subject.
    let text = "학생이자 어디니? 학생이에요. 모자예요. 영숙이예요. 동생이야. 뭐야? 차례네. 집예요. 아니예요. 철수야! 학생야. 집이야 언제든 비어 있다. 친구네 갔다. 하다니. 하시지요. 이자 비용이 올랐다.";
    assert_eq!(
        matcher
            .find_all_with_meta(text.as_bytes())
            .iter()
            .map(|matched| &text[matched.span.clone()])
            .collect::<Vec<_>>(),
        [
            "이자",
            "어디니",
            "이에요",
            "모자예요",
            "영숙이예요",
            "이야",
            "뭐야",
            "차례네",
            "철수야"
        ],
    );
}

#[test]
fn standalone_pronoun_subject_does_not_use_the_copula_ending_fallback() {
    let matcher = compile_with_full_pos_and_resource(
        "adj:이다",
        CompileOptions::default(),
        component_resource_from_entries([
            component_entry("이", "VCP"),
            component_entry("게", "EC"),
            component_entry("이게", "NP+JKS"),
            component_entry("뭐야", "NP+VCP+EC"),
        ]),
    );
    let text = "이게 뭐야?";
    assert_eq!(
        matcher
            .find_all_with_meta(text.as_bytes())
            .iter()
            .map(|matched| &text[matched.span.clone()])
            .collect::<Vec<_>>(),
        ["뭐야"],
    );
}

#[test]
fn direct_particle_plans_validate_the_attached_host_in_smart_mode() {
    let options = CompileOptions {
        global_pos: Some(CoarsePos::Particle),
        ..CompileOptions::default()
    };
    for (query, accepted, rejected) in [
        ("는", ["사용자는", "권한은"], ["사용자은", "권한는"]),
        ("로", ["길로", "학교로"], ["길으로", "집로"]),
        ("나", ["집이나", "바다나"], ["집나", "바다이나"]),
        ("나마", ["집이나마", "바다나마"], ["집나마", "바다이나마"]),
        ("라도", ["집이라도", "바다라도"], ["집라도", "사용자이라도"]),
        ("랑", ["집이랑", "바다랑"], ["집랑", "바다이랑"]),
    ] {
        let matcher = compile(query, options.clone());
        for text in accepted {
            assert!(
                matcher.find_at_with_meta(text.as_bytes(), 0).is_some(),
                "direct particle query {query:?} rejected {text:?}"
            );
        }
        for text in rejected {
            assert!(
                matcher.find_at_with_meta(text.as_bytes(), 0).is_none(),
                "direct particle query {query:?} accepted {text:?}"
            );
        }
    }
}

#[test]
fn untagged_smart_direct_particle_keeps_the_typed_surface() {
    let smart = compile("이", CompileOptions::default());
    assert!(smart.find_at_with_meta("집이".as_bytes(), 0).is_some());
    assert!(smart.find_at_with_meta("날씨가".as_bytes(), 0).is_none());

    let any = compile(
        "이",
        CompileOptions {
            boundary: BoundaryPolicy::Any,
            ..CompileOptions::default()
        },
    );
    assert!(any.find_at_with_meta("날씨가".as_bytes(), 0).is_some());
}

#[test]
fn direct_particle_plans_preserve_token_and_any_boundary_modes() {
    let token = compile(
        "는",
        CompileOptions {
            boundary: BoundaryPolicy::Token,
            ..CompileOptions::default()
        },
    );
    assert!(token.find_at_with_meta("는".as_bytes(), 0).is_some());
    assert!(token.find_at_with_meta("사용자는".as_bytes(), 0).is_none());

    let any = compile(
        "는",
        CompileOptions {
            boundary: BoundaryPolicy::Any,
            ..CompileOptions::default()
        },
    );
    assert!(any.find_at_with_meta("권한는".as_bytes(), 0).is_some());
}

fn compile(query: &str, options: CompileOptions) -> MorphMatcher {
    let lexicons = Arc::new(Lexicons::embedded().expect("embedded lexicons must be valid"));
    compile_with_lexicons(query, options, lexicons)
}

fn compile_embedded_with_component(query: &str, options: CompileOptions) -> MorphMatcher {
    compile_embedded_with_resource(query, options, component_resource())
}

fn compile_embedded_with_resource(
    query: &str,
    options: CompileOptions,
    resource: Arc<ComponentResource>,
) -> MorphMatcher {
    let lexicons = Arc::new(Lexicons::embedded().expect("embedded lexicons must be valid"));
    let analyzer = LexiconQueryAnalyzer::new(lexicons);
    let plan = Arc::new(compile_query(query, &options, &analyzer).expect("query must compile"));
    MorphMatcher::with_component_resource(plan, resource)
        .expect("component-aware matcher must build")
}

fn component_resource_from_entries(
    entries: impl IntoIterator<Item = MecabSourceMorphologyEntry>,
) -> Arc<ComponentResource> {
    let entries = entries.into_iter().collect::<Vec<_>>();
    let bytes = encode_component_resource([8; 32], &entries).expect("valid component entries");
    Arc::new(
        decode_component_resource("test", bytes, &[8; 32]).expect("component entries must decode"),
    )
}

fn compile_with_full_pos(query: &str, options: CompileOptions) -> MorphMatcher {
    compile_with_full_pos_and_resource(query, options, component_resource())
}

fn compile_with_full_pos_and_resource(
    query: &str,
    options: CompileOptions,
    resource: Arc<ComponentResource>,
) -> MorphMatcher {
    let mut lexicons = Lexicons::embedded().expect("embedded lexicons must be valid");
    let full_data = LexiconData {
        predicates: vec![PredicateRecord {
            lemma: "지다".to_owned(),
            pos: DataFinePos::Vx,
            alternation: DataAlternation::Regular,
            flags: Default::default(),
            overrides: Vec::new(),
            derivations: Vec::new(),
        }],
        nominals: vec![NominalRecord {
            lemma: "전체사전표식".to_owned(),
            pos: DataFinePos::Nng,
            flags: Default::default(),
            overrides: Vec::new(),
        }],
        ..LexiconData::default()
    };
    lexicons
        .load_full_pos(&encode_pos_lexicon(&collect_pos_entries(&full_data)).unwrap())
        .expect("test full-POS lexicon must load");
    compile_with_lexicons_and_resource(query, options, Arc::new(lexicons), resource)
}

fn compile_with_lexicons(
    query: &str,
    options: CompileOptions,
    lexicons: Arc<Lexicons>,
) -> MorphMatcher {
    compile_with_lexicons_and_resource(query, options, lexicons, component_resource())
}

fn compile_with_lexicons_and_resource(
    query: &str,
    options: CompileOptions,
    lexicons: Arc<Lexicons>,
    resource: Arc<ComponentResource>,
) -> MorphMatcher {
    let analyzer = LexiconQueryAnalyzer::new(lexicons);
    let plan = Arc::new(compile_query(query, &options, &analyzer).expect("query must compile"));
    if plan.requires_component_resource() {
        MorphMatcher::with_component_resource(plan, resource)
            .expect("component-aware matcher must build")
    } else {
        MorphMatcher::new(plan).expect("matcher must build")
    }
}

fn component_resource() -> Arc<ComponentResource> {
    static RESOURCE: OnceLock<Arc<ComponentResource>> = OnceLock::new();
    Arc::clone(RESOURCE.get_or_init(|| {
        let entries = [
            component_entry("매일", "MAG"),
            component_entry("매", "NNG"),
            component_entry("일", "VCP"),
            component_entry("걷", "VV"),
            component_entry("걸", "VV"),
            component_entry("었", "EP"),
            component_entry("어", "EF"),
            component_entry("어", "EC"),
            component_expression_entry("걸었어", "VV+EP+EF", "걸/VV/*+었/EP/*+어/EF/*"),
            component_expression_entry("왔", "VV+EP", "오/VV/*+았/EP/*"),
            component_entry("있", "VV"),
            component_entry("않", "VV"),
            component_entry("으니까", "EC"),
            component_entry("었다", "EP+EF"),
            component_entry("다는", "EF+ETM"),
            component_entry("다", "EF"),
            component_entry("는", "ETM"),
            component_entry("는", "JX"),
            component_expression_entry("위해", "VV+EC", "위하/VV/*+어/EC/*"),
            component_expression_entry("대해", "VV+EC", "대하/VV/*+어/EC/*"),
            component_entry("없", "VA"),
            component_entry("서는", "EC+JX"),
            component_entry("지는", "EC+JX"),
            component_entry("서를", "EC+JKO"),
            component_entry("지를", "EC+JKO"),
            component_entry("이렇", "VA"),
            component_entry("게", "EC"),
            component_entry("도", "JX"),
            component_expression_entry("이렇게", "MAG", "이렇게/MAG/*"),
            component_entry("메꾸", "VV"),
            component_entry("졌", "VX+EP"),
            component_entry("떨", "VV"),
            component_entry("진", "VX+ETM"),
            component_entry("떨어진", "VV+ETM"),
            component_entry("길", "VA"),
            component_entry("달라", "VA+EC"),
            component_entry("사", "NNG"),
            component_entry("사진", "NNG"),
            component_entry("만", "VV"),
            component_entry("들려", "EC"),
            component_expression_entry("만들려", "VV+EC", "만들/VV/*+려고/EC/*"),
            component_entry("한", "VA+ETM"),
            component_expression_entry("한다", "VV+EF", "하/VV/*+ㄴ다/EF/*"),
            component_entry("새", "MM"),
            component_entry("새", "NNG"),
            component_entry("기능", "NNG"),
            component_entry("문서", "NNG"),
            component_entry("학교", "NNG"),
            component_entry("학교에서", "NNG"),
            component_entry("자본주", "NNG"),
            component_expression_entry("자본주의", "NNG", "자본/NNG/*+주의/NNG/*"),
            component_entry("에", "NNG"),
            component_entry("에서", "JKB"),
            component_entry("서", "JKB"),
            component_entry("서", "EC"),
            component_entry("복합", "NNG"),
            component_entry("명사", "NNG"),
            component_entry("복합명사", "NNG"),
            component_entry("를", "JKO"),
            component_entry("너무", "MAG"),
            component_entry("너무", "NNG"),
            component_entry("빨", "NNG"),
            component_entry("빨라도", "VA+EC"),
            component_entry("제", "MM"),
            component_entry("제", "NP"),
            component_entry("나라", "NNG"),
            component_entry("한", "MM"),
            component_entry("한", "NR"),
            component_entry("박자", "NNG"),
            component_entry("주", "VV"),
            component_entry("지", "EC"),
            component_entry("주지", "NNG"),
            component_expression_entry("주지", "VV+EC", "주/VV/*+지/EC/*"),
            component_entry("온", "MM"),
            component_expression_entry("온", "VV+ETM", "오/VV/*+ᆫ/ETM/*"),
            component_entry("누군가", "NP"),
            component_expression_entry("누군가", "NP+VCP+EF", "누구/NP/*+이/VCP/*+ᆫ가/EF/*"),
            component_entry("무언가", "NNG"),
            component_expression_entry("무언가", "NP+VCP+EF", "무어/NP/*+이/VCP/*+ㄴ가/EF/*"),
            component_entry("어떤", "VA"),
            component_entry("어떤가", "MM+EC"),
            component_entry("가", "EC"),
            component_entry("지", "NNB"),
            component_entry("빼", "VV"),
            component_entry("놓", "VX"),
            component_entry("을", "ETM"),
            component_entry("볼", "VX+ETM"),
            component_entry("비춰볼", "VV+EC+VX+ETM"),
            component_entry("건", "NNB"),
            component_entry("건", "VV+ETM"),
            component_entry("스님", "NNG"),
            component_entry("사람", "NNG"),
            component_entry("기", "ETN"),
            component_entry("이", "JKS"),
            component_entry("을", "JKO"),
            component_entry("가", "JKS"),
            component_entry("를", "JKO"),
        ];
        let bytes = encode_component_resource(COMPONENT_RESOURCE_SOURCE_DIGEST, &entries)
            .expect("test component resource must encode");
        Arc::new(
            decode_component_resource("test", bytes, &COMPONENT_RESOURCE_SOURCE_DIGEST)
                .expect("test component resource must decode"),
        )
    }))
}

fn component_entry(surface: &str, pos: &str) -> MecabSourceMorphologyEntry {
    component_expression_entry(surface, pos, "*")
}

fn component_expression_entry(
    surface: &str,
    pos: &str,
    expression: &str,
) -> MecabSourceMorphologyEntry {
    MecabSourceMorphologyEntry {
        surface: surface.to_owned(),
        pos: pos.to_owned(),
        left_id: 1,
        right_id: 1,
        word_cost: -5_000,
        analysis_type: "*".to_owned(),
        start_pos: "*".to_owned(),
        end_pos: "*".to_owned(),
        expression: expression.to_owned(),
    }
}

#[test]
fn adverb_topic_canonical_candidates_keep_the_whole_syllable() {
    let matcher = compile_embedded_with_resource(
        "adv:때로",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..Default::default()
        },
        component_resource_from_entries([
            component_entry("때로", "MAG"),
            component_entry("때론", "MAG+JX"),
        ]),
    );
    for (surface, expected) in [("때론", true), ("때롬", false)] {
        let decomposed: String = surface.nfd().collect();
        let diagnostics = kfind_matcher::SearchDiagnostics::default();
        let matched = matcher.find_span_at_with_diagnostics(decomposed.as_bytes(), 0, &diagnostics);
        assert_eq!(matched, expected.then_some(0..decomposed.len()));
        assert!(
            !diagnostics.structural_verification_incomplete(),
            "{surface}"
        );
    }
}

#[test]
fn nominal_particle_canonical_candidates_keep_the_whole_syllable() {
    let matcher = compile_embedded_with_resource(
        "n:가",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..Default::default()
        },
        component_resource_from_entries([
            component_entry("가", "NNG"),
            component_entry("보증기간", "NNG"),
            component_entry("는", "JX"),
        ]),
    );
    for (surface, expected) in [("가는", true), ("보증기간이", false)] {
        let decomposed: String = surface.nfd().collect();
        let diagnostics = kfind_matcher::SearchDiagnostics::default();
        let matched = matcher.find_span_at_with_diagnostics(decomposed.as_bytes(), 0, &diagnostics);
        assert_eq!(
            matched,
            expected.then_some(0..decomposed.len()),
            "{surface}"
        );
        assert!(
            !diagnostics.structural_verification_incomplete(),
            "{surface}"
        );
    }
}

#[test]
fn dictionary_pos_excludes_invalid_expansion_and_preserves_query_composition() {
    let text = "자신의 문서와 완료 표식";
    for boundary in [
        BoundaryPolicy::Smart,
        BoundaryPolicy::Token,
        BoundaryPolicy::Any,
    ] {
        let options = CompileOptions {
            boundary,
            ..CompileOptions::default()
        };
        let wrong_pos = compile("pro:자신", options.clone());
        assert!(wrong_pos.find_span_at(text.as_bytes(), 0).is_none());

        let phrase = compile("pro:자신 lit:완료", options.clone());
        assert!(phrase.find_span_at(text.as_bytes(), 0).is_none());

        let alternative = compile("pro:자신 | lit:완료", options.clone());
        let span = alternative
            .find_span_at(text.as_bytes(), 0)
            .expect("the literal alternative must remain searchable");
        assert_eq!(&text[span], "완료");

        let surface = compile(
            "pro:자신",
            CompileOptions {
                expand: ExpandMode::Literal,
                ..options
            },
        );
        assert!(surface.find_span_at("자신".as_bytes(), 0).is_some());
    }
}

#[test]
fn predicate_canonical_candidates_keep_the_whole_syllable() {
    let matcher = compile_with_full_pos(
        "오다",
        CompileOptions {
            global_pos: Some(CoarsePos::Verb),
            normalization: NormalizationMode::Canonical,
            ..Default::default()
        },
    );
    for (surface, expected) in [
        ("왔는가", true),
        ("왔는가를", true),
        ("와서", true),
        ("왓슨", false),
    ] {
        let decomposed: String = surface.nfd().collect();
        let diagnostics = kfind_matcher::SearchDiagnostics::default();
        let matched = matcher.find_span_at_with_diagnostics(decomposed.as_bytes(), 0, &diagnostics);
        assert_eq!(
            matched,
            expected.then_some(0..decomposed.len()),
            "{surface}"
        );
        assert!(
            !diagnostics.structural_verification_incomplete(),
            "{surface}"
        );
    }
}

#[test]
fn canonical_exact_programs_do_not_end_before_a_hangul_coda() {
    for (query, pos, text, expected) in [
        ("이", CoarsePos::Determiner, "이 설명을 읽었다.", "이"),
        ("저", CoarsePos::Determiner, "저 아이가 젖었다.", "저"),
        ("나", CoarsePos::Pronoun, "나는 잘 냈다.", "나는"),
    ] {
        let matcher = compile_embedded_with_resource(
            query,
            CompileOptions {
                global_pos: Some(pos),
                normalization: NormalizationMode::Canonical,
                boundary: BoundaryPolicy::Any,
                ..CompileOptions::default()
            },
            component_resource(),
        );
        let decomposed: String = text.nfd().collect();
        for input in [text, decomposed.as_str()] {
            let surfaces: Vec<String> = matcher
                .find_all_with_meta(input.as_bytes())
                .iter()
                .map(|matched| input[matched.span.clone()].nfc().collect())
                .collect();
            assert_eq!(surfaces, [expected], "{query} {input}");
        }
    }
}

#[test]
fn canonical_attached_auxiliary_uses_original_span() {
    let resource = component_resource_from_entries([
        component_expression_entry("서", "VV+EC", "서/VV/*+어/EC/*"),
        component_entry("있", "VX"),
        component_entry("있었", "VX+EP"),
        component_entry("었", "EP"),
        component_entry("다", "EF"),
        component_expression_entry("열어", "VV+EC", "열/VV/*+어/EC/*"),
        component_expression_entry("뒀", "VX+EP", "두/VX/*+었/EP/*"),
    ]);

    for (query, haystack, expected) in [
        ("서다", "문 앞에 서있었다.", "서있었다"),
        ("서다", "문 앞에 서 있었다.", "서"),
        ("열다", "그는 창문을 열어뒀다.", "열어뒀다"),
    ] {
        let matcher = compile_with_full_pos_and_resource(
            query,
            CompileOptions {
                global_pos: Some(CoarsePos::Verb),
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
            Arc::clone(&resource),
        );
        let nfd_haystack: String = haystack.nfd().collect();
        let nfd_expected: String = expected.nfd().collect();
        for (text, target) in [(haystack, expected), (&nfd_haystack, &nfd_expected)] {
            let start = text.find(target).expect("fixture has the expected surface");
            assert_eq!(
                matcher.find_span_at(text.as_bytes(), 0),
                Some(start..start + target.len()),
                "{text}"
            );
        }
    }
}

#[test]
fn numeric_distributive_accepts_a_decomposed_unit_and_suffix() {
    let matcher = compile_embedded_with_resource(
        "n:개",
        CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..Default::default()
        },
        component_resource_from_entries([component_entry("개", "NNBC")]),
    );
    let text: String = "1개씩".nfd().collect();
    let unit: String = "개".nfd().collect();
    let diagnostics = kfind_matcher::SearchDiagnostics::default();
    assert_eq!(
        matcher.find_span_at_with_diagnostics(text.as_bytes(), 0, &diagnostics),
        Some(1..1 + unit.len())
    );
    assert!(!diagnostics.structural_verification_incomplete());
}

#[test]
fn structural_diagnostics_are_scoped_and_preserve_matches() {
    use kfind_matcher::SearchDiagnostics;
    for query in ["n:명사", "n:명사 n:사용자"] {
        let matcher = compile(query, CompileOptions::default());
        let text = format!("{} 복합명사 사용자", "가".repeat(70));
        let diagnostics = SearchDiagnostics::default();
        let matches = matcher
            .find_all_with_meta_limit_and_diagnostics(text.as_bytes(), 10, &diagnostics)
            .unwrap();
        assert_eq!(matches, matcher.find_all_with_meta(text.as_bytes()));
        assert!(diagnostics.structural_verification_incomplete(), "{query}");
        let clean = SearchDiagnostics::default();
        let result = matcher.find_span_at_with_diagnostics("복합명사 사용자".as_bytes(), 0, &clean);
        assert!(result.is_some(), "{query}");
        assert!(!clean.structural_verification_incomplete());
        assert!(diagnostics.structural_verification_incomplete());
    }
    for boundary in [BoundaryPolicy::Any, BoundaryPolicy::Token] {
        let matcher = compile(
            "n:명사",
            CompileOptions {
                boundary,
                ..Default::default()
            },
        );
        let diagnostics = SearchDiagnostics::default();
        assert!(
            matcher
                .find_span_at_with_diagnostics("명사".as_bytes(), 0, &diagnostics)
                .is_some()
        );
        assert!(!diagnostics.structural_verification_incomplete());
    }
}
