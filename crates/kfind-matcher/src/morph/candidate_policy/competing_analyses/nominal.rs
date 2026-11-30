use std::{ops::Range, sync::LazyLock};

use kfind_morph::{
    CoarsePos, ConstraintResolver, ContinuationState, DEFAULT_LATTICE_NODE_LIMIT, ParticleVerifier,
    PredicatePos, RuleId, decompose_syllable,
    hangul::{JONG_NIEUN, JONG_RIEUL},
    matches_negative_auxiliary_inflection, verify_copula_surface_after_nominal,
};
use kfind_query::{AtomPlan, CandidateConsumption, CandidateProgram};
use unicode_normalization::UnicodeNormalization;

use crate::{
    DEFAULT_ANALYSIS_WINDOW_LIMITS,
    boundary::{
        bounded_surrounding_token_span, is_boundary_after, is_boundary_before,
        is_sentence_end_after, next_character_with_end, surrounding_token_span,
    },
};

use super::{ADNOMINAL_RULE_IDS, ExecutedCandidate, MAX_CONSUMPTION_BYTES, context};

include!("../../../../../../data/rules/krdict-nada-subjects.rs");

const SINCE_HEADS: &[&str] = include!("../../../../../../data/rules/krdict-since-heads.rs");
const WATER_TREATMENT_MATERIALS: &[&str] =
    include!("../../../../../../data/rules/attested-water-treatment-materials.rs");
const DEPARTURE_DOCTRINES: &[(&str, &str)] =
    include!("../../../../../../data/rules/attested-departure-doctrines.rs");

fn is_departure_doctrine(name: &str, tail: &str) -> bool {
    DEPARTURE_DOCTRINES.iter().any(|(stem, basis_tail)| {
        name == *stem
            && tail.strip_prefix(basis_tail).is_some_and(|tail| {
                let (host, ending) = tail
                    .strip_prefix('자')
                    .map_or((*basis_tail, tail), |ending| ("자", ending));
                static PARTICLES: LazyLock<ParticleVerifier> =
                    LazyLock::new(ParticleVerifier::default);
                ending.is_empty()
                    || PARTICLES.verify_exact(host, ending).is_some()
                    || host
                        .chars()
                        .next_back()
                        .is_some_and(|last| verify_copula_surface_after_nominal(last, ending))
                    || ending
                        .strip_prefix("들")
                        .is_some_and(|ending| verify_copula_surface_after_nominal('들', ending))
            })
    })
}

pub(in crate::morph::candidate_policy) fn has_departure_doctrine_name(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
) -> bool {
    let core = &candidate.verified.core;
    if *core != candidate.consumed
        || !matches!(
            branch.consumption,
            CandidateConsumption::NominalParticleChain { .. }
        )
        || !haystack.get(..core.start).is_some_and(|before| {
            before.ends_with("탈".as_bytes()) || before.ends_with("탈".as_bytes())
        })
    {
        return false;
    }
    let Ok(whole) = bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    matches!(haystack.get(whole.start..core.start), Some(prefix)
        if prefix == "탈".as_bytes() || prefix == "탈".as_bytes())
        && context::normalized_token(haystack, core.clone())
            .zip(context::normalized_token(haystack, core.end..whole.end))
            .is_some_and(|(name, tail)| is_departure_doctrine(&name, &tail))
}

fn has_water_treatment_noun(
    haystack: &[u8],
    core: &Range<usize>,
    whole: &Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    if core.start == whole.start
        || !matches!(haystack.get(core.clone()), Some(part)
        if part == "수".as_bytes() || part == "수".as_bytes())
        || context::normalized_token(haystack, whole.start..core.start).as_deref() != Some("정")
    {
        return false;
    }
    let Some(tail) = context::normalized_token(haystack, core.end..whole.end) else {
        return false;
    };
    let Some((mut end, mut word)) = context::next_word_on_line(haystack, whole.end) else {
        return false;
    };
    let coordinated = match tail.as_ref() {
        "와" => true,
        "" if matches!(word.as_ref(), "및" | "또는") => {
            let Some(next) = context::next_word_on_line(haystack, end) else {
                return false;
            };
            (end, word) = next;
            true
        }
        "" => false,
        _ => return false,
    };
    let takes_treatment = |word: &str| {
        word.strip_prefix("처리에").is_some_and(|focus| {
            focus.is_empty() || resolver.has_nominal_focus_particle_tail(focus)
        })
    };
    if coordinated {
        let water_stem = |word: &str| word.starts_with("폐수") || word.starts_with("하수");
        if !water_stem(&word) && resolver.has_complete_nominal_surface(&word) {
            let Some(next) = context::next_word_on_line(haystack, end) else {
                return false;
            };
            (end, word) = next;
        }
        if !word
            .strip_prefix("폐수")
            .or_else(|| word.strip_prefix("하수"))
            .is_some_and(|suffix| suffix.is_empty() || takes_treatment(suffix))
        {
            return false;
        }
        if matches!(word.as_ref(), "폐수" | "하수") {
            let Some(next) = context::next_word_on_line(haystack, end) else {
                return false;
            };
            (end, word) = next;
            if !takes_treatment(&word) {
                return false;
            }
        }
    } else if !takes_treatment(&word) {
        return false;
    }
    let Some((end, modifier)) = context::next_word_on_line(haystack, end) else {
        return false;
    };
    let Some((end, possibility)) = context::next_word_on_line(haystack, end) else {
        return false;
    };
    if !resolver.has_possibility_nominal(&modifier, &possibility) {
        return false;
    }
    let Some((mut end, _)) =
        context::next_word_on_line(haystack, end).filter(|(_, predicate)| predicate == "있는")
    else {
        return false;
    };
    let limit = end.saturating_add(MAX_CONSUMPTION_BYTES);
    static PARTICLES: LazyLock<ParticleVerifier> = LazyLock::new(ParticleVerifier::default);
    let has_material = |word: &str, name: &str| {
        word.match_indices(name).any(|(start, _)| {
            (start == 0 || resolver.has_complete_nominal_surface(&word[..start]))
                && word.get(start + name.len()..).is_some_and(|particle| {
                    particle.is_empty() || PARTICLES.verify_exact(name, particle).is_some()
                })
        })
    };
    while let Some((next_end, noun)) = context::next_word_on_line(haystack, end) {
        if next_end > limit {
            break;
        }
        if WATER_TREATMENT_MATERIALS
            .iter()
            .any(|material| has_material(&noun, material))
            || (noun == "흡착"
                && context::next_word_on_line(haystack, next_end)
                    .is_some_and(|(at, head)| at <= limit && has_material(&head, "소재")))
        {
            return true;
        }
        if !resolver.has_complete_nominal_surface(&noun) && !resolver.has_whole_modifier(&noun) {
            break;
        }
        end = next_end;
    }
    false
}

