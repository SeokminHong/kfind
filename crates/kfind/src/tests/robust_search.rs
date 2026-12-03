use super::*;
use crate::expert::{RecoveryRule, RecoverySearchStatus, RecoveryVerification, RobustMatch};

#[test]
fn recovery_status_distinguishes_unsupported_and_incomplete_searches() {
    let mut engine = test_engine();
    engine
        .load_component_resource(component_resource())
        .unwrap();
    let options = CompileOptions::default();
    let matcher = engine
        .compile_robust("v:읽다", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    let (matches, report) = matcher.find_all_with_report("");
    assert!(matches.is_empty());
    assert_eq!(report.status, RecoverySearchStatus::Complete);

    let long_token = format!("읽{}", "가".repeat(90));
    let (_, report) = matcher.find_all_with_report(&long_token);
    assert!(report.diagnostics.window_rejections > 0);
    assert_eq!(report.status, RecoverySearchStatus::VerificationLimit);

    for options in [
        CompileOptions {
            boundary: BoundaryPolicy::Any,
            ..CompileOptions::default()
        },
        CompileOptions {
            expand: ExpandMode::Literal,
            ..CompileOptions::default()
        },
        CompileOptions {
            normalization: NormalizationMode::None,
            ..CompileOptions::default()
        },
    ] {
        let matcher = engine
            .compile_robust("읽다", &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let (matches, report) = matcher.find_all_with_report("읽다.");
        assert_eq!(matches.len(), 1);
        assert!(matches[0].recovery.is_none());
        assert_eq!(report.status, RecoverySearchStatus::Unsupported);
    }

    let matcher = engine
        .compile_robust("v:읽다", &options, RobustnessPolicy::Off)
        .unwrap();
    let (_, report) = matcher.find_all_with_report(&long_token);
    assert_eq!(report.status, RecoverySearchStatus::Complete);

    let limited = CompileOptions {
        limits: kfind_query::PlanLimits {
            max_programs: 3,
            ..CompileOptions::default().limits
        },
        ..CompileOptions::default()
    };
    let matcher = engine
        .compile_robust("n:학교", &limited, RobustnessPolicy::Exploratory)
        .unwrap();
    let (matches, report) = matcher.find_all_with_report("학교");
    assert_eq!(matches.len(), 1);
    assert!(report.diagnostics.plan_limit_reached);
    assert_eq!(report.status, RecoverySearchStatus::VerificationLimit);
}

#[test]
fn recovers_at_a_separate_location_and_preserves_standard_provenance() {
    let mut engine = test_engine();
    engine
        .load_component_resource(component_resource())
        .unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Noun),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    let text = "학교에서 만났다. 🙂 학 교에서 만났다.";
    let canonical = engine
        .compile_morphology("학교", &options)
        .unwrap()
        .find_all(text.as_bytes());

    let matcher = engine
        .compile_robust("학교", &options, RobustnessPolicy::Off)
        .unwrap();
    let (matches, diagnostics) = matcher.find_all(text);
    assert_eq!(matches.len(), canonical.len());
    assert_eq!(matches[0].matched, canonical[0]);
    assert!(matches[0].recovery.is_none());
    assert_eq!(diagnostics.anchor_hits, 0);

    let matcher = engine
        .compile_robust("학교", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    let (matches, _) = matcher.find_all(text);
    assert_eq!(matches.len(), 2);
    assert_eq!(matches[0].matched, canonical[0]);
    assert!(matches[0].recovery.is_none());
    let recovered = &matches[1];
    assert_eq!(&text[recovered.matched.span.clone()], "학 교에서");
    assert_eq!(&text[recovered.matched.atoms[0].core.clone()], "학 교");
    let evidence = recovered.recovery.as_ref().unwrap();
    assert_eq!(evidence.rule, RecoveryRule::RemoveInternalSpace);
    assert_eq!(&text[evidence.raw_edit.clone()], " ");
    assert_eq!(evidence.analysis_edit, "학".len().."학".len());
    assert_eq!(evidence.analysis_input, "학교에서");
}

#[test]
fn recovers_missing_space_before_causal_boni_and_keeps_a_compound_verb() {
    let engine = Engine::with_component_resource(
        encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[component_entry("내다보", "VV")],
        )
        .unwrap(),
    )
    .unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Verb),
        normalization: Some(NormalizationMode::Canonical),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    let matcher = engine
        .compile_robust("읽다", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    for (text, predicate, canonical) in [
        ("🙂 읽다보니 알게 됐다.", "읽다", "읽다 보니"),
        ("🙂 읽다가보니 알게 됐다.", "읽다가", "읽다가 보니"),
        ("🙂 읽다보니 알게 됐다.", "읽다", "읽다 보니"),
    ] {
        let (matches, _) = matcher.find_all(text);
        let [found] = matches.as_slice() else {
            panic!("expected one connective recovery, got {matches:?}");
        };
        let end = "🙂 ".len() + predicate.len();
        assert_eq!(found.matched.span, "🙂 ".len()..end);
        let evidence = found.recovery.as_ref().unwrap();
        assert_eq!(evidence.rule, RecoveryRule::InsertWordSpace);
        assert_eq!(evidence.raw_edit, end..end);
        assert_eq!(evidence.analysis_input, canonical);
    }
    assert!(matcher.find_all("읽다보니글").0.is_empty());

    let matcher = engine
        .compile_robust("내다", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    assert!(matcher.find_all("창밖을 내다보니 비가 왔다.").0.is_empty());
}

#[test]
fn preserves_doubled_consonant_repairs_without_crossing_unrelated_final_clusters() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        normalization: Some(NormalizationMode::Canonical),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    for (query, standard_index) in [("v:읽다", 0), ("adj:있다", 1)] {
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        for surfaces in [
            ["읽습니다", "있습니다", "잇습니다"],
            ["읽습니다", "있습니다", "잇습니다"],
        ] {
            let [first, second, third] = surfaces;
            let input = format!("🙂 {first}. {second}. {third}.");
            let (found, _) = matcher.find_all(&input);
            let hits: Vec<_> = found
                .iter()
                .map(|hit| {
                    (
                        &input[hit.matched.span.clone()],
                        hit.recovery.as_ref().map(|evidence| evidence.rule),
                    )
                })
                .collect();
            let mut expected = vec![(surfaces[standard_index], None)];
            if standard_index == 1 {
                expected.push((third, Some(RecoveryRule::ReplaceJamo)));
            }
            assert_eq!(hits, expected, "{query} in {input}");
        }
    }
}

#[test]
fn recovers_dubeolsik_edits_across_syllables_and_keeps_nominal_inflection() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        normalization: Some(NormalizationMode::Canonical),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    let matcher = engine
        .compile_robust("n:안내소", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    for (observed, expected_rule) in [
        ("아낸소", RecoveryRule::DubeolsikTransposeKeys),
        ("아내소", RecoveryRule::InsertJamo),
        ("안낸소", RecoveryRule::RemoveJamo),
        ("아낸소", RecoveryRule::DubeolsikTransposeKeys),
    ] {
        let text = format!("🙂 {observed}에서 만났습니다.");
        let (found, _) = matcher.find_all(&text);
        let [matched] = found.as_slice() else {
            panic!("{text}: {found:?}");
        };
        assert_eq!(
            &text[matched.matched.span.clone()],
            format!("{observed}에서")
        );
        assert_eq!(&text[matched.matched.atoms[0].core.clone()], observed);
        let evidence = matched.recovery.as_ref().unwrap();
        assert_eq!(evidence.rule, expected_rule);
        assert_eq!(evidence.analysis_input, "안내소에서");
        assert_eq!(evidence.edit_cost, 1);
    }
    assert!(matcher.find_all("다른 가게로 갔습니다.").0.is_empty());

    let matcher = engine
        .compile_robust("v:하다", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    let text = "이름을 나오게 하렴녀 이 줄을 추가한다.";
    let (found, _) = matcher.find_all(text);
    let [matched] = found.as_slice() else {
        panic!("{found:?}");
    };
    let evidence = matched.recovery.as_ref().unwrap();
    assert_eq!(&text[matched.matched.span.clone()], "하렴녀");
    assert_eq!(evidence.analysis_input, "하려면");
    assert_eq!(evidence.rule, RecoveryRule::DubeolsikTransposeKeys);
}

#[test]
fn recovers_a_trailing_compatibility_consonant_only_after_a_complete_token() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Noun),
        normalization: Some(NormalizationMode::Canonical),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    let matcher = engine
        .compile_robust("학교", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    for (text, core) in [
        ("🙂 학교에서ㄱ 학교ㄱㄱ 학교ㄱ행", "학교"),
        ("🙂 학교에서ㄱ 학교ㄱㄱ 학교ㄱ행", "학교"),
    ] {
        let end = text.find("ㄱ ").unwrap() + 'ㄱ'.len_utf8();
        let span = "🙂 ".len()..end;
        let (matches, _) = matcher.find_all(text);
        assert_eq!(matches.len(), 1);
        let found = &matches[0];
        assert_eq!(found.matched.span, span);
        assert_eq!(found.matched.atoms[0].token, span);
        assert_eq!(&text[found.matched.atoms[0].core.clone()], core);
        let evidence = found.recovery.as_ref().unwrap();
        assert_eq!(evidence.rule, RecoveryRule::RemoveJamo);
        assert_eq!(&text[evidence.raw_edit.clone()], "ㄱ");
        assert_eq!(evidence.analysis_input, "학교에서");
    }
}

#[test]
fn recovers_missing_particle_coda_with_the_nominal_condition() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Noun),
        normalization: Some(NormalizationMode::Canonical),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    for (query, noisy, observed_ending, corrected) in [
        ("학생", "학생으", "으", &["학생은", "학생을"][..]),
        ("학교", "학교르", "르", &["학교를"][..]),
    ] {
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let (matches, _) = matcher.find_all(noisy);
        let recovered = matches
            .iter()
            .find(|hit| hit.matched.span == (0..noisy.len()) && hit.recovery.is_some())
            .unwrap();
        let evidence = recovered.recovery.as_ref().unwrap();
        assert_eq!(evidence.rule, RecoveryRule::InsertJamo);
        assert_eq!(&noisy[evidence.raw_edit.clone()], observed_ending);
        assert!(corrected.contains(&evidence.analysis_input.as_str()));

        let standard = corrected[0];
        let (matches, _) = matcher.find_all(standard);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].matched.span, 0..standard.len());
        assert!(matches[0].recovery.is_none());
    }
}

