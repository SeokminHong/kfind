use std::ops::{ControlFlow, Range};

use super::*;
#[cfg(feature = "robust")]
use crate::expert::RecoveryRule;

#[cfg(all(feature = "robust", feature = "contextual-evidence"))]
#[test]
fn morph_queries_with_no_eligible_analysis_complete_without_matches() {
    use crate::expert::MatcherExt as _;

    let engine = Engine::new().unwrap();
    let source = "그래서 그렇게 그러다 다쳤다.";
    let query = "adj:그러다";
    assert!(
        engine
            .compile_morphology(query, &CompileOptions::default())
            .unwrap()
            .plan()
            .atoms[0]
            .analyses
            .is_empty()
    );
    for (fuzzy, precise) in [(true, false), (false, true), (true, true)] {
        let options = SearchQueryOptions {
            fuzzy,
            precise,
            ..SearchQueryOptions::default()
        };
        let matcher = engine.compile(query, options).unwrap();
        let result = matcher.search(source, SourceOptions::default());
        assert!(result.matches.is_empty());
        assert_eq!(result.progress.enumeration, SearchEnumeration::Complete);
        assert_eq!(result.progress.verification, SearchStatus::Complete);
        assert!(matches!(
            engine.compile("lit:그렇다", options),
            Err(SearchCompileError::Policy(
                SearchPolicyError::RequiresMorphology
            ))
        ));
    }
}

fn surfaces(source: &str, covering: &Range<usize>, parts: &[Range<usize>]) -> String {
    let parts = if parts.is_empty() {
        std::slice::from_ref(covering)
    } else {
        parts
    };
    parts.iter().map(|part| &source[part.clone()]).collect()
}

#[test]
fn structured_phrases_join_wrapped_text_without_joining_separate_sentences() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let query = "n:사용자 v:검증하다";
    let rows = [
        "**사용자**의 입력을",
        "검증**했다**. 사용자에게 알렸다.",
        "새 원문을 검증했다!",
        "사용자가 도착했다? 바로 문서를 검증했다.",
    ];
    for (source, scope) in [
        (rows.join("\n"), InputScope::Text),
        (
            rows.map(|line| format!("/// {line}")).join("\n"),
            InputScope::Comments,
        ),
        (
            rows.map(|line| format!("/// {}", line.replace("**", "")))
                .join("\n"),
            InputScope::Comments,
        ),
    ] {
        let output = engine
            .search(
                &source,
                query,
                SearchQueryOptions::default(),
                SourceOptions {
                    scope,
                    extension: "rs",
                    ..SourceOptions::default()
                },
            )
            .unwrap();
        let [hit] = output.matches.as_slice() else {
            panic!("expected only the wrapped sentence: {:?}", output.matches);
        };
        let atoms = &hit.routed.matched.atoms;
        for (index, expected) in ["사용자의", "검증했다"].iter().enumerate() {
            let fragments = hit
                .atoms
                .get(index)
                .map_or(&[][..], |atom| atom.token.as_slice());
            assert_eq!(&surfaces(&source, &atoms[index].token, fragments), expected);
        }
    }
}

#[test]
fn parser_budget_keeps_local_presentation_and_auto_keeps_raw_matches() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile("n:사용자 v:검증하다", SearchQueryOptions::default())
        .unwrap();
    let physical = "사용자가 입력을 검증했다.";
    let formatted = "**사용자**가 입력을 검증**했다**.";
    let reference_link = "[사용자][entry]가 입력을 검증**했다**.";
    let source = format!(
        "{physical}\n{reference_link}\n{formatted} {}\n\n[entry]: /docs\n",
        "text ".repeat(900_000)
    );
    let options = SourceOptions {
        extension: "md",
        ..SourceOptions::default()
    };
    let reference = matcher.search(
        &source,
        SourceOptions {
            scope: InputScope::Raw,
            ..options
        },
    );
    let auto = matcher.search(&source, options);
    assert_eq!(auto.matches.len(), 3);
    assert_eq!(
        auto.matches[0].routed.matched,
        reference.matches[0].routed.matched
    );
    assert_eq!(auto.progress.verification, reference.progress.verification);
    assert!(auto.progress.presentation_limited);
    assert!(!reference.progress.presentation_limited);

    let short = format!("{physical}\n{reference_link}\n{formatted}\n\n[entry]: /docs\n");
    let within_budget = matcher.search(&short, options);
    assert_eq!(auto.matches, within_budget.matches);
    assert!(!within_budget.progress.presentation_limited);

    let text = SourceOptions {
        scope: InputScope::Text,
        ..options
    };
    let text_large = matcher.search(&source, text);
    let text_short = matcher.search(&short, text);
    assert_eq!(text_large.matches, text_short.matches);
    assert!(text_large.progress.presentation_limited);

    let plain_line = format!("{} {physical}\n", "text ".repeat(900_000).trim_end());
    let plain = matcher.search(&plain_line, options);
    assert_eq!(plain.matches.len(), 1);
    assert!(!plain.progress.presentation_limited);

    let independent = format!("{}\n{formatted}.\n", "한글을 검색한다.\n".repeat(260_000));
    let batched = matcher.search(&independent, options);
    assert_eq!(batched.matches.len(), 1);
    assert!(!batched.progress.presentation_limited);
}

#[test]
fn local_markdown_batches_keep_code_and_html_comment_boundaries() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile("n:사용자 v:검증하다", SearchQueryOptions::default())
        .unwrap();
    let styled = "**사용자**의 입력을 검증**했다**.";
    let physical = "사용자가 입력을 검증했다.";
    let padding = "unrelated code data without matches.\n".repeat(60_000);
    for (opening, closing, physical_is_text) in [
        ("````rust", Some("`````"), true),
        ("  ~~~", Some("  ~~~"), true),
        ("<!--", Some("-->"), false),
        ("<!--", None, false),
    ] {
        let before = format!("{styled}\n\n{opening}\n{padding}{styled}\n");
        let close = closing.map_or_else(String::new, |line| format!("{line}\n\n{styled}\n"));
        let source = format!("{before}{physical}\n{padding}{close}");
        let head = 2..styled.len() - 3;
        let raw = before.len()..before.len() + physical.len() - 1;
        let end = source.len() - styled.len() - 1;
        let raw_is_text = physical_is_text.then(|| raw.clone());
        let tail = closing.map(|_| end + 2..end + styled.len() - 3);
        for (scope, inside) in [
            (InputScope::Text, raw_is_text),
            (InputScope::Auto, Some(raw)),
        ] {
            let output = matcher.search(
                &source,
                SourceOptions {
                    scope,
                    extension: "md",
                    ..SourceOptions::default()
                },
            );
            let spans = output
                .matches
                .iter()
                .map(|hit| hit.routed.matched.span.clone());
            let expected = std::iter::once(head.clone())
                .chain(inside)
                .chain(tail.clone());
            assert_eq!(
                spans.collect::<Vec<_>>(),
                expected.collect::<Vec<_>>(),
                "{opening} / {scope:?}"
            );
            assert!(output.progress.presentation_limited);
        }
    }
}

