use std::env;
use std::error::Error;
use std::fmt::Write;
use std::io;
use std::path::PathBuf;

use kfind_data::FixturePos;
use kfind_morph::CoarsePos;
use kfind_query::BoundaryPolicy;
use kfind_testkit::{GoldHarness, fixture_coarse_pos, load_morphology_cases};

mod verify_gold_review;

use verify_gold_review::{BASE_GOLD, Check, ReviewedDifferences};

const WALK_HANG_STRESS: &str = include_str!("../../../../data/fixtures/walk_hang_stress.txt");
const UD_MORPHOLOGY_CASES: &str = include_str!("../../../../data/fixtures/ud_morphology_cases.tsv");
const ATTACHED_AUXILIARY_CASES: &str =
    include_str!("../../../../data/fixtures/attached_auxiliary_span_cases.tsv");
const BOUND_SI_CASES: &str = include_str!("../../../../data/fixtures/bound_si_span_cases.tsv");
const INTERROGATIVE_CASES: &str =
    include_str!("../../../../data/fixtures/interrogative_span_cases.tsv");
const PROSPECTIVE_CASES: &str =
    include_str!("../../../../data/fixtures/prospective_span_cases.tsv");
const SEOYA_CASES: &str = include_str!("../../../../data/fixtures/seoya_span_cases.tsv");
const MEURO_CASES: &str = include_str!("../../../../data/fixtures/meuro_span_cases.tsv");
const MSE_CASES: &str = include_str!("../../../../data/fixtures/mse_span_cases.tsv");
const DAO_CASES: &str = include_str!("../../../../data/fixtures/dao_span_cases.tsv");
const JIYO_CASES: &str = include_str!("../../../../data/fixtures/jiyo_span_cases.tsv");
const HUMBLE_CASES: &str = include_str!("../../../../data/fixtures/humble_span_cases.tsv");
const CASUAL_PREFINAL_CASES: &str =
    include_str!("../../../../data/fixtures/casual_prefinal_span_cases.tsv");
const TOPIC_PREDICATE_CASES: &str =
    include_str!("../../../../data/fixtures/topic_predicate_span_cases.tsv");
const ENRICHED_PREDICATES_SOURCE: &str = "data/enriched/predicates.tsv";
const DEPENDENT_SUBJECT_CASES: &str =
    include_str!("../../../../data/fixtures/dependent_subject_cases.tsv");
const ELAPSED_MEASURE_CASES: &str =
    include_str!("../../../../data/fixtures/elapsed_measure_cases.tsv");
const EMPHATIC_PARTICLE_CASES: &str =
    include_str!("../../../../data/fixtures/emphatic_particle_cases.tsv");
const NOMINAL_ONLY_CASES: &str = include_str!("../../../../data/fixtures/nominal_only_cases.tsv");
const DICTIONARY_NUMERIC_UNIT_CASES: &str =
    include_str!("../../../../data/fixtures/dictionary_numeric_unit_cases.tsv");
const PREFIXED_NOMINAL_COPULA_CASES: &str =
    include_str!("../../../../data/fixtures/prefixed_nominal_copula_cases.tsv");
const ADNOMINAL_OBJECT_ATTACHMENT_CASES: &str =
    include_str!("../../../../data/fixtures/adnominal_object_attachment_cases.tsv");
const QUERY_MATRIX_POS_REVIEW_CASES: &str =
    include_str!("../../../../data/fixtures/query_matrix_pos_review_cases.tsv");
const QUANTIFYING_ADVERB_CASES: &str =
    include_str!("../../../../data/fixtures/quantifying_adverb_cases.tsv");
const BIEUP_ADVERBIAL_CASES: &str =
    include_str!("../../../../data/fixtures/bieup_adverbial_cases.tsv");
const ENRICHED_PREDICATES: &str = include_str!("../../../../data/enriched/predicates.tsv");