#[test]
fn repeated_repair_keeps_each_original_coordinate_map() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Noun),
        normalization: Some(NormalizationMode::Canonical),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    let matcher = engine
        .compile_robust("학교", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    let tokens = ["학 교에서", "학 교에서", "학 교에서", "학 교에서"];
    let text = tokens.join(" 🙂 ");
    let (matches, _) = matcher.find_all(&text);
    assert_eq!(matches.len(), tokens.len());
    let mut offset = 0;
    for (found, token) in matches.iter().zip(tokens) {
        assert_eq!(found.matched.span, offset..offset + token.len());
        let recovery = found.recovery.as_ref().unwrap();
        let edit = offset + token.find(' ').unwrap();
        assert_eq!(recovery.raw_edit, edit..edit + 1);
        assert_eq!(recovery.analysis_input, "학교에서");
        offset += token.len() + " 🙂 ".len();
    }
}

#[test]
fn inserts_space_at_a_predicate_boundary_in_nfc_and_nfd() {
    let engine = Engine::with_component_resource(
        encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[component_entry("뒤", "NNG"), component_entry("다", "MAG")],
        )
        .unwrap(),
    )
    .unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Verb),
        normalization: Some(NormalizationMode::Canonical),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    let matcher = engine
        .compile_robust("걷다", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    for (text, expected, prefix) in [("🙂 걸은뒤", "걸은", "🙂 "), ("🙂 걸은뒤", "걸은", "🙂 ")]
    {
        let (matches, _) = matcher.find_all(text);
        let recovered = matches
            .iter()
            .find(|item| &text[item.matched.span.clone()] == expected)
            .expect("the adnominal predicate must end at the recovered boundary");
        let evidence = recovered.recovery.as_ref().unwrap();
        let cut = prefix.len() + expected.len();
        assert_eq!(evidence.rule, RecoveryRule::InsertWordSpace);
        assert_eq!(evidence.raw_edit, cut..cut);
        assert_eq!(evidence.analysis_input, "걸은 뒤");
    }
    assert!(
        matcher
            .find_all("걸은다")
            .0
            .iter()
            .all(|item| item.recovery.is_none())
    );
}