pub(super) fn has_nominal_instead_of_deictic_contraction(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    if !matches!(
        branch.consumption,
        CandidateConsumption::PredicateContinuation {
            pos: PredicatePos::Verb | PredicatePos::Adjective,
            continuation: ContinuationState::AOrEo | ContinuationState::Terminal,
            ..
        } | CandidateConsumption::StructuralPredicateEnding {
            pos: PredicatePos::Verb | PredicatePos::Adjective,
            base_state: ContinuationState::AOrEo | ContinuationState::Terminal,
            ..
        }
    ) {
        return false;
    }
    let core = &candidate.verified.core;
    let nominal = match haystack.get(core.clone()) {
        Some(surface) if surface == "이래".as_bytes() || surface == "이래".as_bytes() => {
            "이래"
        }
        Some(surface) if surface == "고래".as_bytes() || surface == "고래".as_bytes() => {
            "고래"
        }
        _ => return false,
    };
    if !is_boundary_before(haystack, core.start)
        || !is_boundary_after(haystack, candidate.consumed.end)
        || !context::normalized_token(haystack, candidate.consumed.clone())
            .is_some_and(|whole| resolver.has_exact_noun_with_optional_particles(&whole))
    {
        return false;
    }
    context::previous_word_on_line(haystack, core.start).is_some_and(
        |(previous_start, previous)| {
            if nominal == "고래" {
                return resolver.has_adjective_adnominal_surface(&previous)
                    || resolver.has_nominal_genitive_surface(&previous)
                    || resolver.has_pronominal_genitive_surface(&previous);
            }
            // The bound noun 以來 requires an earlier time or event (KRDict 71135).
            resolver.has_adnominal_dependent_noun(&previous, nominal)
                || (previous.ends_with(['년', '월', '일', '기'])
                    && resolver.has_elapsed_measure(
                        &previous,
                        context::previous_word_on_line(haystack, previous_start)
                            .as_ref()
                            .map(|(_, count)| count.as_ref()),
                    ))
                || SINCE_HEADS.contains(&previous.as_ref())
        },
    )
}

pub(super) fn has_repeated_organization_title(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || (branch.anchor.as_ref() != "회장".as_bytes()
        && branch.anchor.as_ref() != "\u{1112}\u{116c}\u{110c}\u{1161}\u{11bc}".as_bytes())
        || is_boundary_before(haystack, candidate.verified.core.start)
        || !is_boundary_after(haystack, candidate.consumed.end)
    {
        return false;
    }
    let core = &candidate.verified.core;
    let Ok(whole) = bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    let Some(title) = context::normalized_token(haystack, whole.start..core.end) else {
        return false;
    };
    let Some(organization) = title.strip_suffix('장') else {
        return false;
    };
    if resolver.has_exact_nominal_surface(&title)
        || !resolver.has_complete_nominal_surface(organization)
    {
        return false;
    }
    // A repeated group name supplies the host for the title suffix -장 (KRDict 88954).
    context::previous_matching_word_on_line(haystack, whole.start, |_, word| {
        !(resolver.is_temporal_nominal(word)
            || (word.ends_with(['일', '월', '년'])
                && resolver.has_complete_attached_counted_unit(word)))
    })
    .is_some_and(|(_, subject)| {
        subject
            .strip_suffix(['은', '는', '이', '가'])
            .is_some_and(|name| {
                name.ends_with(organization)
                    && (resolver.has_subject_marked_nominal(&subject)
                        || resolver.has_topic_marked_nominal(&subject))
            })
    })
}

pub(super) fn has_former_office_determiner(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || (branch.anchor.as_ref() != "전".as_bytes() && branch.anchor.as_ref() != "전".as_bytes())
        || *core != candidate.consumed
        || !is_boundary_before(haystack, core.start)
        || !is_boundary_after(haystack, core.end)
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            let analysis = &atom.analyses[usize::from(origin.analysis_index)];
            analysis.coarse_pos == CoarsePos::Noun && analysis.lemma.as_ref() == "전"
        })
    {
        return false;
    }
    context::previous_word_on_line(haystack, core.start)
        .zip(context::next_word_on_line(haystack, core.end))
        .is_some_and(|((_, name), (_, title))| resolver.has_former_office_title(&name, &title))
}

pub(super) fn has_predicate_instead_of_inner_nominal(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || !haystack
        .get(core.end..)
        .is_some_and(|tail| tail.starts_with("네".as_bytes()) || tail.starts_with("네".as_bytes()))
        || !is_boundary_before(haystack, core.start)
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)].coarse_pos == CoarsePos::Noun
        })
    {
        return false;
    }
    let Ok(whole) = bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    if !is_sentence_end_after(haystack, whole.end) {
        return false;
    }
    let Some((host, word)) = context::normalized_token(haystack, core.clone())
        .zip(context::normalized_token(haystack, whole))
    else {
        return false;
    };
    if !matches!(word.strip_prefix(host.as_ref()), Some("네" | "네요"))
        || !resolver.has_exact_adjective_surface(&host)
        || resolver.has_exact_nominal_surface(&host)
        || !resolver.has_independent_final_adjective(&word)
    {
        return false;
    }
    context::previous_word_on_line(haystack, core.start).is_some_and(|(start, previous)| {
        let marks_subject = |word: &str| {
            resolver.has_subject_marked_nominal(word) || resolver.has_topic_marked_nominal(word)
        };
        marks_subject(&previous)
            || (resolver.has_exact_adverb_surface(&previous)
                && context::previous_word_on_line(haystack, start).is_some_and(|(_, modifier)| {
                    marks_subject(&modifier) || resolver.has_exact_adverb_surface(&modifier)
                }))
    })
}