#[test]
fn local_markdown_uses_sentence_end_after_a_soft_line_break() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile("n:사용자 v:검증하다", SearchQueryOptions::default())
        .unwrap();
    let first = "**사용자**의 입력을\n";
    let second = "검증**했다**.";
    let padding = "아직 문장 끝에 도달하지 않았다면\n".repeat(110_000);
    let width = 64 * 1024 - first.len() - 1;
    let source = format!("{}\n{first}{second}\n{padding}", "a".repeat(width));
    let result = matcher.search(
        &source,
        SourceOptions {
            scope: InputScope::Text,
            ..SourceOptions::default()
        },
    );
    let [hit] = result.matches.as_slice() else {
        panic!("expected the single wrapped match: {:?}", result.matches);
    };
    assert_eq!(
        hit.routed.matched.span,
        width + 3..64 * 1024 + second.len() - 3
    );
}

#[test]
fn long_markdown_blocks_keep_the_same_physical_matches() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let query = "n:사용자 v:검증하다";
    let matcher = engine
        .compile(query, SearchQueryOptions::default())
        .unwrap();
    let whole = engine
        .compile_morphology(
            query,
            &CompileOptions {
                normalization: NormalizationMode::Canonical,
                ..CompileOptions::default()
            },
        )
        .unwrap();
    let line = "🙂 **사용자**의 입력을\t\t검증**했다**.\n";
    let phrase = "**사용자**의 입력을\n검증**했다**.\n";
    let inline = "🙂 *사용자*의 입력을 검증*했다*.\r\n";
    let plain = format!("{}{phrase}{inline}{}", line.repeat(1_500), line.repeat(10));
    let rich = format!(
        "{}**사용자**의 [입력을][entry]\n검증**했다**.\n\n[entry]: /검증\n",
        line.repeat(1_500)
    );
    let with_references = format!(
        "{}**사용자**의 [입력을][missing] 검증**했다**.\n\n[entry]: /input\n",
        "**사용자**의 [입력][ENTRY]을 검증**했다**.\n".repeat(1_500)
    );
    let distributed_references = format!(
        "{}\n[entry]: /first\n\n{}\n[ENTRY]: /duplicate\n[late]: /late\n\n{}",
        "**사용자**의 [입력][LATE]을 검증**했다**.\n".repeat(750),
        "**사용자**의 [입력][entry]을\n검증**했다**.\n".repeat(750),
        "**사용자**의 [입력][late]을 검증**했다**.\n".repeat(20),
    );
    let comments = plain
        .lines()
        .map(|line| format!("/// {line}\n"))
        .collect::<String>();
    let block = format!("/*\n{}", comments.replace("/// ", " * "));
    let block = format!("{block} */\n");

    for (source, format, scope) in [
        (plain, InputFormat::Markdown, InputScope::Text),
        (rich, InputFormat::Markdown, InputScope::Text),
        (with_references, InputFormat::Markdown, InputScope::Text),
        (
            distributed_references,
            InputFormat::Markdown,
            InputScope::Text,
        ),
        (comments, InputFormat::RustComments, InputScope::Comments),
        (block, InputFormat::RustComments, InputScope::Comments),
    ] {
        let reference = whole
            .find_all_structured(&source, format, usize::MAX, &SearchDiagnostics::default())
            .unwrap();
        let result = matcher.search(
            &source,
            SourceOptions {
                scope,
                extension: "rs",
                details: true,
                ..SourceOptions::default()
            },
        );
        assert_eq!(result.matches, reference);
        assert!(reference.len() >= 1_501);
    }
}

#[cfg(all(feature = "robust", feature = "contextual-evidence"))]
#[test]
fn shared_search_projects_recovered_and_standard_comments() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let query_options = SearchQueryOptions {
        fuzzy: true,
        precise: true,
        ..SearchQueryOptions::default()
    };
    let source_options = SourceOptions {
        scope: InputScope::Comments,
        extension: "rs",
        ..SourceOptions::default()
    };
    let text = "/// 답이 아니라면 고친다.\n\n/// 🙂 답이 아니**다면** 고친다.\n";
    let result = engine
        .search(text, "adj:아니다", query_options, source_options)
        .unwrap();
    assert_eq!(result.progress.verification, SearchStatus::Complete);
    let [standard, recovered] = result.matches.as_slice() else {
        panic!("expected both source ranges")
    };
    assert!(!standard.recovered);
    assert!(recovered.recovered);
    assert_eq!(
        surfaces(text, &recovered.routed.matched.span, &recovered.fragments),
        "아니다면"
    );

    let matcher = engine.compile("adj:아니다", query_options).unwrap();
    assert_eq!(matcher.search(text, source_options).matches, result.matches);
    // A source where the first match itself requires recovery catches policy bypasses.
    let recovered_only = "/// 🙂 답이 아니**다면** 고친다.\n";
    let full = matcher.search(recovered_only, source_options);
    assert_eq!(full.matches.len(), 1);
    assert!(full.matches[0].recovered);
    let limited = matcher.search(
        recovered_only,
        SourceOptions {
            limit: Some(1),
            ..source_options
        },
    );
    assert_eq!(limited.matches, full.matches);

    let mut visited = Vec::new();
    let progress = matcher.visit_matches(recovered_only, source_options, |hit| {
        visited.push(hit);
        false
    });
    assert_eq!(visited, full.matches);
    assert_eq!(progress.enumeration, SearchEnumeration::Stopped);
    assert_eq!(progress.verification, full.progress.verification);
    let first = matcher.search_first(recovered_only, source_options);
    assert_eq!(first.matches, full.matches);
    assert_eq!(first.progress.enumeration, SearchEnumeration::Limited);

    let detailed = matcher.search_first(
        recovered_only,
        SourceOptions {
            details: true,
            ..source_options
        },
    );
    let [hit] = detailed.matches.as_slice() else {
        panic!("{detailed:?}")
    };
    let [detail] = hit.recoveries.as_slice() else {
        panic!("{hit:?}")
    };
    assert_eq!(detail.observed, "아니다면");
    assert_eq!(detail.corrected, "아니라면");
    assert_eq!(detail.cost, 1);
    assert_eq!(detail.query_atom_index, 0);
    assert_eq!(&recovered_only[detail.source_edits[0].clone()], "다");
    assert!(
        hit.routed
            .matched
            .atoms
            .iter()
            .all(|atom| !atom.origins.is_empty())
    );
    assert!(full.matches[0].recoveries.is_empty());
    assert!(
        full.matches[0]
            .routed
            .matched
            .atoms
            .iter()
            .all(|atom| atom.origins.is_empty())
    );
}