#[test]
fn spacing_recovery_preserves_attested_compounds_with_particles() {
    let engine = Engine::with_component_resource(
        encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[
                component_entry("날", "VV+ETM"),
                component_entry("날씨", "NNG"),
                component_entry("소", "MM"),
                component_entry("소년", "NNG"),
                component_entry("두", "MM"),
            ],
        )
        .unwrap(),
    )
    .unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Noun),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    for (query, raw, separate) in [("씨", "날씨는", "날 씨는"), ("년", "소년은", "소 년은")]
    {
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let (matches, diagnostics) = matcher.find_all(raw);
        assert!(matches.is_empty(), "{query}: {matches:?}");
        assert_eq!(diagnostics.competing_surface_windows, 1, "{query}");
        let (matches, _) = matcher.find_all(separate);
        assert_eq!(matches.len(), 1, "{query}: {matches:?}");
        assert!(matches[0].recovery.is_none());
    }
    let (matches, _) = engine
        .compile_robust("번", &options, RobustnessPolicy::Exploratory)
        .unwrap()
        .find_all("두번");
    assert_eq!(
        matches[0].recovery.as_ref().unwrap().rule,
        RecoveryRule::InsertWordSpace
    );
}

#[test]
fn generic_recovery_keeps_the_observed_ending_and_lexical_competitor() {
    let engine = Engine::with_component_resource(
        encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[
                component_entry("수", "NNB"),
                component_entry("갈", "VV+ETM"),
                component_entry("구이", "NNG"),
            ],
        )
        .unwrap(),
    )
    .unwrap();
    for (query, pos, text) in [
        ("있다", CoarsePos::Verb, "갈 수 있는 길이다."),
        ("구", CoarsePos::Noun, "구이를 차려 놓았다."),
    ] {
        let options = CompileOptions::resolve(CompileOptionOverrides {
            pos: Some(pos),
            ..CompileOptionOverrides::default()
        })
        .unwrap();
        let off = engine
            .compile_morphology(query, &options)
            .unwrap()
            .find_all(text.as_bytes());
        let (matches, _) = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap()
            .find_all(text);
        assert!(
            matches.iter().all(|found| found.recovery.is_none()),
            "{query}: {matches:?}"
        );
        assert_eq!(
            matches
                .into_iter()
                .map(|found| found.matched)
                .collect::<Vec<_>>(),
            off
        );
    }
}