pub(super) fn has_predicate_instead_of_inner_adverb(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)].coarse_pos == CoarsePos::Adverb
        })
        || is_boundary_after(haystack, core.end)
        || !is_boundary_before(haystack, core.start)
    {
        return false;
    }
    let Ok(whole) = bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    context::normalized_token(haystack, core.clone())
        .zip(context::normalized_token(haystack, whole))
        .is_some_and(|(prefix, word)| {
            word.strip_prefix(prefix.as_ref()).is_some_and(|suffix| {
                resolver.has_explicit_copular_nominal_head(&prefix, suffix)
                    || ConstraintResolver::has_independent_predicate_across_adverb(&prefix, &word)
            })
        })
}

pub(super) fn is_mental_occurrence_subject(noun: &str) -> bool {
    MENTAL_OCCURRENCE_SUBJECTS.contains(&noun)
}

fn is_occurrence_subject(noun: &str, resolver: &ConstraintResolver) -> bool {
    is_mental_occurrence_subject(noun)
        || OTHER_OCCURRENCE_SUBJECTS.contains(&noun)
        || resolver.has_nominal_role(noun, kfind_data::NominalRole::AudiblePhenomenon)
        || resolver.has_nominal_role(noun, kfind_data::NominalRole::BodySecretion)
}

pub(super) fn has_ha_inflection_instead_of_noun(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    let Some(surface) = haystack.get(core.clone()) else {
        return false;
    };
    let is_han = surface == "한".as_bytes() || surface == "한".as_bytes();
    let is_hande = ["한데", "한데", "한데", "한데"]
        .iter()
        .any(|form| surface == form.as_bytes());
    if !(is_han || is_hande)
        || *core != candidate.consumed
        || !matches!(
            branch.consumption,
            CandidateConsumption::NominalParticleChain { .. }
        )
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)].coarse_pos == CoarsePos::Noun
        })
    {
        return false;
    }
    let starts_token = is_boundary_before(haystack, core.start);
    let ends_token = is_boundary_after(haystack, core.end);
    if (starts_token && is_han && ends_token) || (!starts_token && (!is_han || !ends_token)) {
        return false;
    }
    let Ok(word) = bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    context::normalized_token(haystack, word).is_some_and(|word| {
        if starts_token {
            word == "한데"
                && context::previous_word_on_line(haystack, core.start)
                    .is_some_and(|(_, host)| resolver.has_affirmative_ha_contrast(&host))
        } else {
            word.strip_suffix('한').is_some_and(|host| {
                resolver.has_attested_han_derivation(host)
                    && !resolver.has_exact_nominal_surface(&word)
            })
        }
    })
}

pub(super) fn has_short_negation_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    let nominal = matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    );
    if !matches!(haystack.get(span.clone()), Some(surface)
        if surface == "안".as_bytes() || surface == "안".as_bytes())
        || candidate.verified.core != *span
        || candidate.verified.token != *span
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            let analysis = &atom.analyses[usize::from(origin.analysis_index)];
            if nominal {
                analysis.coarse_pos == CoarsePos::Noun
            } else {
                // 알다의 관형형 안은 뒤에 수식할 체언을 요구한다.
                // https://www.korean.go.kr/front/onlineQna/onlineQnaView.do?qna_seq=328569
                analysis.coarse_pos == CoarsePos::Verb
                    && analysis.lemma.as_ref() == "알다"
                    && origin
                        .rule_path
                        .iter()
                        .chain(&candidate.suffix_rules)
                        .any(|rule| rule.as_str() == "ending.past-adnominal")
            }
        })
    {
        return false;
    }
    let Some((next_end, next)) = context::next_word_on_line(haystack, span.end) else {
        return false;
    };
    if !nominal {
        let ends_sentence_with_predicate = |end, word: &str| {
            is_sentence_end_after(haystack, end)
                && (resolver.has_independent_final_predicate(word)
                    || resolver.has_complete_connective_path(word))
                && !resolver.has_exact_noun_with_optional_particles(word)
        };
        if ends_sentence_with_predicate(next_end, &next)
            || (resolver.has_complete_connective_path(&next)
                && !resolver.has_exact_noun_with_optional_particles(&next)
                && !resolver.has_predicate_adnominal_analysis(&next)
                && context::next_word_on_line(haystack, next_end)
                    .is_some_and(|(end, following)| ends_sentence_with_predicate(end, &following)))
        {
            return true;
        }
    }
    let Some((previous_start, previous)) = context::previous_word_on_line(haystack, span.start)
    else {
        return false;
    };
    if previous == "않으면" && ConstraintResolver::has_doeda_inflection(&next) {
        // In -지 않으면 안 되다, the conditional and the negative auxiliary
        // complete the obligation frame.
        return matches_negative_auxiliary_inflection(&previous, PredicatePos::AuxiliaryVerb)
            && context::previous_word_on_line(haystack, previous_start)
                .is_some_and(|(_, host)| resolver.has_negative_connective_host(&host));
    }
    if !ConstraintResolver::has_occurrence_inflection(&next) {
        return false;
    }
    let subject = if previous == "전혀" && resolver.has_exact_adverb_surface(&previous) {
        let Some((_, subject)) = context::previous_word_on_line(haystack, previous_start) else {
            return false;
        };
        subject
    } else {
        previous
    };
    // The marked subject fills the occurrence slot of 나다 (KRDict 62210).
    subject
        .strip_suffix(['이', '가', '도'])
        .is_some_and(|noun| {
            is_occurrence_subject(noun, resolver)
                && (resolver.has_subject_marked_nominal(&subject)
                    || (subject.ends_with('도') && resolver.has_nominal_focus_particle_tail("도")))
        })
}