fn main() -> Result<(), Box<dyn Error>> {
    let arguments = env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let (full_pos_path, component_path, review_file) = match arguments.as_slice() {
        [full_pos, component] => (full_pos, component, None),
        [full_pos, component, flag, path] if flag.as_os_str() == "--reviewed-differences" => {
            (full_pos, component, Some(std::fs::read_to_string(path)?))
        }
        _ => return Err(usage_error("invalid gold verifier arguments").into()),
    };
    let mut reviewed = match &review_file {
        Some(input) => ReviewedDifferences::parse(input)?,
        None => ReviewedDifferences::default(),
    };
    let full_pos = std::fs::read(full_pos_path)?;
    let component_resource = std::fs::read(component_path)?;
    let harness = GoldHarness::with_full_pos_and_component(component_resource, &full_pos)?;
    let (cases, warnings) = load_morphology_cases()?;
    if !warnings.is_empty() {
        return Err(format!("gold fixture warnings: {warnings:#?}").into());
    }

    let mut failures = Vec::new();
    let mut raw_differences = 0;
    let mut reviewed_differences = 0;
    for case in &cases {
        if !harness.auto_includes_expected_pos(case)? {
            failures.push(format!(
                "query={:?} pos={:?} feature={}: auto analysis omitted the expected POS",
                case.query, case.pos, case.feature,
            ));
            continue;
        }
        let outcome = harness.evaluate(case)?;
        raw_differences += usize::from(!outcome.matches_expectation());
        if let Some(review) = harness.evaluate_reviewed_spans(case)? {
            println!(
                "query={:?} pos={:?} text={:?}: raw_expected={}, raw_actual={}, contract_spans={:?}, actual_spans={:?}",
                case.query,
                case.pos,
                case.text,
                outcome.expected_match,
                outcome.actual_match,
                review.expected,
                review.actual,
            );
            if review.actual != review.expected {
                failures.push(format!(
                    "query={:?} pos={:?} text={:?}: expected reviewed spans {:?}, got {:?}",
                    case.query, case.pos, case.text, review.expected, review.actual,
                ));
            }
        } else if !outcome.matches_expectation() {
            if !outcome.expected_match {
                let check = Check {
                    fixture: BASE_GOLD,
                    case: &case.feature,
                    query: &case.query,
                    pos: case.pos,
                    boundary: BoundaryPolicy::Smart,
                    expectation: "no-match",
                    target: None,
                    text: &case.text,
                };
                if reviewed.contains_check(&check) {
                    let matches = harness.find_lemma_matches(
                        &case.query,
                        &case.text,
                        fixture_coarse_pos(case.pos),
                        BoundaryPolicy::Smart,
                    )?;
                    if reviewed.verify_difference(&check, &matches) {
                        reviewed_differences += 1;
                        let returned = matches
                            .iter()
                            .map(|matched| &matched.span)
                            .collect::<Vec<_>>();
                        println!(
                            "{BASE_GOLD} {:?} {:?}: recorded additional return, returned_spans={returned:?}",
                            case.query, case.text,
                        );
                        continue;
                    }
                }
            }
            failures.push(format!(
                "query={:?} pos={:?} feature={} text={:?}: expected_match={}, actual_match={}",
                case.query,
                case.pos,
                case.feature,
                case.text,
                outcome.expected_match,
                outcome.actual_match,
            ));
        }
    }
    println!(
        "morphology gold raw differences: {raw_differences}/{}",
        cases.len()
    );
    println!("morphology gold recorded contract differences: {reviewed_differences}");
    let mut suite_errors = Vec::new();
    if !failures.is_empty() {
        suite_errors.push(format!(
            "{} of {} morphology gold cases failed:\n{}",
            failures.len(),
            cases.len(),
            failures.join("\n"),
        ));
    }

    if let Err(error) = verify_walk_hang_stress(&harness) {
        suite_errors.push(error.to_string());
    }
    if let Err(error) = verify_span_cases(
        &harness,
        "attached auxiliary",
        ATTACHED_AUXILIARY_CASES,
        &mut reviewed,
    ) {
        suite_errors.push(error.to_string());
    }
    let enriched_harness =
        harness.with_enriched_predicates(ENRICHED_PREDICATES_SOURCE, ENRICHED_PREDICATES)?;
    for (fixture, cases) in [
        ("UD morphology", UD_MORPHOLOGY_CASES),
        ("bound si suffix", BOUND_SI_CASES),
        ("dependent noun subject", DEPENDENT_SUBJECT_CASES),
        ("elapsed measure", ELAPSED_MEASURE_CASES),
        ("emphatic particle", EMPHATIC_PARTICLE_CASES),
        ("nominal only", NOMINAL_ONLY_CASES),
        ("dictionary numeric units", DICTIONARY_NUMERIC_UNIT_CASES),
        ("prefixed nominal copula", PREFIXED_NOMINAL_COPULA_CASES),
        (
            "adnominal object attachment",
            ADNOMINAL_OBJECT_ATTACHMENT_CASES,
        ),
        ("query matrix POS review", QUERY_MATRIX_POS_REVIEW_CASES),
        ("quantifying adverbs", QUANTIFYING_ADVERB_CASES),
        ("bieup adverbials", BIEUP_ADVERBIAL_CASES),
        ("interrogative endings", INTERROGATIVE_CASES),
        ("prospective endings", PROSPECTIVE_CASES),
        ("seoya endings", SEOYA_CASES),
        ("meuro endings", MEURO_CASES),
        ("mse endings", MSE_CASES),
        ("dao endings", DAO_CASES),
        ("jiyo endings", JIYO_CASES),
        ("humble endings", HUMBLE_CASES),
        ("casual prefinal endings", CASUAL_PREFINAL_CASES),
        ("topic before predicate", TOPIC_PREDICATE_CASES),
    ] {
        if let Err(error) = verify_span_cases(&enriched_harness, fixture, cases, &mut reviewed) {
            suite_errors.push(error.to_string());
        }
    }
    for verify in [
        verify_context_homographs,
        verify_copula_conditionals,
        verify_automatic_quantities,
    ] {
        if let Err(error) = verify(&enriched_harness) {
            suite_errors.push(error.to_string());
        }
    }
    if let Err(error) = reviewed.ensure_all_verified() {
        suite_errors.push(error);
    }
    if !suite_errors.is_empty() {
        return Err(suite_errors.join("\n\n").into());
    }

    println!(
        "morphology gold with auto-POS coverage: {} cases and walk/hang stress passed",
        cases.len()
    );
    Ok(())
}