#[test]
fn robust_recovery_preserves_attested_nominals_with_a_copula() {
    let engine = Engine::with_component_resource(
        encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[
                component_entry("라인", "NNG"),
                component_entry("외국인", "NNG"),
                component_entry("직원", "NNG"),
                component_entry("등산", "NNG"),
            ],
        )
        .unwrap(),
    )
    .unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Noun),
        normalization: Some(NormalizationMode::Canonical),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    for (query, nominal, suffix, recovery_rule) in [
        ("라인", "라인", "인", None),
        (
            "라인",
            "\u{1105}\u{1161}\u{110b}\u{1175}\u{11ab}",
            "\u{110b}\u{1175}\u{11ab}",
            None,
        ),
        ("외국인", "외국인", "인", None),
        ("직원", "직원", "인", None),
        (
            "등산",
            "등산",
            "산",
            Some(RecoveryRule::CollapseRepeatedSyllable),
        ),
        (
            "등산",
            "\u{1103}\u{1173}\u{11bc}\u{1109}\u{1161}\u{11ab}",
            "\u{1109}\u{1161}\u{11ab}",
            Some(RecoveryRule::CollapseRepeatedSyllable),
        ),
    ] {
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let input = format!("기본 {nominal}{suffix} 자료다.");
        let offset = "기본 ".len();
        let nominal_end = offset + nominal.len();
        let (matches, _) = matcher.find_all(&input);
        let mut expected = vec![(offset..nominal_end, None)];
        if let Some(rule) = recovery_rule {
            expected.push((offset..nominal_end + suffix.len(), Some(rule)));
        }
        assert_eq!(
            matches
                .iter()
                .map(|entry| (
                    entry.matched.span.clone(),
                    entry.recovery.as_ref().map(|evidence| evidence.rule)
                ))
                .collect::<Vec<_>>(),
            expected,
            "{input}"
        );
    }
}

#[test]
fn particle_key_recovery_preserves_short_standard_and_full_repaired_ranges() {
    let engine = Engine::with_component_resource(
        encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[
                component_entry("안내소", "NNG"),
                component_entry("과학자", "NNG"),
                component_entry("학교", "NNG"),
                component_entry("얼마", "NP"),
                component_entry("누구", "NP"),
                component_entry("에", "JKB"),
                component_entry("에게", "JKB"),
                component_entry("에서", "JKB"),
            ],
        )
        .unwrap(),
    )
    .unwrap();
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    for (query, stem, suffix) in [
        ("n:안내소", "안내소에", "거"),
        ("n:안내소", "안내소에", "거"),
        ("n:과학자", "과학자", "데게"),
    ] {
        let text = format!("🙂 {stem}{suffix} 봤다.");
        let start = "🙂 ".len();
        let stem_end = start + stem.len();
        let token_end = stem_end + suffix.len();
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let (matches, _) = matcher.find_all(&text);
        let canonical = engine
            .compile_morphology(query, &options)
            .unwrap()
            .find_all(text.as_bytes());
        assert_eq!(
            matches
                .iter()
                .filter(|hit| hit.recovery.is_none())
                .map(|hit| &hit.matched)
                .collect::<Vec<_>>(),
            canonical.iter().collect::<Vec<_>>(),
            "{text:?}"
        );
        if query == "n:안내소" {
            assert_eq!(canonical[0].span, start..stem_end);
        }
        let repairs = matches
            .iter()
            .filter(|hit| hit.recovery.is_some())
            .collect::<Vec<_>>();
        let [repaired] = repairs.as_slice() else {
            panic!("expected one repaired range for {text:?}: {matches:?}");
        };
        assert_eq!(repaired.matched.span, start..token_end);
        let repair = repaired.recovery.as_ref().unwrap();
        assert_eq!(repair.raw_edit, stem_end..token_end);
        assert_eq!(repair.rule, RecoveryRule::DubeolsikSubstituteKey);
    }

    let matcher = engine
        .compile_robust("n:학교", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    let (matches, _) = matcher.find_all("학교고 도서관이다.");
    let [standard] = matches.as_slice() else {
        panic!("an omitted copula should not be repaired as a particle: {matches:?}");
    };
    assert_eq!(standard.matched.span, 0.."학교".len());
    assert!(standard.recovery.is_none());

    for (query, text) in [
        ("n:얼말", "달의 지름은 얼말까?"),
        ("n:누굴", "현장에 온 사람이 누굴까?"),
    ] {
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let (matches, _) = matcher.find_all(text);
        assert!(
            matches.iter().all(|hit| hit.recovery.is_none()),
            "{text}: {matches:?}"
        );
    }
}