pub(super) fn has_final_occurrence_nominalization(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || candidate.verified.core != *span
        || candidate.verified.token != *span
        || !matches!(haystack.get(span.clone()), Some(word)
            if word == "남".as_bytes() || word == "남".as_bytes())
    {
        return false;
    }
    let mut end = span.end;
    while let Some((next, blank)) = next_character_with_end(haystack, end)
        && next - span.end <= DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes
        && blank.is_whitespace()
        && !matches!(blank, '\r' | '\n')
    {
        end = next;
    }
    is_sentence_end_after(haystack, end)
        && resolver.has_exact_predicate_nominalization("남")
        && context::previous_word_on_line(haystack, span.start).is_some_and(|(_, subject)| {
            is_occurrence_subject(&subject, resolver)
                || (resolver.has_subject_marked_nominal(&subject)
                    && subject
                        .strip_suffix(['이', '가'])
                        .is_some_and(|noun| is_occurrence_subject(noun, resolver)))
        })
}

pub(super) fn has_completion_auxiliary_instead_of_pronoun(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || !matches!(haystack.get(core.clone()), Some(surface)
            if surface == "나".as_bytes() || surface == "나".as_bytes())
        || !is_boundary_before(haystack, core.start)
        || is_boundary_after(haystack, core.end)
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            let analysis = &atom.analyses[usize::from(origin.analysis_index)];
            analysis.coarse_pos == CoarsePos::Pronoun && analysis.lemma.as_ref() == "나"
        })
    {
        return false;
    }
    let Ok(whole) = bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    if context::next_word_on_line(haystack, whole.end).is_none() {
        return false;
    }
    context::previous_word_on_line(haystack, whole.start)
        .zip(context::normalized_token(haystack, whole))
        .is_some_and(|((_, host), auxiliary)| {
            resolver.has_completion_auxiliary_connective(&host, &auxiliary)
        })
}

