use std::sync::LazyLock;

use kfind_morph::{ConstraintResolver, ParticleVerifier, verify_copula_surface_after_nominal};
use kfind_query::{CandidateConsumption, CandidateProgram};

use crate::boundary::{bounded_surrounding_token_span, is_boundary_after, is_boundary_before};

use super::{
    CompetitionAssessment, CompetitionViolation, ExecutedCandidate, LocalConstraint,
    MAX_CONSUMPTION_BYTES, context,
};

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
    let has_affix = if starts_token {
        ConstraintResolver::has_attested_nominal_prefix(&surface)
            || resolver.has_source_nominal_prefix(&surface)
    } else {
        resolver.has_source_nominal_suffix(&surface)
    };
    if !has_affix {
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
        let number_end = prefix.bytes().take_while(u8::is_ascii_digit).count();
        if !(resolver.has_aligned_nominal_suffix(suffix.clone(), &word)
            || (number_end != 0
                && resolver
                    .has_standalone_counted_unit(&prefix[..number_end], &prefix[number_end..])
                && resolver.has_aligned_nominal_suffix(
                    suffix.start - number_end..suffix.end - number_end,
                    &word[number_end..],
                )))
        {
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