#[cfg(all(feature = "robust", feature = "contextual-evidence"))]
#[test]
fn advanced_modes_keep_the_compiled_word_boundaries() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    for precise in [false, true] {
        let query = "adj:아니다 (v:고치다 | v:걷다)";
        let options = SearchQueryOptions {
            mode: SearchMode::Exact,
            fuzzy: true,
            precise,
            max_gap: Some(1),
            ..SearchQueryOptions::default()
        };
        let matcher = engine.compile(query, options).unwrap();
        for (text, span) in [
            (
                "🙂 아니다면 고친다. 갑자기아니다면 고친다.",
                "아니다면 고친다",
            ),
            (
                "🙂 아니다면 고친다. 갑자기아니다면 고친다.",
                "아니다면 고친다",
            ),
        ] {
            let result = matcher.search(text, SourceOptions::default());
            let [hit] = result.matches.as_slice() else {
                panic!("{result:?}")
            };
            assert_eq!(&text[hit.routed.matched.span.clone()], span);
            assert_eq!(hit.routed.query_atom_indices, [0, 1]);
            assert!(hit.recovered);
        }
    }
    for mode in [SearchMode::Exact, SearchMode::Broad] {
        let options = SearchQueryOptions {
            mode,
            precise: true,
            ..SearchQueryOptions::default()
        };
        let result = engine
            .search(
                "🙂 걸었다. 직전에 굳게 확인하였다.",
                "v:걷다",
                options,
                SourceOptions::default(),
            )
            .unwrap();
        assert_eq!(result.progress.verification, SearchStatus::Complete);
        let [hit] = result.matches.as_slice() else {
            panic!("{result:?}")
        };
        assert_eq!(hit.routed.matched.span, 5..14);
    }
}

#[cfg(all(feature = "robust", feature = "contextual-evidence"))]
#[test]
fn shared_search_combines_recovered_atoms_along_the_original_query_paths() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = SearchQueryOptions {
        fuzzy: true,
        precise: true,
        max_gap: Some(1),
        ..SearchQueryOptions::default()
    };
    let query = "adj:아니다 (v:고치다 | v:걷다 adj:아니다)";
    for markup in ["아니다면 걸었다 아니다면", "아니다면 걸었다 아니다면"]
    {
        let source = format!("/// 🙂 {markup}\n\n/// 아니다면 멀리 고친다.\n/// 고친다.\n");
        let result = engine
            .search(
                &source,
                query,
                options,
                SourceOptions {
                    scope: InputScope::Comments,
                    extension: "rs",
                    details: true,
                    ..SourceOptions::default()
                },
            )
            .unwrap();
        assert_eq!(result.progress.verification, SearchStatus::Complete);
        let [hit] = result.matches.as_slice() else {
            panic!("expected one recovered phrase: {:?}", result.matches);
        };
        assert_eq!(hit.routed.query_atom_indices, [0, 2, 3]);
        assert_eq!(&source[hit.routed.matched.span.clone()], markup);
        assert!(hit.recovered);
        let [first, last] = hit.recoveries.as_slice() else {
            panic!("expected evidence for both recovered atoms: {hit:?}");
        };
        assert_eq!((first.query_atom_index, last.query_atom_index), (0, 3));
        for (evidence, atom_position) in [(first, 0), (last, 2)] {
            let token = &hit.routed.matched.atoms[atom_position].token;
            let [edit] = evidence.source_edits.as_slice() else {
                panic!(
                    "expected one edit for atom {}: {evidence:?}",
                    evidence.query_atom_index
                );
            };
            assert!(token.start <= edit.start && edit.end <= token.end);
        }
    }

    let result = engine
        .search(
            "아니다면\n고친다.",
            "adj:아니다 v:고치다",
            options,
            SourceOptions::default(),
        )
        .unwrap();
    assert_eq!(result.progress.verification, SearchStatus::Complete);
    assert!(result.matches.is_empty());
}

#[test]
#[cfg(all(feature = "robust", feature = "contextual-evidence"))]
fn compound_search_preserves_a_recovered_atom_with_incomplete_precision() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let source = format!("/// 🙂 답이 아니**다면** {}.\n", "x".repeat(70));
    let output = engine
        .search(
            &source,
            "n:답 adj:아니다",
            SearchQueryOptions {
                fuzzy: true,
                precise: true,
                ..SearchQueryOptions::default()
            },
            SourceOptions {
                scope: InputScope::Comments,
                extension: "rs",
                details: true,
                ..SourceOptions::default()
            },
        )
        .unwrap();

    let [hit] = output.matches.as_slice() else {
        panic!("expected the compound occurrence: {:?}", output.matches);
    };
    assert_eq!(
        surfaces(&source, &hit.routed.matched.span, &hit.fragments),
        "답이 아니다면"
    );
    assert_eq!(hit.routed.query_atom_indices, [0, 1]);
    assert!(hit.recovered);
    assert!(
        hit.precision.iter().any(|decision| {
            decision.query_atom_index == 1 && decision.verification != SearchStatus::Complete
        }),
        "{:?}",
        hit.precision
    );
    assert_eq!(
        output.progress.verification,
        SearchStatus::VerificationLimit
    );
}

#[test]
#[cfg(all(feature = "robust", feature = "contextual-evidence"))]
fn detailed_precision_reports_supported_and_unresolved_interpretations() {
    let component = encode_component_resource(
        COMPONENT_RESOURCE_SOURCE_DIGEST,
        &[
            component_entry("보냈", "VV+EP"),
            component_entry("다", "EF"),
        ],
    )
    .unwrap();
    let mut engine = Engine::with_component_resource(component).unwrap();
    engine
        .load_predicate_frames(include_bytes!("../../../../data/frames/krdict.kfpf"))
        .unwrap();
    let matcher = engine
        .compile(
            "v:보내다",
            SearchQueryOptions {
                precise: true,
                ..SearchQueryOptions::default()
            },
        )
        .unwrap();
    let source = "/// 🙂 **보냈**다.";
    let options = SourceOptions {
        scope: InputScope::Comments,
        extension: "rs",
        ..SourceOptions::default()
    };
    let simple = matcher.search(source, options);
    let detailed = matcher.search(
        source,
        SourceOptions {
            details: true,
            ..options
        },
    );
    let ([simple_hit], [detailed_hit]) = (simple.matches.as_slice(), detailed.matches.as_slice())
    else {
        panic!("expected one match per output: {simple:?}, {detailed:?}");
    };
    assert_eq!(
        simple_hit.routed.matched.span,
        detailed_hit.routed.matched.span
    );
    assert_eq!(simple_hit.fragments, detailed_hit.fragments);
    assert_eq!(simple.progress, detailed.progress);
    assert!(simple_hit.precision.is_empty());
    let [decision] = detailed_hit.precision.as_slice() else {
        panic!("{:?}", detailed_hit.precision)
    };
    assert!(
        decision
            .alternatives
            .iter()
            .any(|interpretation| interpretation.predicate.is_none())
    );
    assert!(
        decision
            .alternatives
            .iter()
            .any(
                |interpretation| interpretation.predicate.as_deref() == Some("보내다")
                    && interpretation.supports_query_origin == Some(true)
            )
    );
}