pub(super) fn has_adnominal_instead_of_pronoun_topic(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    if !matches!(candidate.suffix_rules.as_slice(), [topic] if topic.as_str() == "particle.topic")
        || !matches!(
            branch.consumption,
            CandidateConsumption::NominalParticleChain { .. }
        )
        || !is_boundary_before(haystack, span.start)
        || !is_boundary_after(haystack, span.end)
        || !context::normalized_token(haystack, candidate.verified.core.clone())
            .is_some_and(|topic| resolver.has_exact_pronoun_surface(&topic))
    {
        return false;
    }
    let Some(adnominal) = context::normalized_token(haystack, span.clone())
        .filter(|word| resolver.has_predicate_adnominal_analysis(word))
    else {
        return false;
    };
    let Some((_, subject)) =
        context::previous_matching_word_on_line(haystack, span.start, |_, word| {
            !context::has_unmarked_adverbial_modifier(word, resolver)
        })
        .filter(|(_, word)| resolver.has_subject_marked_nominal(word))
    else {
        return false;
    };
    let limit = span
        .end
        .saturating_add(DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let mut after = span.end;
    let mut words = std::iter::from_fn(|| {
        let (end, word) = context::next_word_on_line(haystack, after)?;
        if end > limit {
            return None;
        }
        after = end;
        Some((end, word))
    })
    .peekable();
    loop {
        let Some((_, word)) = words.next() else {
            return false;
        };
        if resolver.has_object_marked_nominal(&word) {
            break;
        }
        if !(resolver.has_exact_nominal_surface(&word) || resolver.has_whole_determiner(&word))
            || resolver.has_nominal_oblique(&word)
            || resolver.has_subject_marked_nominal(&word)
            || resolver.has_topic_marked_nominal(&word)
        {
            return false;
        }
    }
    let occurrence_adnominal = subject
        .strip_suffix(['이', '가'])
        .is_some_and(|noun| is_occurrence_subject(noun, resolver))
        && ConstraintResolver::has_occurrence_inflection(&adnominal);
    let Some((end, predicate, nominalized)) = words.find_map(|(end, word)| {
        let nominalized = occurrence_adnominal && resolver.has_verb_nominalized_subject(&word);
        (nominalized
            || (!context::has_unmarked_adverbial_modifier(&word, resolver)
                && !resolver.has_nominal_oblique(&word)))
        .then_some((end, word, nominalized))
    }) else {
        return false;
    };
    if is_sentence_end_after(haystack, end) {
        return resolver.has_final_verb_after_object(&predicate);
    }
    if words.peek().is_some_and(|(end, next)| {
        is_sentence_end_after(haystack, *end)
            && resolver.has_progressive_auxiliary_frame(&predicate, next)
    }) {
        return true;
    }
    if words
        .peek()
        .is_some_and(|(_, next)| resolver.has_possibility_nominal(&predicate, next))
    {
        words.next();
        return words
            .find(|(_, word)| !context::has_unmarked_adverbial_modifier(word, resolver))
            .is_some_and(|(end, state)| {
                is_sentence_end_after(haystack, end)
                    && resolver.has_final_possibility_predicate(&state)
            });
    }

    // The object-taking predicate can itself be inside a clause used as the subject.
    if !occurrence_adnominal
        || !(nominalized
            || words.next().is_some_and(|(_, head)| {
                let nominative_or_focus = matches!(head.as_ref(), "게" | "건")
                    || head.strip_prefix("것").is_some_and(|tail| {
                        matches!(tail, "" | "이") || resolver.has_nominal_focus_particle_tail(tail)
                    });
                nominative_or_focus
                    && resolver.has_verb_adnominal_analysis(&predicate)
                    && resolver.has_exact_dependent_noun_surface("것")
            }))
    {
        return false;
    }

    let mut has_result_oblique = false;
    while let Some((end, matrix)) = words.next() {
        if is_sentence_end_after(haystack, end) {
            return resolver.has_final_predicate_in_subject_frame(&matrix)
                || resolver.has_explicit_copula_after_nominal(&matrix)
                || resolver.has_reduced_copula_after_nominal(&matrix);
        }
        if words.peek().is_some_and(|(end, auxiliary)| {
            is_sentence_end_after(haystack, *end)
                && (resolver.has_non_accusative_progressive_frame(&matrix, auxiliary)
                    || (has_result_oblique
                        && resolver.has_compound_progressive_frame(&matrix, auxiliary)))
        }) {
            return true;
        }
        if resolver.has_nominal_oblique(&matrix) {
            has_result_oblique |= matrix.ends_with('로');
            continue;
        }
        if context::has_unmarked_adverbial_modifier(&matrix, resolver) {
            continue;
        }
        return has_result_oblique
            && words.next().is_some_and(|(_, host)| {
                resolver.has_attested_compound_predicate_connective(&matrix, &host)
                    && words.next().is_some_and(|(end, auxiliary)| {
                        is_sentence_end_after(haystack, end)
                            && resolver.has_progressive_auxiliary_frame(&host, &auxiliary)
                    })
            });
    }
    false
}

pub(super) fn has_copular_topic_instead_of_adverbial(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    let is_adverbial = |rule: &RuleId| rule.as_str() == "ending.adverbial-ge";
    if !candidate.suffix_rules.last().map_or_else(
        || {
            !branch.origins.is_empty()
                && branch
                    .origins
                    .iter()
                    .all(|origin| origin.rule_path.last().is_some_and(is_adverbial))
        },
        is_adverbial,
    ) || !is_boundary_before(haystack, span.start)
        || is_boundary_after(haystack, span.end)
    {
        return false;
    }
    let Ok(token) = bounded_surrounding_token_span(haystack, span.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    if !context::normalized_token(haystack, span.end..token.end)
        .is_some_and(|tail| resolver.has_nominal_focus_particle_tail(&tail))
        || !context::normalized_token(haystack, span.clone())
            .is_some_and(|nominal| resolver.has_exact_nominal_surface(&nominal))
    {
        return false;
    }
    let limit = token
        .end
        .saturating_add(DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let mut after = token.end;
    while let Some((end, word)) = context::next_word_on_line(haystack, after) {
        if end > limit {
            break;
        }
        if resolver.has_explicit_copula_after_nominal(&word)
            || (is_sentence_end_after(haystack, end)
                && resolver.has_reduced_copula_after_nominal(&word))
        {
            return true;
        }
        if (!resolver.has_whole_determiner(&word)
            && !resolver.has_nominal_genitive_surface(&word)
            && !resolver.has_pronominal_genitive_surface(&word)
            && !(resolver.has_exact_nominal_surface(&word)
                && context::next_word_on_line(haystack, end)
                    .is_some_and(|(_, next)| resolver.has_nominal_genitive_surface(&next))))
            || resolver.has_predicate_adnominal_analysis(&word)
        {
            break;
        }
        after = end;
    }
    false
}

pub(super) fn has_nominal_head_after_alternating(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    if !haystack
        .get(span.clone())
        .is_some_and(|word| word.ends_with("락".as_bytes()) || word.ends_with("락".as_bytes()))
    {
        return false;
    }
    let Some(rule) = candidate.suffix_rules.last() else {
        return false;
    };
    let alternating = rule.as_str() == "ending.alternating-rak"
        || (rule.as_str() == "structural.ending-path"
            && matches!(
                branch.consumption,
                CandidateConsumption::StructuralPredicateEnding { .. }
            )
            && context::normalized_token(haystack, candidate.anchor.end..span.end)
                .is_some_and(|suffix| matches!(suffix.as_ref(), "락" | "으락")));
    alternating
        && is_boundary_before(haystack, span.start)
        && is_boundary_after(haystack, span.end)
        && context::normalized_token(haystack, span.clone())
            .is_some_and(|nominal| resolver.has_exact_nominal_surface(&nominal))
        && context::next_word_on_line(haystack, span.end)
            .is_some_and(|(_, next)| resolver.has_nominal_with_optional_particles(&next))
        && !context::previous_word(haystack, span.start)
            .is_some_and(|previous| resolver.has_object_marked_nominal(&previous))
}

pub(super) fn has_adverb_instead_of_genitive(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    resolver: &ConstraintResolver,
) -> bool {
    let [rule] = candidate.suffix_rules.as_slice() else {
        return false;
    };
    let span = &candidate.consumed;
    rule.as_str() == "particle.genitive"
        && is_boundary_before(haystack, span.start)
        && is_boundary_after(haystack, span.end)
        && context::normalized_token(haystack, span.clone())
            .is_some_and(|token| resolver.has_exact_adverb_surface(&token))
        && context::next_word_on_line(haystack, span.end).is_some_and(|(mut end, mut next)| {
            // A genitive phrase needs a nominal head (KRDict 30723).
            let intervening_adverb = !is_sentence_end_after(haystack, end)
                && resolver.has_exact_adverb_surface(&next)
                && !resolver.has_exact_nominal_surface(&next)
                && !resolver.has_exact_noun_with_optional_particles(&next);
            if intervening_adverb {
                let Some(predicate) = context::next_word_on_line(haystack, end) else {
                    return false;
                };
                (end, next) = predicate;
            }
            is_sentence_end_after(haystack, end)
                && (resolver.has_independent_final_predicate(&next)
                    || resolver.has_final_adjective_by_ending(&next)
                    || resolver.has_existential_final_predicate(&next)
                    || (intervening_adverb
                        && resolver.has_attached_auxiliary_final_predicate(
                            &next,
                            DEFAULT_LATTICE_NODE_LIMIT,
                        )))
                && !resolver.has_nominal_with_optional_particles(&next)
                && !resolver.has_explicit_copula_after_nominal(&next)
        })
}

pub(super) fn has_adverb_between_argument_and_predicate(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || candidate.consumed != *core
        || (is_boundary_before(haystack, core.start) && is_boundary_after(haystack, core.end))
    {
        return false;
    }
    let whole = surrounding_token_span(haystack, core.clone());
    if !context::normalized_token(haystack, whole.clone()).is_some_and(|word| {
        resolver.has_exact_adverb_surface(&word) && resolver.has_exact_nominal_surface(&word)
    }) {
        return false;
    }
    let Some((_, previous)) = context::previous_word_on_line(haystack, whole.start) else {
        return false;
    };
    let has_object = resolver.has_object_marked_nominal(&previous);
    let has_subject = resolver.has_subject_marked_nominal(&previous)
        && !branch.origins.is_empty()
        && branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)].coarse_pos == CoarsePos::Noun
        });
    if !has_object && !has_subject {
        return false;
    }
    if core.start == whole.start
        && context::normalized_token(haystack, core.end..whole.end)
            .is_some_and(|tail| resolver.has_nominal_derivation_tail(&tail))
        && context::normalized_token(haystack, core.clone())
            .is_some_and(|host| resolver.has_exact_nominal_surface(&host))
    {
        return false;
    }
    let Some((end, following)) = context::next_word_on_line(haystack, whole.end) else {
        return false;
    };
    let predicate = if resolver.has_exact_adverb_surface(&following)
        && !resolver.has_exact_nominal_surface(&following)
    {
        let Some((_, predicate)) = context::next_word_on_line(haystack, end) else {
            return false;
        };
        predicate
    } else {
        following
    };
    (has_object
        && (resolver.has_final_verb_after_object(&predicate)
            || resolver.has_accusative_verb_connective(&predicate)))
        || (has_subject
            && (resolver.has_independent_final_adjective(&predicate)
                || resolver.has_exact_predicate_ending_path(&predicate, PredicatePos::Adjective))
            && !resolver.has_exact_predicate_ending_path(&predicate, PredicatePos::Verb)
            && !resolver.has_accusative_verb_connective(&predicate)
            && !resolver.has_exact_nominal_surface(&predicate))
}

