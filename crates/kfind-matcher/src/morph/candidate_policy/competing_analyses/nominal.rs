use std::sync::LazyLock;

use kfind_morph::{
    CoarsePos, ConstraintResolver, ParticleVerifier, PredicatePos, RuleId,
    matches_negative_auxiliary_inflection, verify_copula_surface_after_nominal,
};
use kfind_query::{AtomPlan, CandidateConsumption, CandidateProgram};

use crate::{
    DEFAULT_ANALYSIS_WINDOW_LIMITS,
    boundary::{
        bounded_surrounding_token_span, is_boundary_after, is_boundary_before,
        is_sentence_end_after, surrounding_token_span,
    },
};

use super::{ExecutedCandidate, MAX_CONSUMPTION_BYTES, context};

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
                analysis.coarse_pos == CoarsePos::Verb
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
    let Some((_, next)) = context::next_word_on_line(haystack, span.end) else {
        return false;
    };
    let Some((previous_start, previous)) = context::previous_word_on_line(haystack, span.start)
    else {
        return false;
    };
    if resolver.has_prohibitive_negation_frame(&previous, &next) {
        return true;
    }
    if previous == "않으면" && ConstraintResolver::has_doeda_inflection(&next) {
        // In -지 않으면 안 되다, the conditional and the negative auxiliary
        // complete the obligation frame.
        return matches_negative_auxiliary_inflection(&previous, PredicatePos::AuxiliaryVerb)
            && context::previous_word_on_line(haystack, previous_start)
                .is_some_and(|(_, host)| resolver.has_negative_connective_host(&host));
    }
    false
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
    let leading_prefix = core.start == whole.start && core.end < whole.end;
    if annotated.is_none() && !(leading_prefix && next.is_some()) {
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
        if annotated.is_none() {
            return false;
        }
        context::normalized_token(haystack, whole.start..core.start)
            .zip(context::normalized_token(haystack, core.clone()))
            .is_some_and(|(before, surface)| {
                let start = before.len();
                let end = start + surface.len();
                annotated.is_some_and(|(annotation, _)| {
                    resolver.has_annotated_nominal_without_component(start..end, &word, annotation)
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