#[test]
#[cfg(all(feature = "robust", feature = "contextual-evidence"))]
fn optional_observation_does_not_change_precision_for_long_context() {
    let mut engine = Engine::with_component_resource(component_resource()).unwrap();
    engine
        .load_predicate_frames(include_bytes!("../../../../data/frames/krdict.kfpf"))
        .unwrap();
    let source = format!("사용자가 입력을 {} 검증했다.", "새로운 ".repeat(160));
    let base = SourceOptions {
        scope: InputScope::Raw,
        ..SourceOptions::default()
    };
    for query in ["n:사용자", "n:사용자 n:입력", "v:검증하다"] {
        let matcher = engine
            .compile(
                query,
                SearchQueryOptions {
                    precise: true,
                    ..SearchQueryOptions::default()
                },
            )
            .unwrap();
        let simple = matcher.search(&source, base);
        let mut detailed = matcher.search(
            &source,
            SourceOptions {
                details: true,
                ..base
            },
        );
        assert_eq!(simple.matches.len(), 1, "{query}");
        assert_eq!(detailed.matches.len(), 1, "{query}");
        assert!(detailed.matches[0].precision.iter().any(|observation| {
            observation.query_atom_index == 0 && observation.verification != SearchStatus::Complete
        }));
        assert_eq!(simple.progress, detailed.progress, "{query}");
        for hit in &mut detailed.matches {
            hit.precision.clear();
            for atom in &mut hit.routed.matched.atoms {
                atom.origins.clear();
            }
        }
        assert_eq!(simple.matches, detailed.matches, "{query}");
    }
}

#[test]
#[cfg(feature = "robust")]
fn a_first_raw_atom_leaves_later_recovery_windows_unexamined() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile(
            "v:읽다",
            SearchQueryOptions {
                fuzzy: true,
                ..SearchQueryOptions::default()
            },
        )
        .unwrap();
    let first_word = "읽었다";
    let late_word = "읽었다";
    let preceding = format!("{first_word}.\r\n{}", "다른 문장입니다.\r\n".repeat(3_500));
    let source = format!("{preceding}{late_word}.\n읽{}\n", "가".repeat(120));
    let options = SourceOptions {
        scope: InputScope::Raw,
        ..SourceOptions::default()
    };
    let complete = matcher.search(&source, options);
    assert_eq!(
        complete
            .matches
            .iter()
            .map(|hit| hit.routed.matched.span.clone())
            .collect::<Vec<_>>(),
        [
            0..first_word.len(),
            preceding.len()..preceding.len() + late_word.len()
        ]
    );
    assert_eq!(
        complete.progress.verification,
        SearchStatus::VerificationLimit
    );
    let first = matcher.search_first(&source, options);
    assert_eq!(first.matches, complete.matches[..1]);
    assert_eq!(first.progress.enumeration, SearchEnumeration::Limited);
    assert_eq!(first.progress.verification, SearchStatus::Complete);
    let visited = matcher.visit_matches(&source, options, |hit| {
        assert_eq!(hit, first.matches[0]);
        false
    });
    assert_eq!(visited.enumeration, SearchEnumeration::Stopped);
    assert_eq!(visited.verification, first.progress.verification);
}

#[test]
fn one_shot_and_prepared_search_agree_for_canonical_and_literal_modes() {
    let engine = Engine::new().unwrap();
    let source = "걸었다. 걸었다. **걸었다**";
    let exact = SearchQueryOptions {
        mode: SearchMode::Exact,
        ..SearchQueryOptions::default()
    };
    let options = SourceOptions {
        limit: Some(2),
        ..SourceOptions::default()
    };
    let prepared = engine
        .compile("v:걷다", exact)
        .unwrap()
        .search(source, options);
    let one_shot = engine.search(source, "v:걷다", exact, options).unwrap();
    assert_eq!(one_shot.matches, prepared.matches);
    assert_eq!(
        one_shot
            .matches
            .iter()
            .map(|hit| &source[hit.routed.matched.span.clone()])
            .collect::<Vec<_>>(),
        ["걸었다", "걸었다"]
    );
    assert_eq!(one_shot.progress.enumeration, SearchEnumeration::Limited);

    let literal = SearchQueryOptions {
        mode: SearchMode::Literal,
        ..SearchQueryOptions::default()
    };
    let hit = engine
        .search(source, "**걸었다**", literal, options)
        .unwrap();
    assert_eq!(hit.matches.len(), 1);
    assert_eq!(
        &source[hit.matches[0].routed.matched.span.clone()],
        "**걸었다**"
    );
    assert!(matches!(
        engine.compile(
            "걸어",
            SearchQueryOptions {
                derived: true,
                ..literal
            }
        ),
        Err(SearchCompileError::LiteralSearchOptions)
    ));
}

#[test]
fn scopes_preserve_physical_matches_and_report_a_truncated_result() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile("v:검증하다", SearchQueryOptions::default())
        .unwrap();
    let source = "const code = `// 검증했다`;\n// 🙂 검증**했다**.\n검증했다.\n";
    let by_scope = |scope| {
        matcher.search(
            source,
            SourceOptions {
                scope,
                extension: "ts",
                ..SourceOptions::default()
            },
        )
    };
    let comments = by_scope(InputScope::Comments);
    assert_eq!(comments.matches.len(), 1);
    assert_eq!(
        comments.matches[0]
            .fragments
            .iter()
            .map(|part| &source[part.clone()])
            .collect::<Vec<_>>(),
        ["검증", "했다"]
    );
    let auto = by_scope(InputScope::Auto);
    assert_eq!(auto.matches.len(), 3);
    assert_eq!(&auto.matches[1], &comments.matches[0]);
    assert_eq!(by_scope(InputScope::Raw).matches.len(), 2);

    for (limit, count, enumeration) in [
        (0, 0, SearchEnumeration::Limited),
        (1, 1, SearchEnumeration::Limited),
        (2, 1, SearchEnumeration::Complete),
    ] {
        let result = matcher.search(
            source,
            SourceOptions {
                scope: InputScope::Comments,
                extension: "ts",
                limit: Some(limit),
                ..SourceOptions::default()
            },
        );
        assert_eq!(result.matches.len(), count);
        assert_eq!(result.progress.enumeration, enumeration);
        assert_eq!(result.progress.verification, SearchStatus::Complete);
    }
}