fn verify_automatic_quantities(harness: &GoldHarness) -> Result<(), Box<dyn Error>> {
    for (query, text, surface) in [
        ("월", "6월에는 장마가 시작된다.", Some("월에는")),
        ("킬로미터", "여기서 2킬로미터 걸었다.", Some("킬로미터")),
        ("수", "길이가 수미터에 이른다.", Some("수")),
        ("여러", "여러분이 도와주세요.", None),
        ("여러", "여러모로 고맙습니다.", None),
    ] {
        let expected = surface
            .map(|word| {
                let start = text.find(word).expect("fixture surface is present");
                start..start + word.len()
            })
            .into_iter()
            .collect::<Vec<_>>();
        let actual = harness.find_all(query, text)?;
        if actual != expected {
            return Err(
                format!("{query} in {text:?}: expected {expected:?}, got {actual:?}").into(),
            );
        }
    }
    Ok(())
}

fn verify_context_homographs(harness: &GoldHarness) -> Result<(), Box<dyn Error>> {
    for (query, pos, text, surface) in [
        (
            "되다",
            CoarsePos::Verb,
            "신청만으로 자동 승인이 돼지는 건 아니에요.",
            "돼지는",
        ),
        (
            "되다",
            CoarsePos::Verb,
            "첫 번째 기능은 업데이트하면 자동으로 돼지고요, 두 번째는 따로 켜야 해요.",
            "돼지고요",
        ),
        (
            "가다",
            CoarsePos::Verb,
            "물살이 세서 앞으로 잘 가지지 않았다.",
            "가지지",
        ),
        (
            "가다",
            CoarsePos::Verb,
            "밀물이 시작되자 노를 젓지 않아도 배가 앞으로 가지는 게 신기했다.",
            "가지는",
        ),
        ("돼지", CoarsePos::Noun, "돼지는 잡식 동물이다.", "돼지는"),
        (
            "돼지",
            CoarsePos::Noun,
            "이쪽은 돼지고요, 저쪽은 소예요.",
            "돼지",
        ),
        (
            "가지다",
            CoarsePos::Verb,
            "그는 재산을 가지지 않았다.",
            "가지지",
        ),
        ("가지", CoarsePos::Noun, "가지는 보라색 채소다.", "가지는"),
        ("가다", CoarsePos::Verb, "그곳에 가지는 않았다.", "가지는"),
        ("가다", CoarsePos::Verb, "그곳에 가지는 못했다.", "가지는"),
        ("가다", CoarsePos::Verb, "그곳에 가지는 마라.", "가지는"),
        ("뭐", CoarsePos::Pronoun, "지금 뭐 하나?", "뭐"),
        ("뭐", CoarsePos::Pronoun, "지금 뭔가?", "뭔가"),
        ("무엇", CoarsePos::Pronoun, "뭔가를 찾고 있다.", "뭔가를"),
        (
            "어디",
            CoarsePos::Pronoun,
            "어딘가에서 전화가 왔다.",
            "어딘가에서",
        ),
        (
            "불과",
            CoarsePos::Noun,
            "그가 바라는 것은 불과, 곧 부처의 깨달음이다.",
            "불과",
        ),
        (
            "제",
            CoarsePos::Pronoun,
            "그건 제 규정이 아니라 위원회가 정한 규정입니다.",
            "제",
        ),
    ] {
        let start = text.find(surface).expect("target appears in the fixture");
        for boundary in [BoundaryPolicy::Smart, BoundaryPolicy::Any] {
            let matches = harness.find_lemma_matches(query, text, pos, boundary)?;
            if !matches
                .iter()
                .any(|matched| matched.span == (start..start + surface.len()))
            {
                return Err(
                    format!("{query} {boundary:?}: expected {surface:?} in {text:?}").into(),
                );
            }
        }
    }
    for (ask, text) in [
        (true, "면접에서는 무엇을 물어보더냐?"),
        (false, "새 장난감을 주니까 강아지가 물어보더냐?"),
    ] {
        let surface = "물어보더냐";
        let start = text.find(surface).expect("target appears in the fixture");
        for (query, contextual_match) in [("묻다", ask), ("물다", !ask)] {
            // Both forms are valid at the same span. Sentence meaning supplies the raw label.
            for boundary in [BoundaryPolicy::Smart, BoundaryPolicy::Any] {
                let matches = harness.find_lemma_matches(query, text, CoarsePos::Verb, boundary)?;
                if !matches
                    .iter()
                    .any(|matched| matched.span == (start..start + surface.len()))
                {
                    return Err(format!(
                        "{query} {boundary:?}: expected {surface:?} in {text:?}, contextual_match={contextual_match}"
                    )
                    .into());
                }
            }
        }
    }
    for (query, text, expected) in [
        (
            "전공",
            "전공과를 신설하고 전공과 취미를 조사했다.",
            [0..6, 26..35],
        ),
        (
            "군",
            "군 복무를 마치고 군복무 경험을 정리했다.",
            [0..3, 24..27],
        ),
    ] {
        let matches =
            harness.find_lemma_matches(query, text, CoarsePos::Noun, BoundaryPolicy::Smart)?;
        let spans: Vec<_> = matches.into_iter().map(|matched| matched.span).collect();
        if spans != expected {
            return Err(format!("{query} {text:?}: expected {expected:?}, got {spans:?}").into());
        }
    }
    Ok(())
}