#[test]
fn repeated_ending_keys_keep_the_predicate_and_original_coordinates() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        normalization: Some(NormalizationMode::Canonical),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    for (query, raw, decomposed, canonical) in [
        ("v:먹다", "먹음으면", "먹음으면", "먹으면"),
        ("v:읽다", "읽음으면", "읽음으면", "읽으면"),
        ("adj:작다", "작음으면", "작음으면", "작으면"),
    ] {
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        for (observed, raw_edit) in [(raw, "음"), (decomposed, "음")] {
            let text = format!("🙂 {observed}.");
            let (matches, _) = matcher.find_all(&text);
            let found = matches
                .iter()
                .find(|matched| {
                    matched.recovery.as_ref().is_some_and(|evidence| {
                        evidence.rule == RecoveryRule::DubeolsikRepeatedEndingKeys
                    })
                })
                .unwrap_or_else(|| panic!("{query} {text}: {matches:?}"));
            let evidence = found.recovery.as_ref().unwrap();
            assert_eq!(&text[found.matched.span.clone()], observed);
            assert_eq!(&text[evidence.raw_edit.clone()], raw_edit);
            assert_eq!(evidence.analysis_input, canonical);
        }
        let (matches, _) = matcher.find_all(canonical);
        assert_eq!(matches.len(), 1);
        assert!(matches[0].recovery.is_none());
    }
}