#[cfg(all(feature = "robust", feature = "contextual-evidence"))]
#[test]
fn auto_merges_formatted_batches_with_physical_match_coordinates() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile(
            "n:답 adj:아니다",
            SearchQueryOptions {
                fuzzy: true,
                precise: true,
                ..SearchQueryOptions::default()
            },
        )
        .unwrap();
    for (line, extension) in [
        ("🙂 **답**이 아니**다면** 고친다.\n", "md"),
        ("/// 🙂 **답**이 아니**다면** 고친다.\n", "rs"),
    ] {
        let options = SourceOptions {
            extension,
            details: true,
            ..SourceOptions::default()
        };
        let single = matcher.search(line, options);
        let [each] = single.matches.as_slice() else {
            panic!("{single:?}")
        };
        let source = line.repeat(2_000);
        let complete = matcher.search(&source, options);
        assert_eq!(complete.matches.len(), 2_000);
        assert_eq!(complete.progress, single.progress);
        for (index, hit) in complete.matches.iter().enumerate() {
            let offset = index * line.len();
            assert_eq!(
                hit.routed.matched.span,
                each.routed.matched.span.start + offset..each.routed.matched.span.end + offset
            );
            assert_eq!(
                surfaces(&source, &hit.routed.matched.span, &hit.fragments),
                "답이 아니다면"
            );
            let [edit] = hit.recoveries.as_slice() else {
                panic!("{hit:?}")
            };
            assert_eq!(edit.source_edits.len(), 1);
            assert_eq!(&source[edit.source_edits[0].clone()], "다");
            assert_eq!(
                edit.source_edits[0].start,
                offset + each.recoveries[0].source_edits[0].start
            );
        }
        assert_eq!(
            matcher.search_first(&source, options).matches,
            complete.matches[..1]
        );
    }
}

#[test]
fn auto_finds_formatted_expressions_and_preserves_physical_searches() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = SearchQueryOptions::default();
    let query = "n:사용자 v:검증하다";
    let matcher = engine.compile(query, options).unwrap();
    for source in [
        "/// **사용자**의 입력을\n/// 검증**했다**.",
        "**사용자**의 입력을 검증**했다**.",
        "**사용자**의 입력을 *검증*한다.",
    ] {
        let output = matcher.search(source, SourceOptions::default());
        assert_eq!(output.matches.len(), 1, "{source}");
        let hit = &output.matches[0];
        assert_eq!(hit.routed.query_atom_indices, [0, 1]);
        assert!(surfaces(source, &hit.routed.matched.span, &hit.fragments).contains("사용자"));
    }
    for source in [
        "“**사용자**에게 알렸다.” 검증**했다**.",
        "(**사용자**를 찾았다.)  검증**했다**.",
        "**사용자**는 API. 검증**했다**.",
        "/// **사용자**의 입력을\nlet enabled = true;\n/// 검증**했다**.",
    ] {
        assert!(
            matcher
                .search(source, SourceOptions::default())
                .matches
                .is_empty(),
            "{source}"
        );
    }
    let document = "[**사용자**](/사용자)\n\n`사용자`\n";
    let name = engine.compile("n:사용자", options).unwrap();
    let all = name.search(document, SourceOptions::default());
    let raw = name.search(
        document,
        SourceOptions {
            scope: InputScope::Raw,
            ..SourceOptions::default()
        },
    );
    assert_eq!(all.matches, raw.matches);
    assert_eq!(all.matches.len(), 3);
}

#[test]
fn unhinted_inline_markdown_does_not_hide_the_next_comment_region() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile(
            "n:사용자 v:검증하다",
            SearchQueryOptions {
                max_gap: Some(1),
                ..SearchQueryOptions::default()
            },
        )
        .unwrap();
    let comment = "/// 사용자\n/// 검증했다.";
    let baseline = matcher.search(comment, SourceOptions::default());
    assert_eq!(baseline.matches.len(), 1);
    for prefix in [
        "`닫히지 않은 인라인 구문\n\n",
        "``닫히지 않은 코드 구문\r\n\r\n",
        "```rust\n/// 사용자\n/// 검증했다.\n```\n\n",
        "~~~rust\n/// 사용자\n/// 검증했다.\n~~~\n\n",
    ] {
        let source = format!("{prefix}{comment}");
        let result = matcher.search(&source, SourceOptions::default());
        assert_eq!(result.matches.len(), 1, "{prefix}");
        let original = &baseline.matches[0].routed.matched.span;
        assert_eq!(
            result.matches[0].routed.matched.span,
            prefix.len() + original.start..prefix.len() + original.end
        );
        assert_eq!(result.progress, baseline.progress);
    }
}

#[test]
fn auto_preserves_plain_lines_with_or_without_a_markdown_hint() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile(
            "n:사용자 v:검증하다",
            SearchQueryOptions {
                max_gap: Some(1),
                ..SearchQueryOptions::default()
            },
        )
        .unwrap();
    for (source, count) in [("사용자\n검증했다.", 0), ("**사용자**\n검증**했다**.", 1)]
    {
        for extension in ["", "txt", "md", "rs"] {
            let result = matcher.search(
                source,
                SourceOptions {
                    extension,
                    ..SourceOptions::default()
                },
            );
            assert_eq!(result.matches.len(), count, "{source:?} in {extension}");
        }
    }
}