pub(super) fn has_degree_adverb_in_predicate_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || !haystack
        .get(core.end..)
        .is_some_and(|tail| tail.starts_with("의".as_bytes()) || tail.starts_with("의".as_bytes()))
        || !is_boundary_before(haystack, core.start)
    {
        return false;
    }
    let Ok(whole) = crate::boundary::bounded_surrounding_token_span(
        haystack,
        core.clone(),
        MAX_CONSUMPTION_BYTES,
    ) else {
        return false;
    };
    if context::normalized_token(haystack, core.end..whole.end).as_deref() != Some("의")
        || !context::normalized_token(haystack, whole.clone())
            .is_some_and(|token| resolver.has_exact_adverb_surface(&token))
        || !context::normalized_token(haystack, core.clone())
            .is_some_and(|core| resolver.has_exact_dependent_noun_surface(&core))
    {
        return false;
    }
    let Some((_, previous)) = context::previous_word_on_line(haystack, core.start) else {
        return false;
    };
    let clause_argument = resolver.has_subject_marked_nominal(&previous)
        || resolver.has_object_marked_nominal(&previous)
        || resolver.has_topic_marked_nominal(&previous)
        || resolver.has_nominal_oblique(&previous)
        || previous
            .strip_suffix(['은', '는'])
            .is_some_and(|host| resolver.has_nominal_oblique(host));
    let connective = |word: &str| {
        resolver.has_complete_connective_path(word)
            && !resolver.has_exact_nominal_surface(word)
            && !resolver.has_whole_modifier(word)
            && !resolver.has_explicit_copula_after_nominal(word)
    };
    let can_modify_dependent_noun = || {
        resolver.has_nominal_genitive_surface(&previous)
            || resolver.has_pronominal_genitive_surface(&previous)
            || resolver.has_whole_determiner(&previous)
            // 연결형과 겹치는 ETM 표지를 현대 관형 어미의 ㄴ·ㄹ 받침과 대조한다.
            || ((clause_argument
                || previous
                    .chars()
                    .next_back()
                    .and_then(decompose_syllable)
                    .is_some_and(|last| matches!(last.jongseong, JONG_NIEUN | JONG_RIEUL)))
                && resolver.has_predicate_adnominal_surface(&previous))
    };
    if !clause_argument && (!connective(&previous) || can_modify_dependent_noun()) {
        return false;
    }
    context::next_word_on_line(haystack, whole.end).is_some_and(|(next_end, next)| {
        if resolver.has_complete_attached_counted_unit(&next) {
            return true;
        }
        let following = context::next_word_on_line(haystack, next_end);
        if following
            .as_ref()
            .is_some_and(|(_, unit)| resolver.has_inflected_counted_unit(&next, unit))
        {
            return true;
        }
        if clause_argument && can_modify_dependent_noun() {
            return false;
        }
        if !resolver.has_nominal_with_optional_particles(&next)
            && resolver.has_predicate_adnominal_surface(&next)
        {
            return true;
        }
        connective(&next)
            || (!resolver.has_exact_nominal_surface(&next)
                && (context::has_negative_connective_frame(haystack, next_end, &next, resolver)
                    || following.is_some_and(|(noun_end, noun)| {
                        resolver.has_possibility_nominal(&next, &noun)
                            && context::next_word_on_line(haystack, noun_end).is_some_and(
                                |(_, state)| resolver.has_possibility_predicate(&state),
                            )
                    })))
    })
}

pub(super) fn has_competing_nominal_with_gu(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    candidate
        .suffix_rules
        .last()
        .is_some_and(|rule| rule.as_str() == "ending.connective-go")
        && *span == candidate.verified.token
        && haystack
            .get(span.clone())
            .is_some_and(|text| text.ends_with("구".as_bytes()) || text.ends_with("구".as_bytes()))
        && context::normalized_token(haystack, span.clone()).is_some_and(|token| {
            resolver.has_exact_nominal_surface(&token)
                && !context::previous_word(haystack, span.start).is_some_and(|previous| {
                    resolver.has_object_marked_nominal(&previous)
                        || (resolver.has_exact_adverb_surface(&previous)
                            && !resolver.has_exact_proper_name_surface(&token))
                })
        })
}