#[test]
fn recovers_a_regional_polite_ending_on_a_verified_predicate() {
    let mut engine = test_engine();
    engine
        .load_component_resource(component_resource())
        .unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Verb),
        normalization: Some(NormalizationMode::Canonical),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    for (lemma, raw, corrected, ending) in [
        ("자라다", "자라지유", "자라지요", "유"),
        ("가다", "갔대유", "갔대요", "유"),
        ("쓰다", "써유", "써요", "유"),
    ] {
        let matcher = engine
            .compile_robust(lemma, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let input = format!("🙂 {raw}.");
        let (matches, _) = matcher.find_all(&input);
        let [found] = matches.as_slice() else {
            panic!("expected one regional ending recovery for {raw}, got {matches:?}");
        };
        assert_eq!(&input[found.matched.span.clone()], raw);
        let evidence = found.recovery.as_ref().expect("regional ending recovery");
        assert_eq!(evidence.rule, RecoveryRule::RegionalPoliteEnding);
        assert_eq!(evidence.analysis_input, corrected);
        assert_eq!(&input[evidence.raw_edit.clone()], ending);
        assert!(found.matched.atoms[0].core.end <= evidence.raw_edit.start);
    }

    let matcher = engine
        .compile_robust("읽다", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    let text = "책을 읽어요. 밖에 나갔대유. 병에는 식용유가 들었다.";
    let (matches, _) = matcher.find_all(text);
    let [found] = matches.as_slice() else {
        panic!("expected a single standard match");
    };
    assert_eq!(&text[found.matched.span.clone()], "읽어요");
    assert!(found.recovery.is_none());
}

#[test]
fn collapses_an_adjacent_repeated_particle_and_projects_the_whole_token() {
    let engine = Engine::with_component_resource(
        encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[
                component_entry("이것", "NP"),
                component_entry("외국인", "NNG"),
                component_entry("집", "NNG"),
                component_entry("수은", "NNG"),
                component_entry("의사", "NNG"),
            ],
        )
        .unwrap(),
    )
    .unwrap();
    for (pos, lemma, surface, core, reduced, duplicated) in [
        (
            CoarsePos::Pronoun,
            "이것",
            "이것은은",
            "이것",
            "이것은",
            "은은",
        ),
        (
            CoarsePos::Pronoun,
            "이것",
            "이것은은",
            "이것",
            "이것은",
            "은은",
        ),
        (
            CoarsePos::Noun,
            "외국인",
            "외국인은은",
            "외국인",
            "외국인은",
            "은은",
        ),
        (
            CoarsePos::Noun,
            "집",
            "집에서도도",
            "집",
            "집에서도",
            "도도",
        ),
        (CoarsePos::Noun, "집", "집에에는", "집", "집에는", "에에"),
    ] {
        let options = CompileOptions::resolve(CompileOptionOverrides {
            pos: Some(pos),
            normalization: Some(NormalizationMode::Canonical),
            ..CompileOptionOverrides::default()
        })
        .unwrap();
        let matcher = engine
            .compile_robust(lemma, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let input = format!("🙂 {surface}.");
        let start = "🙂 ".len();
        let (matches, _) = matcher.find_all(&input);
        let [found] = matches.as_slice() else {
            panic!("expected one particle recovery for {surface}, got {matches:?}");
        };
        assert_eq!(found.matched.span, start..start + surface.len());
        assert_eq!(&input[found.matched.atoms[0].core.clone()], core);
        let evidence = found.recovery.as_ref().expect("particle repetition");
        assert_eq!(evidence.rule, RecoveryRule::CollapseRepeatedSyllable);
        assert_eq!(evidence.analysis_input, reduced);
        assert_eq!(&input[evidence.raw_edit.clone()], duplicated);
    }

    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Noun),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    for (lemma, input) in [
        ("수은", "수은은 다르다."),
        ("의사", "의사에서서 난 소리다."),
    ] {
        let standard = engine.compile_morphology(lemma, &options).unwrap();
        let exploratory = engine
            .compile_robust(lemma, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let (matches, _) = exploratory.find_all(input);
        assert!(matches.iter().all(|found| found.recovery.is_none()));
        assert_eq!(
            matches
                .into_iter()
                .map(|found| found.matched)
                .collect::<Vec<_>>(),
            standard.find_all(input.as_bytes()),
        );
    }
}

#[test]
fn exact_variants_report_the_full_raw_edit() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    for (query, pos, raw, canonical, rule) in [
        (
            "아니다",
            CoarsePos::Adjective,
            "아니다면",
            "아니라면",
            RecoveryRule::NegativeCopulaConditional,
        ),
        (
            "막다",
            CoarsePos::Verb,
            "막어",
            "막아",
            RecoveryRule::PredicateEndingHarmony,
        ),
        (
            "먹다",
            CoarsePos::Verb,
            "먹아서",
            "먹어서",
            RecoveryRule::PredicateEndingHarmony,
        ),
        (
            "놓다",
            CoarsePos::Verb,
            "놓었어",
            "놓았어",
            RecoveryRule::PredicateEndingHarmony,
        ),
        (
            "학교",
            CoarsePos::Noun,
            "학학교",
            "학교",
            RecoveryRule::CollapseRepeatedSyllable,
        ),
        (
            "학교",
            CoarsePos::Noun,
            "학~교",
            "학교",
            RecoveryRule::RemoveIntrusivePunctuation,
        ),
        (
            "두루미",
            CoarsePos::Noun,
            "두미루",
            "두루미",
            RecoveryRule::TransposeAdjacentSyllables,
        ),
        (
            "경험",
            CoarsePos::Noun,
            "경혐이",
            "경험이",
            RecoveryRule::ReplaceJamo,
        ),
        (
            "눈송이",
            CoarsePos::Noun,
            "눈소이에",
            "눈송이에",
            RecoveryRule::InsertJamo,
        ),
        (
            "되다",
            CoarsePos::Verb,
            "됄",
            "될",
            RecoveryRule::OeAdnominalVowelConfusion,
        ),
        (
            "학교",
            CoarsePos::Noun,
            "학교은",
            "학교는",
            RecoveryRule::RepairParticleAllomorph,
        ),
        (
            "뵈다",
            CoarsePos::Verb,
            "봴",
            "뵐",
            RecoveryRule::OeAdnominalVowelConfusion,
        ),
        (
            "진짜",
            CoarsePos::Adverb,
            "지이인짜",
            "진짜",
            RecoveryRule::CollapseLengthenedVowel,
        ),
    ] {
        let options = CompileOptions::resolve(CompileOptionOverrides {
            pos: Some(pos),
            ..CompileOptionOverrides::default()
        })
        .unwrap();
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let (raw_matches, _) = matcher.find_all(raw);
        let recovered = raw_matches
            .iter()
            .find(|item| item.matched.span == (0..raw.len()))
            .unwrap_or_else(|| panic!("{raw}: {raw_matches:?}"));
        let evidence = recovered.recovery.as_ref().unwrap();
        assert_eq!(evidence.rule, rule);
        assert_eq!(evidence.analysis_input, canonical);
        if rule == RecoveryRule::NegativeCopulaConditional {
            assert!(
                evidence
                    .supporting_rules
                    .contains(&RecoveryRule::ReplaceJamo)
            );
        }
        let (canon_matches, _) = matcher.find_all(canonical);
        assert_eq!(canon_matches[0].matched.span, 0..canonical.len());
        assert!(canon_matches[0].recovery.is_none());
    }
}