fn verify_copula_conditionals(harness: &GoldHarness) -> Result<(), Box<dyn Error>> {
    for (query, text, surface) in [
        ("이다", "가까운 가족이라도 지켜야 할 예절이 있다.", "이라도"),
        (
            "이다",
            "설사 그 소문이 진짜라도 우리와는 상관없는 일이야.",
            "진짜라도",
        ),
        (
            "이다",
            "네 말이 전부 거짓말이라도 나는 너를 아직 믿고 싶어.",
            "이라도",
        ),
        (
            "이다",
            "내가 아무리 수험생이라도 하루 종일 공부만 할 수는 없다.",
            "이라도",
        ),
        ("이다", "내가 그 사람이라도 화가 났을 거야.", "이라도"),
        ("이다", "너와 함께라면 난 어디든지 갈 수 있어.", "함께라면"),
        ("이다", "내가 너라면 그런 일은 하지 않겠다.", "너라면"),
        (
            "이다",
            "저에게라면 얼마든지 말씀하셔도 됩니다.",
            "저에게라면",
        ),
        (
            "새다",
            "길 안내원이 여기서 옆길로 새라면 그대로 가면 돼.",
            "새라면",
        ),
        ("아니다", "고의가 아니라도 사과는 해야지.", "아니라도"),
        ("아니다", "범인이 아니라면 누가 한 짓이지?", "아니라면"),
        ("이다", "그분이 선생님이시라도 규칙은 같아요.", "이시라도"),
        (
            "이다",
            "그분이 선생님이시라면 설명해 주실 거예요.",
            "이시라면",
        ),
        ("이다", "운동이 산책이라도 준비는 필요하다.", "이라도"),
        ("이다", "이게 영화라도 결말이 너무 뻔해.", "영화라도"),
        (
            "이다",
            "내가 만약 새라면 저 하늘을 훨훨 날아다닐 텐데.",
            "새라면",
        ),
        ("이다", "그 글자가 가라면 첫 칸에 써.", "가라면"),
        ("이다", "아이들이 가라면 먼저 보낼게요.", "가라면"),
    ] {
        let start = text.find(surface).expect("target appears in the fixture");
        let pos = if query == "새다" {
            CoarsePos::Verb
        } else {
            CoarsePos::Adjective
        };
        for boundary in [BoundaryPolicy::Smart, BoundaryPolicy::Any] {
            let matches = harness.find_lemma_matches(query, text, pos, boundary)?;
            let exact = matches
                .iter()
                .any(|matched| matched.span == (start..start + surface.len()));
            if !exact {
                return Err(format!(
                    "{query} {boundary:?}: unexpected range for {surface:?} in {text:?}"
                )
                .into());
            }
        }
    }
    Ok(())
}