#[test]
fn auto_regions_keep_their_search_meaning_in_mixed_input() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let policies = [
        SearchQueryOptions {
            max_gap: Some(1),
            ..SearchQueryOptions::default()
        },
        SearchQueryOptions {
            max_gap: Some(1),
            fuzzy: cfg!(feature = "robust"),
            precise: cfg!(all(feature = "robust", feature = "contextual-evidence")),
            ..SearchQueryOptions::default()
        },
    ];
    for policy in policies {
        for query in ["n:사용자 v:검증하다", "(n:사용자 | n:권한) v:검증하다"] {
            let matcher = engine.compile(query, policy).unwrap();
            for source in [
                "사용자        검증했다.\r\n",
                "사용자\t\t검증했다.\r\n",
                "사용자\u{a0}\u{a0}검증했다.\r\n",
                "**사용자** 검증**했다**.\r\n",
                "/// **사용자**\r\n/// 검증**했다**.\r\n",
            ] {
                let nfd = source
                    .replace("사용자", "사용자")
                    .replace("검증", "검증")
                    .replace("했다", "했다");
                for normalization in [source, &nfd] {
                    let source = &normalization;
                    let alone = matcher.search(source, SourceOptions::default());
                    assert_eq!(alone.matches.len(), 1, "{source:?}");
                    let own = &alone.matches[0];
                    for (prefix, suffix) in [
                        ("", "\r\n**별도 문단**\r\n"),
                        ("별도 평문.\r\n\r\n", "\r\n/// 별도 주석.\r\n"),
                    ] {
                        let full = format!("{prefix}{source}{suffix}");
                        let mixed = matcher.search(&full, SourceOptions::default());
                        let [hit] = mixed.matches.as_slice() else {
                            panic!("{full:?}: {mixed:?}")
                        };
                        let expected = own.routed.matched.span.start + prefix.len()
                            ..own.routed.matched.span.end + prefix.len();
                        assert_eq!(hit.routed.matched.span, expected, "{full:?}");
                        assert_eq!(
                            surfaces(&full, &hit.routed.matched.span, &hit.fragments),
                            surfaces(source, &own.routed.matched.span, &own.fragments),
                        );
                        assert_eq!(mixed.progress, alone.progress, "{full:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn detailed_search_retains_completed_query_routes_with_one_physical_cover() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let source = "🙂 길을 걸었다.\n길도 걸었다.";
    let query = "(n:길 v:걷다) | (lit:길을 v:걷다)";
    for policy in [
        SearchQueryOptions::default(),
        SearchQueryOptions {
            fuzzy: cfg!(feature = "robust"),
            precise: cfg!(all(feature = "robust", feature = "contextual-evidence")),
            ..SearchQueryOptions::default()
        },
    ] {
        let matcher = engine.compile(query, policy).unwrap();
        let options = SourceOptions {
            scope: InputScope::Raw,
            details: true,
            ..SourceOptions::default()
        };
        let result = matcher.search(source, options);
        let basic = matcher.search(
            source,
            SourceOptions {
                details: false,
                ..options
            },
        );
        assert_eq!(result.progress, basic.progress);
        let [first, second] = result.matches.as_slice() else {
            panic!("{result:?}");
        };
        let [alternate] = first.alternatives.as_slice() else {
            panic!("{first:?}");
        };
        assert_eq!(&source[first.routed.matched.span.clone()], "길을 걸었다");
        assert_eq!(alternate.routed.matched.span, first.routed.matched.span);
        assert_ne!(
            alternate.routed.query_atom_indices,
            first.routed.query_atom_indices
        );
        assert_ne!(
            alternate.routed.matched.atoms[0].core,
            first.routed.matched.atoms[0].core
        );
        assert!(second.alternatives.is_empty());
        for (detailed, basic) in result.matches.iter().zip(basic.matches) {
            assert_eq!(
                detailed.routed.query_atom_indices,
                basic.routed.query_atom_indices
            );
            assert_eq!(detailed.routed.matched.span, basic.routed.matched.span);
        }
        assert_eq!(
            matcher.search_first(source, options).matches,
            result.matches[..1]
        );
    }
}

#[test]
fn auto_preserves_the_two_analyses_of_one_physical_phrase() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile("n:사용자 v:검증하다", SearchQueryOptions::default())
        .unwrap();
    let source = "🙂 사용자가 **새 입력을** 검증했다.";
    let detailed = SourceOptions {
        details: true,
        ..SourceOptions::default()
    };
    let auto = matcher.search(source, detailed);
    let raw = matcher.search(
        source,
        SourceOptions {
            scope: InputScope::Raw,
            ..detailed
        },
    );
    let ([hit], [physical]) = (auto.matches.as_slice(), raw.matches.as_slice()) else {
        panic!("expected one result in each scope: {auto:?}, {raw:?}");
    };
    assert_eq!(hit.routed.matched.span, physical.routed.matched.span);
    assert_eq!(
        surfaces(source, &hit.routed.matched.span, &hit.fragments),
        "사용자가 새 입력을 검증했다",
    );
    let [alternate] = hit.alternatives.as_slice() else {
        panic!("expected the physical analysis: {hit:?}");
    };
    assert_eq!(alternate.routed, physical.routed);
    assert_eq!(alternate.fragments, physical.fragments);
    assert_eq!(matcher.search_first(source, detailed).matches, auto.matches);
    let simple = matcher.search(source, SourceOptions::default());
    assert_eq!(simple.progress, auto.progress);
    assert_eq!(simple.matches[0].fragments, hit.fragments);
    assert!(simple.matches[0].alternatives.is_empty());
}

#[test]
fn whitespace_and_comment_presentations_preserve_routes_and_origins() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = CompileOptions {
        phrase: PhrasePolicy { max_gap: 1 },
        ..CompileOptions::default()
    };
    let plain = "사용자의 입력을 검증한 후 저장한다.";
    for query in ["입력을 검증하다", "n:입력 (v:확인하다 | v:검증하다)"] {
        let matcher = engine.compile_morphology(query, &options).unwrap();
        let expected = matcher.find_all_with_routes(plain.as_bytes());
        assert_eq!(expected.len(), 1);
        let cases = [
            (
                InputFormat::Prose,
                " \t사용자의   입력을\r\n \t검증한 후 저장한다.".to_owned(),
            ),
            (
                InputFormat::CComments,
                "/**\n * 사용자의 입력을\n * 검증한 후 저장한다.\n */".to_owned(),
            ),
            (
                InputFormat::HtmlComments,
                "<!-- 사용자의 입력을\r\n  검증한 후 저장한다. -->".to_owned(),
            ),
        ];
        let line_formats = [
            (InputFormat::CComments, "//"),
            (InputFormat::RustComments, "///"),
            (InputFormat::RustComments, "//!"),
            (InputFormat::HashComments, "#"),
            (InputFormat::SqlComments, "--"),
            (InputFormat::SemicolonComments, ";"),
        ];
        let transformed = line_formats.into_iter().flat_map(|(format, marker)| {
            ["\n", "\r\n"].into_iter().map(move |newline| (
                format,
                format!(" {marker} 사용자의 입력을{newline}\t {marker}\t검증한 후 저장한다.{newline}"),
            ))
        });
        for (format, source) in cases.into_iter().chain(transformed) {
            let actual = matcher
                .find_all_structured(&source, format, 1, &SearchDiagnostics::default())
                .unwrap();
            assert_eq!(actual.len(), 1, "{source:?}");
            let matched = &actual[0];
            assert_eq!(
                matched.routed.query_atom_indices,
                expected[0].query_atom_indices
            );
            for (physical, logical) in matched
                .routed
                .matched
                .atoms
                .iter()
                .zip(&expected[0].matched.atoms)
            {
                assert_eq!(physical.origins, logical.origins, "{source:?}");
                assert_eq!(
                    source[physical.token.clone()],
                    plain[logical.token.clone()],
                    "{source:?}"
                );
            }
        }
    }
}

#[test]
fn markdown_inside_words_preserves_analysis_and_physical_fragments() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    type Presentation = (&'static str, &'static [&'static str]);
    let cases: &[(&str, &str, &[Presentation])] = &[
        (
            "검증하다",
            "검증했다",
            &[
                ("**검증했다**", &["검증했다"]),
                ("검증**했다**", &["검증", "했다"]),
                ("***검증***~~했다~~", &["검증", "했다"]),
                ("&#44160;증**했다**", &["&#44160;증", "했다"]),
                ("[검증](https://example.test)**했다**", &["검증", "했다"]),
            ],
        ),
        (
            "v:검증하다",
            "검증하다",
            &[
                ("*검증*하다", &["검증", "하다"]),
                ("_검증하다_", &["검증하다"]),
                ("__검증하다__", &["검증하다"]),
            ],
        ),
        (
            "n:사용자",
            "사용자의",
            &[
                ("**사용자**의 입력", &["사용자", "의"]),
                ("[사용자](url)의 입력", &["사용자", "의"]),
                (
                    "![사용자][label]의 입력\n\n[label]: /목적지",
                    &["사용자", "의"],
                ),
            ],
        ),
        (
            "n:데이터베이스",
            "데이터베이스에서",
            &[(
                "데이터<strong>베이스</strong>에서",
                &["데이터", "베이스", "에서"],
            )],
        ),
        (
            "v:검증하다",
            "검증했다",
            &[
                ("검증**했다**", &["검증", "했다"]),
                ("ᄀ**ᅥᆷ**증했다", &["ᄀ", "ᅥᆷ", "증했다"]),
            ],
        ),
    ];
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    for &(query, logical_source, presentations) in cases {
        let matcher = engine.compile_morphology(query, &options).unwrap();
        let expected = matcher.find_all(logical_source.as_bytes());
        assert_eq!(expected.len(), 1, "{query}: {logical_source}");
        for &(presentation, expected_parts) in presentations {
            let source = format!("🙂 {presentation}");
            let hits = matcher
                .find_all_structured(
                    &source,
                    InputFormat::Markdown,
                    1,
                    &SearchDiagnostics::default(),
                )
                .unwrap();
            let [hit] = hits.as_slice() else {
                panic!("{source:?}: expected one hit, got {hits:?}")
            };
            let atom = &hit.routed.matched.atoms[0];
            let pieces = hit
                .atoms
                .first()
                .map_or(std::slice::from_ref(&atom.token), |parts| {
                    parts.token.as_slice()
                });
            assert_eq!(
                pieces
                    .iter()
                    .map(|piece| &source[piece.clone()])
                    .collect::<Vec<_>>(),
                expected_parts,
                "{source:?}"
            );
            assert_eq!(atom.origins, expected[0].atoms[0].origins, "{source:?}");
            let mut logical_checked = false;
            let _: ControlFlow<()> = InputFormat::Markdown.visit(&source, |region| {
                for raw in matcher.find_all(region.text().as_bytes()) {
                    let parts = region.source_ranges(raw.atoms[0].core.clone()).unwrap();
                    assert_eq!(
                        surfaces(&source, &atom.core, &parts),
                        surfaces(
                            &source,
                            &atom.core,
                            hit.atoms.first().map_or(&[], |parts| parts.core.as_slice()),
                        )
                    );
                    assert_eq!(
                        &region.text()[raw.atoms[0].core.clone()],
                        &logical_source[expected[0].atoms[0].core.clone()]
                    );
                    logical_checked = true;
                }
                ControlFlow::Continue(())
            });
            assert!(logical_checked);
        }
    }
}

#[test]
fn markdown_in_comments_keeps_physical_fragments_and_region_boundaries() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile_morphology("n:사용자 v:검증하다", &CompileOptions::default())
        .unwrap();
    let cases = [
        (
            InputFormat::RustComments,
            "/// **사용자**의 입력을\r\n/// 검증**했다**.",
        ),
        (
            InputFormat::CComments,
            "/**\n * [사용자](https://example.com)의 입력을\n * 검증**했다**.\n */",
        ),
        (
            InputFormat::HashComments,
            "# `사용자`의 입력을\n# 검증~~했다~~.",
        ),
        (
            InputFormat::SemicolonComments,
            "; **사용자**의 입력을\n; 검증**했다**.",
        ),
        (
            InputFormat::HtmlComments,
            "<!-- **사용자**의 입력을\n 검증**했다**. -->",
        ),
    ];
    let diagnostics = SearchDiagnostics::default();
    for (format, source) in cases {
        let hits = matcher
            .find_all_structured(source, format, 1, &diagnostics)
            .unwrap();
        let [hit] = hits.as_slice() else {
            panic!("expected one hit in {source:?}: {hits:?}");
        };
        let span = source.find("사용자").unwrap()..source.find("했다").unwrap() + "했다".len();
        assert_eq!(hit.routed.matched.span, span, "{source:?}");
        let tokens: Vec<Vec<_>> = hit
            .atoms
            .iter()
            .map(|atom| {
                atom.token
                    .iter()
                    .map(|part| &source[part.clone()])
                    .collect()
            })
            .collect();
        assert_eq!(
            tokens,
            [vec!["사용자", "의"], vec!["검증", "했다"]],
            "{source:?}"
        );
    }
    for source in [
        "/// - **사용자**의 입력을\n/// - 검증**했다**.",
        "/// **사용자**의 입력을\n///\n/// 검증**했다**.",
        "/// **사용자**의 입력을\nconst ID: i32 = 1;\n/// 검증**했다**.",
        "/** **사용자**의 입력을 */\n/** 검증**했다**. */",
    ] {
        assert_eq!(
            matcher
                .find_all_structured(source, InputFormat::RustComments, 0, &diagnostics)
                .unwrap(),
            [],
            "{source:?}"
        );
    }
}

#[test]
fn structural_boundaries_and_literal_queries_remain_physical() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = CompileOptions {
        phrase: PhrasePolicy { max_gap: 1 },
        ..CompileOptions::default()
    };
    let matcher = engine
        .compile_morphology("입력을 검증하다", &options)
        .unwrap();
    for (format, source) in [
        (InputFormat::Markdown, "입력을\n\n검증했다."),
        (InputFormat::Markdown, "- [x] 입력을\n- [ ] 검증했다."),
        (InputFormat::Markdown, "# 입력을\n검증했다."),
        (InputFormat::Markdown, "입력을 | 검증했다\n--- | ---"),
        (InputFormat::Markdown, "입력을\n```\n검증했다\n```"),
        (InputFormat::Markdown, "```\n입력을\n검증했다\n```"),
        (InputFormat::CComments, "/* 입력을 */ /* 검증했다 */"),
        (InputFormat::CComments, "// 입력을\n\n// 검증했다"),
        (InputFormat::CComments, "foo(); // 입력을\n// 검증했다"),
        (
            InputFormat::RustComments,
            "/// @param 입력을\n/// @return 검증했다",
        ),
    ] {
        let results = matcher.find_all_structured(source, format, 0, &SearchDiagnostics::default());
        assert_eq!(results.unwrap(), [], "{source:?}");
    }
    let literal_source = "검증**했다**";
    let options = CompileOptions {
        normalization: NormalizationMode::None,
        ..CompileOptions::default()
    };
    for query in ["\"검증**했다**\"", "lit:검증**했다**"] {
        let matcher = engine.compile_morphology(query, &options).unwrap();
        let hits = matcher
            .find_all_structured(
                literal_source,
                InputFormat::Markdown,
                1,
                &SearchDiagnostics::default(),
            )
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].routed.matched.span, 0..literal_source.len());
        assert!(hits[0].fragments.is_empty());
    }
}

