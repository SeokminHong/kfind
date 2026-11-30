use std::sync::LazyLock;

use kfind_morph::{
    CoarsePos, ConstraintResolver, ParticleVerifier, verify_copula_surface_after_nominal,
};
use kfind_query::{AtomPlan, CandidateConsumption, CandidateProgram};

use crate::boundary::{
    bounded_surrounding_token_span, is_boundary_after, is_boundary_before, surrounding_token_span,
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