fn verify_span_cases(
    harness: &GoldHarness,
    fixture: &str,
    cases: &str,
    reviewed: &mut ReviewedDifferences<'_>,
) -> Result<(), Box<dyn Error>> {
    let mut failures = Vec::new();
    let mut checks = 0;
    let mut raw_differences = 0;
    let mut reviewed_checks = 0;
    let mut reviewed_differences = 0;
    for (index, line) in cases.lines().enumerate().skip(1) {
        let invalid_row = || format!("invalid {fixture} fixture row {}", index + 1);
        let fields = line.split('\t').collect::<Vec<_>>();
        let [
            id,
            query,
            pos,
            raw_expectation,
            start,
            end,
            text,
            contract_review @ ..,
        ] = fields.as_slice()
        else {
            return Err(invalid_row().into());
        };
        let pos = FixturePos::parse(pos).ok_or_else(invalid_row)?;
        let coarse_pos = match pos {
            FixturePos::Noun
            | FixturePos::Pronoun
            | FixturePos::Numeral
            | FixturePos::Verb
            | FixturePos::Adjective
            | FixturePos::Determiner
            | FixturePos::Adverb => fixture_coarse_pos(pos),
            _ => return Err(invalid_row().into()),
        };
        let raw_start: usize = start.parse()?;
        let raw_end: usize = end.parse()?;
        let raw = raw_start..raw_end;
        if text.get(raw.clone()).is_none_or(str::is_empty) {
            return Err(invalid_row().into());
        }
        let mut reviewed_ranges = Vec::new();
        let (expectation, target_span, contract_text) = match (*raw_expectation, contract_review) {
            (expectation, []) => (expectation, raw.clone(), *text),
            ("no-match", ["structurally-indistinguishable-homograph"]) => {
                ("smart-only-exact", raw.clone(), *text)
            }
            ("no-match-both", ["structurally-indistinguishable-homograph"]) => {
                ("only-exact", raw.clone(), *text)
            }
            (
                raw @ ("exact" | "smart-exact" | "only-exact" | "smart-only-exact" | "no-match"
                | "no-match-both"),
                ["orthographic-correction", "no-match", corrected],
            ) if corrected != text => {
                let expectation = match raw {
                    "exact" | "only-exact" | "no-match-both" => "no-match-both",
                    _ => "no-match",
                };
                (expectation, 0..corrected.len(), *corrected)
            }
            (
                "exact" | "only-exact" | "smart-exact" | "smart-only-exact",
                ["complete-inflection-span", start, end],
            ) => {
                let reviewed = start.parse()?..end.parse()?;
                if reviewed.start > raw.start || reviewed.end < raw.end || reviewed == raw {
                    return Err(invalid_row().into());
                }
                let expectation = if raw_expectation.starts_with("smart-") {
                    "smart-only-exact"
                } else {
                    "only-exact"
                };
                (expectation, reviewed, *text)
            }
            (
                "exact" | "smart-exact" | "only-exact" | "smart-only-exact" | "no-match"
                | "no-match-both",
                ["orthographic-correction", start, end, corrected],
            ) if corrected != text => {
                let expectation = match *raw_expectation {
                    "exact" | "only-exact" | "no-match-both" => "only-exact",
                    _ => "smart-only-exact",
                };
                (expectation, start.parse()?..end.parse()?, *corrected)
            }
            (
                raw_kind @ ("smart-only-exact" | "only-exact" | "no-match" | "no-match-both"),
                ["additional-source-spans", extra @ ..],
            ) if !extra.is_empty() => {
                reviewed_ranges.push(raw.clone());
                for pair in extra.chunks(2) {
                    let [start, end] = pair else {
                        return Err(invalid_row().into());
                    };
                    let extra = start.parse()?..end.parse()?;
                    if text.get(extra.clone()).is_none_or(str::is_empty)
                        || reviewed_ranges.contains(&extra)
                    {
                        return Err(invalid_row().into());
                    }
                    reviewed_ranges.push(extra);
                }
                reviewed_ranges.sort_unstable_by_key(|span| (span.start, span.end));
                let expectation = match raw_kind {
                    "no-match-both" | "only-exact" => "only-exact",
                    _ => "smart-only-exact",
                };
                (expectation, raw.clone(), *text)
            }
            _ => return Err(invalid_row().into()),
        };
        let only_span = matches!(expectation, "only-exact" | "smart-only-exact");
        let exact = only_span || matches!(expectation, "exact" | "smart-exact");
        let whole_sentence_negative =
            matches!(*contract_review, ["orthographic-correction", "no-match", _]);
        let expected = match expectation {
            "match" | "exact" | "smart-exact" | "only-exact" | "smart-only-exact" => true,
            "no-match" | "no-match-both" => false,
            _ => return Err(invalid_row().into()),
        };
        let (start, end) = (target_span.start, target_span.end);
        let target = contract_text.get(start..end).ok_or_else(invalid_row)?;
        if target.is_empty() {
            return Err(invalid_row().into());
        }
        for boundary in [BoundaryPolicy::Smart, BoundaryPolicy::Any] {
            if boundary == BoundaryPolicy::Any
                && (expectation == "no-match" || expectation.starts_with("smart-"))
            {
                continue;
            }
            let matches = harness.find_lemma_matches(query, contract_text, coarse_pos, boundary)?;
            let required_ranges = if reviewed_ranges.is_empty() {
                std::slice::from_ref(&target_span)
            } else {
                reviewed_ranges.as_slice()
            };
            let cores = || {
                matches
                    .iter()
                    .flat_map(|matched| matched.atoms.iter().map(|atom| &atom.core))
            };
            let found = if only_span {
                matches
                    .iter()
                    .map(|matched| &matched.span)
                    .eq(required_ranges)
            } else if exact {
                matches.iter().any(|matched| matched.span == (start..end))
            } else if whole_sentence_negative {
                !matches.is_empty()
            } else {
                cores().any(|span| span.start < end && start < span.end)
            };
            checks += 1;
            if contract_review.is_empty() {
                raw_differences += usize::from(found != expected);
            } else {
                reviewed_checks += 1;
                let raw_matches = if contract_text == *text {
                    None
                } else {
                    Some(harness.find_lemma_matches(query, text, coarse_pos, boundary)?)
                };
                let original = raw_matches.as_deref().unwrap_or(&matches);
                let raw_found = match *raw_expectation {
                    "no-match" | "no-match-both" => original
                        .iter()
                        .flat_map(|matched| matched.atoms.iter().map(|atom| &atom.core))
                        .any(|span| span.start < raw.end && raw.start < span.end),
                    "exact" | "smart-exact" => original.iter().any(|matched| matched.span == raw),
                    "only-exact" | "smart-only-exact" => {
                        matches!(original, [matched] if matched.span == raw)
                    }
                    _ => unreachable!("raw expectation validated with contract review"),
                };
                let raw_expected = !matches!(*raw_expectation, "no-match" | "no-match-both");
                raw_differences += usize::from(raw_found != raw_expected);
                let returned = matches
                    .iter()
                    .map(|matched| &matched.span)
                    .collect::<Vec<_>>();
                println!(
                    "{id} {boundary:?}: raw={raw_expectation}, raw_span={raw:?}, raw_match={raw_found}, contract={expectation}, contract_span={target_span:?}, contract_match={found}, returned_spans={returned:?}"
                );
                if !reviewed_ranges.is_empty() {
                    println!("{id} {boundary:?}: contract_spans={reviewed_ranges:?}");
                }
                if let Some(raw_matches) = raw_matches {
                    let original_spans = raw_matches
                        .iter()
                        .map(|matched| &matched.span)
                        .collect::<Vec<_>>();
                    println!("{id} {boundary:?}: original_returned_spans={original_spans:?}");
                }
            }
            if found != expected {
                let returned = matches
                    .iter()
                    .map(|matched| &matched.span)
                    .collect::<Vec<_>>();
                let mut failure = format!(
                    "{id} {boundary:?}: target={target:?} at {start}..{end}, expected={expectation}, returned_spans={returned:?}"
                );
                if !reviewed_ranges.is_empty() {
                    write!(failure, ", contract_spans={reviewed_ranges:?}")?;
                }
                if !exact {
                    write!(failure, ", core_spans={:?}", cores().collect::<Vec<_>>())?;
                }
                let check = Check {
                    fixture,
                    case: id,
                    query,
                    pos,
                    boundary,
                    expectation,
                    target: Some(target_span.clone()),
                    text: contract_text,
                };
                let only_additions = !expected
                    || (only_span
                        && required_ranges
                            .iter()
                            .all(|range| matches.iter().any(|matched| &matched.span == range)));
                if only_additions && reviewed.verify_difference(&check, &matches) {
                    reviewed_differences += 1;
                    println!("{fixture}: recorded contract difference: {failure}");
                } else {
                    failures.push(failure);
                }
            }
        }
    }
    println!(
        "{fixture}: {checks} checks, {raw_differences} raw differences, {} contract differences, {reviewed_checks} reviewed checks, {reviewed_differences} recorded differences",
        failures.len() + reviewed_differences
    );
    if !failures.is_empty() {
        return Err(format!("{fixture} mismatches:\n{}", failures.join("\n")).into());
    }
    Ok(())
}