pub(super) fn has_nominal_interrogative_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    if let [.., ending, object] = candidate.suffix_rules.as_slice()
        && ending.as_str() == "ending.interrogative-nga"
        && object.as_str() == "particle.object"
        && matches!(
            branch.consumption,
            CandidateConsumption::PredicateContinuation {
                pos: kfind_morph::PredicatePos::Copula,
                ..
            }
        )
        && is_boundary_before(haystack, span.start)
        && is_boundary_after(haystack, span.end)
    {
        return context::normalized_token(haystack, span.clone())
            .is_some_and(|word| resolver.has_object_marked_nominal(&word));
    }
    let rule = candidate.suffix_rules.last().or_else(|| {
        let (first, rest) = branch.origins.split_first()?;
        let rule = first.rule_path.last()?;
        rest.iter()
            .all(|origin| origin.rule_path.last() == Some(rule))
            .then_some(rule)
    });
    let Some(rule) = rule.map(RuleId::as_str) else {
        return false;
    };
    let end = if rule == "ending.interrogative-nga" {
        span.end
    } else if ADNOMINAL_RULE_IDS.contains(&rule) {
        if !haystack.get(span.end..).is_some_and(|tail| {
            tail.starts_with("가".as_bytes()) || tail.starts_with("ᄀ".as_bytes())
        }) {
            return false;
        }
        let token = surrounding_token_span(haystack, span.clone());
        if !context::normalized_token(haystack, span.end..token.end)
            .is_some_and(|suffix| suffix == "가")
        {
            return false;
        }
        token.end
    } else {
        return false;
    };
    if !is_boundary_before(haystack, span.start)
        || !is_boundary_after(haystack, end)
        || !context::normalized_token(haystack, span.start..end)
            .is_some_and(|token| resolver.has_exact_nominal_surface(&token))
    {
        return false;
    }
    let Some((next_end, next)) = context::next_word_with_end(haystack, end) else {
        return false;
    };
    (context::previous_word(haystack, span.start)
        .is_some_and(|previous| resolver.has_nominal_genitive_surface(&previous))
        && resolver.has_complete_nominal_surface(&next))
        || context::next_word(haystack, next_end).is_some_and(|counter| {
            counter.strip_suffix(['을', '를']).is_some_and(|unit| {
                resolver.has_counted_unit_frame(&next, unit)
                    && resolver.has_object_marked_nominal(&counter)
            })
        })
}

pub(super) fn has_comparative_nominal_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    if !candidate.suffix_rules.is_empty()
        || !matches!(
            branch.consumption,
            CandidateConsumption::PredicateContinuation {
                continuation: kfind_morph::ContinuationState::AOrEo,
                ..
            }
        )
        || !is_boundary_before(haystack, span.start)
        || !is_boundary_after(haystack, span.end)
    {
        return false;
    }
    context::next_word(haystack, span.end)
        .is_some_and(|next| resolver.has_comparative_nominal_surface(&next))
        && context::normalized_token(haystack, span.clone())
            .is_some_and(|token| resolver.has_exact_nominal_surface(&token))
        && !context::previous_word(haystack, span.start).is_some_and(|previous| {
            resolver.has_nominal_oblique(&previous) || resolver.has_object_marked_nominal(&previous)
        })
}

pub(super) fn has_nama_proper_name_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let whole = &candidate.verified.token;
    let surface = &haystack[whole.clone()];
    if candidate.consumed.start != whole.start
        || !(surface.ends_with("나마".as_bytes()) || surface.ends_with("나마".as_bytes()))
        || !branch.origins.iter().any(|origin| {
            origin
                .rule_path
                .last()
                .is_some_and(|rule| rule.as_str() == "ending.concessive-nama")
        }) && !matches!(
            branch.consumption,
            CandidateConsumption::PredicateContinuation {
                continuation: kfind_morph::ContinuationState::AOrEo,
                ..
            }
        )
    {
        return false;
    }
    context::normalized_token(haystack, whole.clone())
        .is_some_and(|name| name.ends_with("나마") && resolver.has_exact_proper_name_surface(&name))
        && context::next_word(haystack, whole.end)
            .is_some_and(|head| resolver.has_nominal_with_optional_particles(&head))
        && !context::previous_word(haystack, whole.start)
            .is_some_and(|object| resolver.has_object_marked_nominal(&object))
}

pub(super) fn has_nominal_frame_for_volitional(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let anchor_rule = branch
        .origins
        .first()
        .and_then(|origin| origin.rule_path.last());
    let Some(rule) = candidate.suffix_rules.last().or(anchor_rule) else {
        return false;
    };
    if !matches!(
        rule.as_str(),
        "ending.volitional-mse" | "ending.nominalizer"
    ) {
        return false;
    }
    let consumed = &candidate.consumed;
    if !is_boundary_before(haystack, consumed.start) {
        return false;
    }
    let whole = if rule.as_str() == "ending.volitional-mse" {
        if !is_boundary_after(haystack, consumed.end) {
            return false;
        }
        consumed.clone()
    } else {
        // The same surface may also be reached by consuming only the nominalizer.
        if !haystack.get(consumed.end..).is_some_and(|suffix| {
            suffix.starts_with("세".as_bytes()) || suffix.starts_with("ᄉ".as_bytes())
        }) {
            return false;
        }
        let whole = surrounding_token_span(haystack, consumed.clone());
        if !haystack
            .get(consumed.end..whole.end)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .is_some_and(|suffix| suffix.nfc().eq("세".chars()))
        {
            return false;
        }
        whole
    };
    (candidate.suffix_rules.last().is_some()
        || branch
            .origins
            .iter()
            .all(|origin| origin.rule_path.last() == Some(rule)))
        && (context::next_word_on_line(haystack, whole.end)
            .is_some_and(|(_, next)| resolver.has_causal_nominal_surface(&next))
            || super::selection::has_content_topic(haystack, &whole, resolver)
            || context::previous_word(haystack, whole.start).is_some_and(|previous| {
                resolver.has_predicate_adnominal_surface(&previous)
                    || resolver.has_nominal_genitive_surface(&previous)
            }))
        && haystack
            .get(whole)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .is_some_and(|token| {
                resolver.has_exact_nominal_surface(&token.nfc().collect::<String>())
            })
}