#[test]
fn recovers_the_edited_nominal_before_an_intact_copula() {
    let engine = Engine::with_component_resource(
        encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[
                component_entry("포맷", "NNG"),
                component_entry("때문", "NNB"),
                component_entry("대문", "NNG"),
            ],
        )
        .unwrap(),
    )
    .unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Noun),
        normalization: Some(NormalizationMode::Canonical),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    let matcher = engine
        .compile_robust("포맷", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    for (text, nominal, typo) in [
        ("🙂 포멧이라고 부른다.", "포멧", "멧"),
        ("🙂 포멧이라고 부른다.", "포멧", "멧"),
    ] {
        let (matches, _) = matcher.find_all(text);
        let [found] = matches.as_slice() else {
            panic!("expected one nominal recovery, got {matches:?}");
        };
        assert_eq!(found.matched.span, "🙂 ".len().."🙂 ".len() + nominal.len());
        let evidence = found.recovery.as_ref().unwrap();
        assert_eq!(evidence.rule, RecoveryRule::ReplaceJamo);
        assert_eq!(&text[evidence.raw_edit.clone()], typo);
        assert_eq!(evidence.analysis_input, "포맷이라고");
    }
    assert!(matcher.find_all("포멧이라고부").0.is_empty());

    let matcher = engine
        .compile_robust("때문", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    assert!(matcher.find_all("온전한 대문이에요.").0.is_empty());
}

#[test]
fn dictionary_nominals_keep_their_verified_particle_chain() {
    let engine = Engine::with_component_resource(
        encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[component_entry("구두", "NNG")],
        )
        .unwrap(),
    )
    .unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Noun),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    let matcher = engine
        .compile_robust("구도", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    let (matches, diagnostics) = matcher.find_all("구두를 샀다");
    assert!(matches.is_empty());
    assert_ne!(diagnostics.competing_surface_windows, 0);
}