fn verify_walk_hang_stress(harness: &GoldHarness) -> Result<(), Box<dyn Error>> {
    let hang_raw_spans = [
        280..292,
        293..302,
        616..634,
        649..658,
        847..853,
        1325..1334,
        1350..1359,
        1669..1684,
        1846..1858,
        1860..1872,
        1891..1906,
        1907..1919,
        1961..1970,
        2360..2372,
        2694..2700,
        2708..2714,
        2725..2731,
        2739..2745,
        2810..2813,
        2960..2966,
        3047..3056,
    ];
    let hang_contract_additions = [
        // 걸- + -(으)ㄹ can modify the noun 보고, with the subject particle omitted.
        (1042..1045, "걸"),
        // The object of 했다 can remain outside the purpose clause of 걸- + -려.
        (2769..2775, "걸려"),
    ];
    let expectations = [
        (
            "v:걷다",
            97,
            &[
                "걸었다며",
                "걸었잖소",
                "걸으시면",
                "걷더니",
                "걸읍시다",
                "걷도록",
            ][..],
        ),
        (
            "v:걸다",
            hang_raw_spans.len(),
            &["걸었다며", "걸었잖소", "걸어온", "걸어가십니까", "걸고"][..],
        ),
    ];
    let forbidden = [
        "걸머지고",
        "걸터앉았다",
        "걷잡을",
        "걷히자",
        "걸려",
        "걸신들린",
    ];

    for (query, raw_count, required) in expectations {
        let ranges = harness.find_all(query, WALK_HANG_STRESS)?;
        let reviewed = if query == "v:걸다" {
            let reviewed = &hang_contract_additions[..];
            let mut expected = hang_raw_spans.to_vec();
            for (span, surface) in reviewed {
                if WALK_HANG_STRESS.get(span.clone()) != Some(*surface) {
                    return Err(format!("invalid walk/hang contract span {span:?}").into());
                }
                expected.push(span.clone());
            }
            expected.sort_unstable_by_key(|span| span.start);
            println!(
                "walk/hang stress query={query:?}: raw_expected_count={raw_count}, actual_count={}, contract_additions={reviewed:?}",
                ranges.len()
            );
            if ranges != expected {
                return Err(format!(
                    "walk/hang stress query={query:?}: expected contract spans {expected:?}, got {ranges:?}"
                )
                .into());
            }
            reviewed
        } else {
            &[]
        };
        let contract_count = raw_count + reviewed.len();
        if ranges.len() != contract_count {
            return Err(format!(
                "walk/hang stress query={query:?}: expected {contract_count} contract spans, got {}: {ranges:?}",
                ranges.len(),
            )
            .into());
        }
        for required_prefix in required {
            let required_starts = WALK_HANG_STRESS
                .match_indices(required_prefix)
                .map(|(start, _)| start)
                .collect::<Vec<_>>();
            if required_starts.is_empty()
                || !ranges
                    .iter()
                    .any(|range| required_starts.contains(&range.start))
            {
                return Err(format!(
                    "walk/hang stress query={query:?}: required surface {required_prefix:?} was omitted"
                )
                .into());
            }
        }
        for forbidden_prefix in forbidden {
            let forbidden_starts = WALK_HANG_STRESS
                .match_indices(forbidden_prefix)
                .map(|(start, _)| start)
                .collect::<Vec<_>>();
            if ranges.iter().any(|range| {
                forbidden_starts.contains(&range.start)
                    && !reviewed.iter().any(|(span, _)| span == range)
            }) {
                return Err(format!(
                    "walk/hang stress query={query:?}: derived lemma {forbidden_prefix:?} was matched"
                )
                .into());
            }
        }
    }
    Ok(())
}