#[test]
fn source_markers_and_markdown_literals_keep_their_grammar() {
    for (format, source, expected) in [
        (
            InputFormat::Markdown,
            r"검증\*했다\* a * b [닫히지 않은 **강조",
            "검증*했다* a * b [닫히지 않은 **강조",
        ),
        (
            InputFormat::Markdown,
            "`**검증**`에서 &amp; <https://example.test/>",
            "**검증**에서 & https://example.test/",
        ),
        (
            InputFormat::Markdown,
            "```rust\n검증**했다**\n```",
            "검증**했다**",
        ),
        (
            InputFormat::CComments,
            "#include \"https://example.test\"\nchar *s = R\"xx(/* 가짜 */)xx\"; // 실제",
            "실제",
        ),
        (
            InputFormat::RustComments,
            "fn f<'a>() { let s = r#\"// 가짜\"#; } // 실제",
            "실제",
        ),
        (
            InputFormat::HashComments,
            "s = \"\"\"\n# 가짜\n\"\"\"\n# 실제",
            "실제",
        ),
        (
            InputFormat::SqlComments,
            "SELECT $$-- 가짜$$, 'x''-- 가짜'; -- 실제",
            "실제",
        ),
        (
            InputFormat::SemicolonComments,
            "(quote \"; 가짜\") ; 실제",
            "실제",
        ),
        (
            InputFormat::Raw,
            "#include #123 #해시태그 a * b https://example.test",
            "#include #123 #해시태그 a * b https://example.test",
        ),
    ] {
        let mut logical = Vec::new();
        let _: ControlFlow<()> = format.visit(source, |region| {
            logical.push(region.text().to_owned());
            ControlFlow::Continue(())
        });
        assert_eq!(logical, [expected], "{source:?}");
    }
}

