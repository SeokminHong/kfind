use kfind_morph::{ConstraintResolver, ParticleVerifier, PredicatePos};
use kfind_query::{CandidateConsumption, CandidateProgram};

use crate::boundary::{bounded_surrounding_token_span, is_boundary_after, is_boundary_before};
use crate::morph::candidate_execution::has_negative_auxiliary;

use super::{
    CompetitionAssessment, CompetitionViolation, ExecutedCandidate, LocalConstraint,
    MAX_CONSUMPTION_BYTES, context,
};

pub(super) fn assess_negative_connective(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
    particles: &ParticleVerifier,
) -> Option<CompetitionAssessment> {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || !matches!(
        std::str::from_utf8(&branch.anchor),
        Ok("지" | "지" | "치" | "치")
    ) || is_boundary_before(haystack, core.start)
    {
        return None;
    }
    let token =
        bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES).ok()?;
    let (_, auxiliary) = context::next_word_on_line(haystack, token.end)?;
    if ![PredicatePos::Verb, PredicatePos::Adjective]
        .into_iter()
        .any(|pos| has_negative_auxiliary(&auxiliary, pos, Some(resolver)))
    {
        return None;
    }
    let word = context::normalized_token(haystack, token.clone())?;
    let prefix = context::normalized_token(haystack, token.start..core.start)?;
    let marker = prefix.len()..prefix.len() + '지'.len_utf8();
    (resolver.has_open_negative_connective_at(&word, marker.clone(), particles)
        && !resolver.has_attested_nominal_with_verified_particles(&word)
        && !resolver.has_declared_nominal_component_at(marker, &word))
    .then(|| {
        CompetitionAssessment::Violated(CompetitionViolation {
            constraint: LocalConstraint::NominalInsideNegativeConnective,
            analysis: core.clone(),
            evidence: token,
        })
    })
}

pub(super) fn assess_speculative_auxiliary_host(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> Option<CompetitionAssessment> {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || candidate.consumed != *core
        || !(branch.anchor.ends_with("가".as_bytes()) || branch.anchor.ends_with("가".as_bytes()))
        || !is_boundary_before(haystack, core.start)
        || !is_boundary_after(haystack, core.end)
    {
        return None;
    }
    let (end, auxiliary) = context::next_word_on_line(haystack, core.end)?;
    if !ConstraintResolver::has_sipda_inflection(&auxiliary) {
        return None;
    }
    let word = context::normalized_token(haystack, core.clone())?;
    resolver.has_nga_interrogative(&word).then(|| {
        CompetitionAssessment::Violated(CompetitionViolation {
            constraint: LocalConstraint::NominalWithoutSpeculativeAuxiliaryHost,
            analysis: core.clone(),
            evidence: core.end..end,
        })
    })
}

pub(super) fn assess_bound_affix(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> Option<CompetitionAssessment> {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) {
        return None;
    }
    let starts_token = is_boundary_before(haystack, core.start);
    if starts_token && is_boundary_after(haystack, core.end) {
        return None;
    }
    let surface = context::normalized_token(haystack, core.clone())?;
    let quantity_approximation =
        !starts_token && ConstraintResolver::is_quantity_approximation_suffix(&surface);
    let has_affix = if starts_token {
        ConstraintResolver::has_attested_nominal_prefix(&surface)
            || resolver.has_source_nominal_prefix(&surface)
    } else {
        resolver.has_source_nominal_suffix(&surface)
    };
    if !has_affix && !quantity_approximation {
        return None;
    }
    let token =
        bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES).ok()?;
    let word = context::normalized_token(haystack, token.clone())?;
    let constraint = if starts_token {
        if token.start != core.start
            || !(resolver.has_bound_nominal_prefix(&surface, &word)
                || resolver.has_aligned_nominal_prefix(&surface, &word))
        {
            return None;
        }
        if candidate.consumed == token
            || resolver.has_declared_nominal_component_at(0..surface.len(), &word)
        {
            return Some(CompetitionAssessment::Ambiguous {
                head: core.clone(),
                rival: token,
            });
        }
        LocalConstraint::NominalPrefixRole
    } else {
        let prefix = context::normalized_token(haystack, token.start..core.start)?;
        let suffix = prefix.len()..prefix.len() + surface.len();
        let counted_approximation = quantity_approximation
            && word.get(suffix.start..).is_some_and(|tail| {
                resolver.has_counted_quantity_approximation(
                    &prefix,
                    tail,
                    context::previous_word_on_line(haystack, token.start)
                        .as_ref()
                        .map(|(_, count)| count.as_ref()),
                )
            })
            && !resolver.has_declared_nominal_component_at(suffix.clone(), &word);
        let number_end = prefix.bytes().take_while(u8::is_ascii_digit).count();
        let aligned_suffix = has_affix
            && (resolver.has_aligned_nominal_suffix(suffix.clone(), &word)
                || (number_end != 0
                    && resolver.has_standalone_counted_unit(
                        &prefix[..number_end],
                        &prefix[number_end..],
                    )
                    && resolver.has_aligned_nominal_suffix(
                        suffix.start - number_end..suffix.end - number_end,
                        &word[number_end..],
                    )));
        if !counted_approximation && !aligned_suffix {
            return None;
        }
        LocalConstraint::NominalSuffixRole
    };
    Some(CompetitionAssessment::Violated(CompetitionViolation {
        constraint,
        analysis: core.clone(),
        evidence: token,
    }))
}

pub(super) fn assess_nominal_annotation(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> Option<CompetitionAssessment> {
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || (is_boundary_before(haystack, core.start) && is_boundary_after(haystack, core.end))
    {
        return None;
    }
    let token =
        bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES).ok()?;
    let (annotation, _) = crate::morph::parenthesized_hanja(haystack, token.end)?;
    let annotation_end = token.end + annotation.len() + "()".len();
    let word = context::normalized_token(haystack, token.clone())?;
    let before = context::normalized_token(haystack, token.start..core.start)?;
    let surface = context::normalized_token(haystack, core.clone())?;
    resolver
        .has_annotated_nominal_without_component(
            before.len()..before.len() + surface.len(),
            &word,
            annotation,
        )
        .then(|| {
            CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::AnnotatedNominalSegmentation,
                analysis: core.clone(),
                evidence: token.start..annotation_end,
            })
        })
}