fn usage_error(message: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!(
            "{message}\nusage: verify-gold <lexicon.bin> <morphology-component-compact.kfc> [--reviewed-differences <audit.tsv>]"
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use kfind_data::{
        COMPONENT_RESOURCE_SOURCE_DIGEST, MecabSourceMorphologyEntry, encode_component_resource,
    };

    fn door_harness() -> GoldHarness {
        let entry = MecabSourceMorphologyEntry {
            surface: "문".into(),
            pos: "NNG".into(),
            left_id: 0,
            right_id: 0,
            word_cost: 0,
            analysis_type: "*".into(),
            start_pos: "NNG".into(),
            end_pos: "NNG".into(),
            expression: "*".into(),
        };
        let component = encode_component_resource(COMPONENT_RESOURCE_SOURCE_DIGEST, &[entry])
            .expect("test component resource");
        GoldHarness::with_component(component).expect("gold harness")
    }

    #[test]
    fn additional_source_spans_require_the_complete_result() {
        let harness = door_harness();
        let row = "id\tquery\tpos\texpected\tbyte_start\tbyte_end\ttext\tcontract_review\n\
                   case\t문\tnoun\tsmart-only-exact\t17\t23\t문이 닫히고 문이 열렸다.";
        verify_span_cases(
            &harness,
            "additional spans",
            &format!("{row}\tadditional-source-spans\t0\t6"),
            &mut ReviewedDifferences::default(),
        )
        .expect("both exact ranges are returned");

        // A raw negative can have a reviewed analysis alongside an independent match.
        let negative = row.replace("smart-only-exact", "no-match");
        verify_span_cases(
            &harness,
            "reviewed negative with a second match",
            &format!("{negative}\tadditional-source-spans\t0\t6"),
            &mut ReviewedDifferences::default(),
        )
        .expect("the review preserves both ranges despite the raw negative");

        // A shorter reviewed span is valid UTF-8 but does not match the returned inflection.
        let error = verify_span_cases(
            &harness,
            "additional spans",
            &format!("{row}\tadditional-source-spans\t0\t3"),
            &mut ReviewedDifferences::default(),
        )
        .expect_err("a different span set must fail")
        .to_string();
        assert!(error.contains("returned_spans=[0..6, 17..23]"));
        assert!(error.contains("contract_spans=[0..3, 17..23]"));
    }

    #[test]
    fn recorded_additions_preserve_the_required_range_and_exact_result() {
        let harness = door_harness();
        let text = "문이 닫히고 문이 열렸다.";
        for (start, end, recorded, passes) in [
            (17, 23, "0..6, 17..23", true),
            // Removing a known result or the required positive range still fails.
            (17, 23, "17..23", false),
            (3, 6, "0..6, 17..23", false),
        ] {
            let case = format!(
                "id\tquery\tpos\texpected\tbyte_start\tbyte_end\ttext\ncase\t문\tnoun\tsmart-only-exact\t{start}\t{end}\t{text}"
            );
            let audit = format!(
                "{}\nfixture\tcase\t문\tnoun\tSmart\tsmart-only-exact\t{start}..{end}\t{recorded}\t0..6 문이\t7\t동형 반환을 검토함\ttest\t{text}",
                verify_gold_review::HEADER,
            );
            let mut reviewed = ReviewedDifferences::parse(&audit).expect("valid audit row");
            let result = verify_span_cases(&harness, "fixture", &case, &mut reviewed);
            if passes {
                result.expect("a recorded exact addition is reported and accepted");
                reviewed
                    .ensure_all_verified()
                    .expect("the recorded addition is current");
            } else {
                let error = result.expect_err("a changed result or missing positive fails");
                assert!(error.to_string().contains("case Smart"));
            }
        }
    }

    #[test]
    fn audit_reports_resolved_and_unmatched_entries() {
        let harness = door_harness();
        let text = "문이 닫혔다.";
        let case = format!(
            "id\tquery\tpos\texpected\tbyte_start\tbyte_end\ttext\ncase\t문\tnoun\tsmart-only-exact\t0\t6\t{text}"
        );
        let audit = format!(
            "{}\nfixture\tcase\t문\tnoun\tSmart\tsmart-only-exact\t0..6\t0..6, 3..6\t3..6 이\t1\t이전 추가 범위\ttest\t{text}\nfixture\tabsent\t문\tnoun\tSmart\tno-match\t0..3\t0..6\t0..6 문이\t7\t삭제된 검사\ttest\t{text}",
            verify_gold_review::HEADER,
        );
        let mut reviewed = ReviewedDifferences::parse(&audit).expect("valid audit rows");
        verify_span_cases(&harness, "fixture", &case, &mut reviewed)
            .expect("the current match satisfies the gold expectation");
        let error = reviewed
            .ensure_all_verified()
            .expect_err("stale audit entries must fail");
        assert!(error.contains("row 2: fixture case Smart"));
        assert!(error.contains("row 3: fixture absent Smart"));
    }

    #[test]
    fn corrected_negative_checks_the_whole_sentence_in_each_requested_mode() {
        let harness = door_harness();
        let row = "id\tquery\tpos\texpected\tbyte_start\tbyte_end\ttext\tcontract_review\n\
                   case\t문\tnoun\tno-match-both\t0\t3\t벽이높다.\torthographic-correction\tno-match";
        verify_span_cases(
            &harness,
            "corrected negative",
            &format!("{row}\t벽이 높다."),
            &mut ReviewedDifferences::default(),
        )
        .expect("the corrected sentence has no matches");

        // Deliberately return a match beyond the original marked range.
        let error = verify_span_cases(
            &harness,
            "corrected negative",
            &format!("{row}\t벽이 높다. 문이 열렸다."),
            &mut ReviewedDifferences::default(),
        )
        .expect_err("a match elsewhere in the corrected sentence must fail")
        .to_string();
        assert!(error.contains("case Smart"));
        assert!(error.contains("case Any"));
        assert!(error.contains("returned_spans=[15..21]"));
    }
}