#[test]
fn two_syllable_key_transpositions_preserve_whole_ranges_and_attested_competitors() {
    let data = encode_component_resource(
        COMPONENT_RESOURCE_SOURCE_DIGEST,
        &[component_entry("보국", "NNG")],
    )
    .unwrap();
    let engine = Engine::with_component_resource(data).unwrap();
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    for (query, altered, original) in [
        ("n:한국", "학눅", "한국"),
        ("n:한국", "학눅", "한국"),
        ("n:검증", "겆믕", "검증"),
    ] {
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let text = format!("🙂 {altered} 그리고 {original}");
        let (hits, _) = matcher.find_all(&text);
        assert_eq!(hits.len(), 2, "{text}");
        assert_eq!(&text[hits[0].matched.span.clone()], altered);
        assert_eq!(
            hits[0].recovery.as_ref().unwrap().rule,
            RecoveryRule::DubeolsikTransposeKeys
        );
        assert_eq!(&text[hits[1].matched.span.clone()], original);
        assert!(hits[1].recovery.is_none());
    }
    let matcher = engine
        .compile_robust("n:복구", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    assert!(matcher.find_all("보국 작업.").0.is_empty());
}

#[test]
fn recovers_extra_keys_and_repeated_blocks_in_predicate_endings() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    for (query, original, expected, rule) in [
        (
            "v:읽다",
            "읽었슯니다",
            "읽었습니다",
            RecoveryRule::DubeolsikExtraKey,
        ),
        (
            "v:읽다",
            "읽었습닏다",
            "읽었습니다",
            RecoveryRule::DubeolsikDuplicateKey,
        ),
        (
            "v:먹다",
            "먹었덨다",
            "먹었다",
            RecoveryRule::DubeolsikRepeatedEndingKeys,
        ),
        (
            "v:닫다",
            "닫았습니니다",
            "닫았습니다",
            RecoveryRule::DubeolsikRepeatedEndingKeys,
        ),
        (
            "v:닫다",
            "닫았습니니다",
            "닫았습니다",
            RecoveryRule::DubeolsikRepeatedEndingKeys,
        ),
    ] {
        let options = CompileOptions {
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        };
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let text = format!("🙂 {original}. {expected}.");
        let (hits, _) = matcher.find_all(&text);
        assert_eq!(hits.len(), 2, "{text}");
        assert_eq!(&text[hits[0].matched.span.clone()], original);
        let evidence = hits[0].recovery.as_ref().unwrap();
        assert_eq!(evidence.analysis_input, expected);
        assert_eq!(evidence.rule, rule);
        assert_eq!(&text[hits[1].matched.span.clone()], expected);
        assert!(hits[1].recovery.is_none());
    }
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn recovers_phonetic_predicate_spellings_and_projects_each_syllable() {
    let data = encode_component_resource(
        COMPONENT_RESOURCE_SOURCE_DIGEST,
        &[component_entry("조타", "NNG")],
    )
    .unwrap();
    let engine = Engine::with_component_resource(data).unwrap();
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    for (query, core, ending, standard) in [
        ("adj:노랗다", "노라", "타는", "노랗다는"),
        ("adj:노랗다", "노라", "타는", "노랗다는"),
        ("v:놓다", "노", "코", "놓고"),
        ("adj:많다", "만", "코", "많고"),
        ("v:잃다", "일", "치", "잃지"),
    ] {
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let altered = format!("{core}{ending}");
        let text = format!("🙂 {altered}. {standard}");
        let (hits, _) = matcher.find_all(&text);
        assert_eq!(hits.len(), 2, "{query}, {text}");
        assert_eq!(&text[hits[0].matched.span.clone()], altered);
        assert_eq!(&text[hits[0].matched.atoms[0].core.clone()], core);
        let evidence = hits[0].recovery.as_ref().unwrap();
        assert_eq!(evidence.rule, RecoveryRule::AspiratedPredicateEnding);
        assert_eq!(evidence.analysis_input, standard);
        assert!(hits[1].recovery.is_none());
        let (precise, _) = matcher.find_all_precision(&text, None).unwrap();
        assert_eq!(precise.len(), 2, "{query}, {text}");
        assert_eq!(precise[0].matched.span, hits[0].matched.span);
    }
    let matcher = engine
        .compile_robust("adj:좋다", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    assert!(matcher.find_all("조타 문제를 검토한다.").0.is_empty());
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn syntax_precision_uses_recovered_input_with_real_neighbors() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = CompileOptions::resolve(CompileOptionOverrides {
        pos: Some(CoarsePos::Adjective),
        ..CompileOptionOverrides::default()
    })
    .unwrap();
    let text = "답이 아니라면 고친다. 🙂 답이 아니다면 고친다.";
    let matcher = engine
        .compile_robust("아니다", &options, RobustnessPolicy::Exploratory)
        .unwrap();
    let (items, diagnostics) = matcher.find_all_precision(text, None).unwrap();
    assert_eq!(items.len(), 2);
    assert!(items[0].recovery.is_none());
    let second = &items[1];
    assert_eq!(&text[second.matched.span.clone()], "아니다면");
    let evidence = second.recovery.as_ref().unwrap();
    assert_eq!(evidence.verification, RecoveryVerification::SyntaxPrecision);
    assert_eq!(evidence.analysis_input, "답이 아니라면 고친다");
    assert_eq!(&text[evidence.raw_window.clone()], "답이 아니다면 고친다");
    assert_eq!(&text[evidence.raw_edit.clone()], "다");
    assert_eq!(diagnostics.contextual_window_rejections, 0);
}

#[cfg(feature = "contextual-evidence")]
#[test]
fn precision_keeps_verified_recovery_when_the_context_exceeds_a_window_limit() {
    let engine = Engine::with_component_resource(component_resource()).unwrap();
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    for (query, typo, standard) in [
        ("adj:아니다", "아니다면", "아니라면"),
        ("v:닫다", "닫았습니니다", "닫았습니다"),
        ("v:닫다", "닫았습니니다", "닫았습니다"),
        ("n:안내소", "아낸소에서", "안내소에서"),
    ] {
        let matcher = engine
            .compile_robust(query, &options, RobustnessPolicy::Exploratory)
            .unwrap();
        let long_ascii = "x".repeat(70);
        let long_hangul = "한".repeat(100);
        for source in [
            format!("🙂 {long_ascii} {typo}. {standard}."),
            format!("🙂 {typo} {long_ascii}. {standard}."),
            format!("🙂 {long_hangul} {typo}. {standard}."),
            format!("🙂 {typo} {long_hangul}. {standard}."),
        ] {
            let (morphology, _) = matcher.find_all(&source);
            let (precision, report) = matcher
                .find_all_precision_with_report(&source, None)
                .unwrap();
            let ranges = |hits: &[RobustMatch]| {
                hits.iter()
                    .map(|hit| hit.matched.span.clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(ranges(&precision), ranges(&morphology), "{source}");
            let [recovered, canonical] = precision.as_slice() else {
                panic!("expected the recovered and standard spans: {source}");
            };
            assert_eq!(&source[recovered.matched.span.clone()], typo);
            assert_eq!(&source[canonical.matched.span.clone()], standard);
            let evidence = recovered.recovery.as_ref().unwrap();
            // Incomplete precision preserves the locally verified edit and its physical position.
            let local = morphology[0].recovery.as_ref().unwrap();
            assert_eq!(evidence.raw_edit, local.raw_edit);
            assert_eq!(evidence.analysis_input, local.analysis_input);
            assert!(evidence.contextual_incomplete);
            assert_eq!(evidence.verification, RecoveryVerification::Morphology);
            assert_eq!(report.status, RecoverySearchStatus::VerificationLimit);
            assert_eq!(report.diagnostics.contextual_window_rejections, 1);
        }
    }
}