pub(super) fn has_nonpredicate_report_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let end = candidate.consumed.end;
    let Some(tail) = end
        .checked_sub(3)
        .and_then(|start| haystack.get(start..end))
    else {
        return false;
    };
    if !["대", "래", "재", "냬", "ᅢ", "ᅤ"]
        .iter()
        .any(|ending| tail == ending.as_bytes())
    {
        return false;
    }
    let is_report = |rule: &RuleId| rule.as_str() == "ending.report-contraction";
    if !(candidate.suffix_rules.iter().any(is_report)
        || (!branch.origins.is_empty()
            && branch
                .origins
                .iter()
                .all(|origin| origin.rule_path.iter().any(is_report))))
        || !is_boundary_before(haystack, candidate.consumed.start)
        || !is_boundary_after(haystack, candidate.consumed.end)
    {
        return false;
    }
    let Some((next_end, next)) = context::next_word_with_end(haystack, candidate.consumed.end)
    else {
        return false;
    };
    let Some(token) = context::normalized_token(haystack, candidate.consumed.clone()) else {
        return false;
    };
    if resolver.has_exact_adverb_surface(&token) && resolver.has_independent_final_predicate(&next)
    {
        return true;
    }
    if !resolver.has_exact_nominal_surface(&token) {
        return false;
    }
    context::next_word(haystack, next_end).is_some_and(|following| {
        let unit = following
            .strip_suffix(['이', '가', '을', '를', '은', '는'])
            .unwrap_or(&following);
        resolver.has_counted_unit_frame(&next, unit)
            || (resolver.has_complete_nominal_surface(&next)
                && resolver.has_independent_final_predicate(&following))
    })
}
pub(super) fn has_bound_nominal_prefix(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || !is_boundary_before(haystack, core.start)
        || is_boundary_after(haystack, core.end)
    {
        return false;
    }
    context::normalized_token(haystack, core.clone()).is_some_and(|prefix| {
        (ConstraintResolver::has_attested_nominal_prefix(&prefix)
            || resolver.has_source_nominal_prefix(&prefix))
            && context::normalized_token(haystack, surrounding_token_span(haystack, core.clone()))
                .is_some_and(|text| {
                    resolver.has_bound_nominal_prefix(&prefix, &text)
                        || resolver.has_aligned_nominal_prefix(&prefix, &text)
                })
    })
}

pub(super) fn has_bound_nominal_suffix(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) {
        return false;
    }
    let separated = is_boundary_before(haystack, core.start);
    if separated
        && !haystack
            .get(core.clone())
            .is_some_and(|bytes| bytes == "해".as_bytes() || bytes == "해".as_bytes())
    {
        return false;
    }
    let Some(suffix) = context::normalized_token(haystack, core.clone()) else {
        return false;
    };
    if !resolver.has_source_nominal_suffix(&suffix) {
        return false;
    }
    let Ok(whole) = bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    if separated {
        return context::previous_word_on_line(haystack, core.start)
            .zip(context::normalized_token(haystack, whole))
            .is_some_and(|((_, prefix), token)| {
                let start = prefix.len() + 1;
                let text = format!("{prefix} {token}");
                resolver.has_aligned_nominal_suffix(start..start + suffix.len(), &text)
            });
    }
    context::normalized_token(haystack, whole.start..core.start)
        .zip(context::normalized_token(haystack, whole))
        .is_some_and(|(prefix, token)| {
            let suffix_span = prefix.len()..prefix.len() + suffix.len();
            if resolver.has_aligned_nominal_suffix(suffix_span.clone(), &token) {
                return true;
            }
            let number_end = prefix.bytes().take_while(u8::is_ascii_digit).count();
            number_end != 0
                && resolver
                    .has_standalone_counted_unit(&prefix[..number_end], &prefix[number_end..])
                && resolver.has_aligned_nominal_suffix(
                    suffix_span.start - number_end..suffix_span.end - number_end,
                    &token[number_end..],
                )
        })
}

pub(super) fn has_competing_whole_nominal(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || (is_boundary_before(haystack, core.start) && is_boundary_after(haystack, core.end))
    {
        return false;
    }
    let Ok(whole) = bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    if has_water_treatment_noun(haystack, core, &whole, resolver) {
        return true;
    }
    if core.start == whole.start
        && haystack.get(core.clone()).is_some_and(|bytes| {
            bytes.starts_with("탈".as_bytes()) || bytes.starts_with("탈".as_bytes())
        })
        && context::normalized_token(haystack, core.clone())
            .zip(context::normalized_token(haystack, core.end..whole.end))
            .is_some_and(|(core, tail)| {
                core.strip_prefix('탈')
                    .is_some_and(|name| is_departure_doctrine(name, &tail))
            })
    {
        return true;
    }
    let annotated = crate::morph::parenthesized_hanja(haystack, whole.end);
    let next = context::next_word_on_line(haystack, whole.end);
    let predicate = next.as_ref().filter(|(_, word)| word.starts_with("설치"));
    let leading_prefix = core.start == whole.start && core.end < whole.end;
    if annotated.is_none() && predicate.is_none() && !(leading_prefix && next.is_some()) {
        return false;
    }
    context::normalized_token(haystack, whole.clone()).is_some_and(|word| {
        if leading_prefix
            && next
                .as_ref()
                .is_some_and(|(_, name)| resolver.has_aligned_spaced_proper_name(&word, name))
        {
            return true;
        }
        if annotated.is_none() && predicate.is_none() {
            return false;
        }
        context::normalized_token(haystack, whole.start..core.start)
            .zip(context::normalized_token(haystack, core.clone()))
            .is_some_and(|(before, surface)| {
                let start = before.len();
                let end = start + surface.len();
                annotated.is_some_and(|(annotation, _)| {
                    resolver.has_annotated_nominal_without_component(start..end, &word, annotation)
                }) || predicate.is_some_and(|(_, predicate)| {
                    resolver.has_incompatible_person_component(start..end, &word, predicate)
                })
            })
    })
}

pub(super) fn has_fused_nominal_in_question(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || *core != candidate.consumed
        || !haystack.get(core.end..).is_some_and(|tail| {
            tail.starts_with("까".as_bytes()) || tail.starts_with("까".as_bytes())
        })
        || !is_boundary_before(haystack, core.start)
    {
        return false;
    }
    let Ok(whole) = bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    if !matches!(
        context::normalized_token(haystack, core.end..whole.end).as_deref(),
        Some("까" | "까요")
    ) {
        return false;
    }
    context::normalized_token(haystack, core.clone()).is_some_and(|prefix| {
        prefix
            .chars()
            .next_back()
            .is_some_and(kfind_morph::hangul::has_rieul_final)
            && !resolver.has_exact_nominal_surface(&prefix)
            && resolver.has_exact_lost_span_copula_adnominal_path(&prefix)
    })
}