#[test]
fn derivation_uses_the_same_rules_when_the_suffix_is_marked_up() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile_morphology(
            "n:검증",
            &CompileOptions {
                expand: ExpandMode::Derivation,
                ..CompileOptions::default()
            },
        )
        .unwrap();
    let plain = "검증했다";
    let expected = matcher.find_all(plain.as_bytes());
    assert_eq!(expected.len(), 1);
    let source = "검증**했다**";
    let hits = matcher
        .find_all_structured(
            source,
            InputFormat::Markdown,
            1,
            &SearchDiagnostics::default(),
        )
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].routed.matched.atoms[0].origins,
        expected[0].atoms[0].origins
    );
    assert_eq!(
        surfaces(
            source,
            &hits[0].routed.matched.atoms[0].token,
            &hits[0].atoms[0].token
        ),
        plain
    );
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn contextual_and_frame_evidence_use_the_same_logical_slice() {
    let engine = Engine::with_component_resource(
        encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[
                component_entry("사과", "NNG"),
                component_entry("를", "JKO"),
                component_expression_entry("먹었다", "VV+EP+EF", "먹/VV/*+었/EP/*+다/EF/*"),
            ],
        )
        .unwrap(),
    )
    .unwrap();
    let matcher = engine
        .compile_contextual("v:먹다", &CompileOptions::default())
        .unwrap();
    let frames =
        PredicateFrames::decode(include_bytes!("../../../../data/frames/krdict.kfpf")).unwrap();
    let source = "사**과**를\r\n먹**었다**.";
    let _: ControlFlow<()> = InputFormat::Markdown.visit(source, |region| {
        let logical = "사과를 먹었다.";
        assert_eq!(region.text(), logical);
        for resource in [None, Some(&frames)] {
            let baseline = matcher.find_all(logical, resource).unwrap();
            let hits = matcher.find_all(region.text(), resource).unwrap();
            let [hit] = hits.as_slice() else {
                panic!("expected one contextual hit: {hits:?}")
            };
            assert_eq!(hit.matched, baseline[0].matched);
            assert_eq!(hit.disposition, baseline[0].disposition);
            let alternatives = hit.alternatives.as_ref().unwrap();
            assert_eq!(alternatives, baseline[0].alternatives.as_ref().unwrap());
            let object = alternatives
                .iter()
                .find_map(|alternative| alternative.observed_objects.first())
                .unwrap();
            let parts = region.source_ranges(object.clone()).unwrap();
            assert_eq!(surfaces(source, object, &parts), "사과를");
        }
        assert_eq!(
            matcher.find_all_syntax_precision(region.text()).unwrap(),
            matcher.find_all_syntax_precision(logical).unwrap()
        );
        assert_eq!(
            matcher.find_all_precision(region.text(), &frames).unwrap(),
            matcher.find_all_precision(logical, &frames).unwrap()
        );
        ControlFlow::Continue(())
    });
}

#[cfg(all(feature = "robust", feature = "contextual-evidence"))]
#[test]
fn prepared_precision_uses_its_original_resource_profile() {
    let mut engine = Engine::with_component_resource(component_resource()).unwrap();
    let query = "v:검증하다";
    let options = SearchQueryOptions {
        precise: true,
        ..SearchQueryOptions::default()
    };
    let syntax = engine.compile(query, options).unwrap();
    let source = "입력을 검증했다.";
    let first = syntax.search(source, SourceOptions::default());
    assert_eq!(first.matches.len(), 1);
    assert_eq!(
        first.progress.precision_profile,
        Some(PrecisionProfile::Syntax)
    );
    engine
        .load_predicate_frames(include_bytes!("../../../../data/frames/krdict.kfpf"))
        .unwrap();
    let framed = engine
        .search(source, query, options, SourceOptions::default())
        .unwrap();
    assert_eq!(
        framed.progress.precision_profile,
        Some(PrecisionProfile::SyntaxAndFrames)
    );
    assert_eq!(framed.matches, first.matches);
    // A bad replacement must preserve the engine's installed profile.
    assert!(matches!(
        engine.load_predicate_frames(&[]),
        Err(PredicateFrameError::Schema)
    ));
    assert_eq!(
        syntax.search(source, SourceOptions::default()).progress,
        first.progress
    );
    let reused = engine.compile(query, options).unwrap();
    let second = reused.search(source, SourceOptions::default());
    assert_eq!(second.matches, framed.matches);
    assert_eq!(second.progress, framed.progress);
}

#[cfg(feature = "robust")]
#[test]
fn formatting_costs_no_recovery_edits_and_actual_edits_map_to_source() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let matcher = engine
        .compile_robust(
            "n:학교",
            &CompileOptions::default(),
            RobustnessPolicy::Exploratory,
        )
        .unwrap();
    let source = "학**교**에서 만났다.\n\n학 **교**에서 만났다.";
    let mut recovered = Vec::new();
    let _: ControlFlow<()> = InputFormat::Markdown.visit(source, |region| {
        let (matches, _) = matcher.find_all_with_report(region.text());
        let [found] = matches.as_slice() else {
            panic!("expected one hit: {matches:?}")
        };
        recovered.push(found.recovery.as_ref().map(|evidence| {
            let parts = region.source_ranges(evidence.raw_edit.clone()).unwrap();
            assert_eq!(
                parts,
                vec![source.rfind("학 ").unwrap() + "학".len()..source.rfind(" **").unwrap() + 1]
            );
            (evidence.rule, evidence.edit_cost)
        }));
        ControlFlow::Continue(())
    });
    assert_eq!(
        recovered,
        [None, Some((RecoveryRule::RemoveInternalSpace, 1))]
    );
}
