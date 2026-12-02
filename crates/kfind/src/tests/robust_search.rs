use super::*;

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
        .compile("학교", &options)
        .unwrap()
        .find_all(text.as_bytes());

    for policy in [RobustnessPolicy::Off, RobustnessPolicy::Conservative] {
        let matcher = engine.compile_robust("학교", &options, policy).unwrap();
        let (matches, diagnostics) = matcher.find_all(text);
        assert_eq!(matches.len(), canonical.len());
        assert_eq!(matches[0].matched, canonical[0]);
        assert!(matches[0].recovery.is_none());
        assert_eq!(diagnostics.anchor_hits, 0);
    }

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
