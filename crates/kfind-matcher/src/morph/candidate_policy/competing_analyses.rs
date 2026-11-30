use std::ops::Range;

use kfind_morph::{ConstraintResolver, DEFAULT_LATTICE_NODE_LIMIT};
use kfind_query::{AtomPlan, CandidateConsumption, CandidateProgram};

use crate::boundary::{
    bounded_surrounding_token_span, is_boundary_after, is_boundary_before, next_character_with_end,
};

use super::super::{ADNOMINAL_RULE_IDS, ExecutedCandidate, MAX_CONSUMPTION_BYTES, context};

mod count_total;
mod modifier;
mod nominal;

pub(super) use count_total::has_count_total_component;
pub(super) use nominal::has_departure_doctrine_name;

#[derive(Debug, PartialEq, Eq)]
enum LocalConstraint {
    TerminalEndingBoundary,
    DeclaredCompoundPredicatePos,
    UnlicensedFusedConnective,
    NominalPrefixRole,
    NominalSuffixRole,
    AnnotatedNominalSegmentation,
    BoundPredicateSuffix,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum CompetitionAssessment {
    Supported {
        head: Range<usize>,
    },
    Ambiguous {
        head: Range<usize>,
        rival: Range<usize>,
    },
    Unresolved,
    Violated(CompetitionViolation),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct CompetitionViolation {
    constraint: LocalConstraint,
    analysis: Range<usize>,
    evidence: Range<usize>,
}

pub(super) fn assess(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> CompetitionAssessment {
    let end = candidate.consumed.end;
    let ends_token = is_boundary_after(haystack, end);
    if !ends_token
        && match candidate.suffix_rules.last() {
            Some(rule) => matches!(
                rule.as_str(),
                "ending.prospective-final" | "ending.humble-wa"
            ),
            None => {
                !branch.origins.is_empty()
                    && branch.origins.iter().all(|origin| {
                        origin
                            .rule_path
                            .last()
                            .is_some_and(|rule| rule.as_str() == "ending.humble-wa")
                    })
            }
        }
        && let Some((next_end, _)) = next_character_with_end(haystack, end)
    {
        return CompetitionAssessment::Violated(CompetitionViolation {
            constraint: LocalConstraint::TerminalEndingBoundary,
            analysis: candidate.consumed.clone(),
            evidence: end..next_end,
        });
    }
    if let CandidateConsumption::PredicateContinuation {
        source_positions, ..
    }
    | CandidateConsumption::StructuralPredicateEnding {
        source_positions, ..
    } = branch.consumption
        && candidate.consumed.start == candidate.verified.core.start
        && candidate.verified.core.end < end
        && !is_boundary_before(haystack, candidate.verified.core.start)
        && (ends_token || is_independent_doeda(branch, atom))
        && let Ok(token) = bounded_surrounding_token_span(
            haystack,
            candidate.consumed.clone(),
            MAX_CONSUMPTION_BYTES,
        )
        && let Some(prefix) =
            context::normalized_token(haystack, token.start..candidate.verified.core.start)
        && let Some(stem) =
            context::normalized_token(haystack, token.start..candidate.verified.core.end)
        && let Some(word) = context::normalized_token(haystack, token.clone())
    {
        let core = prefix.len()..stem.len();
        if is_independent_doeda(branch, atom)
            && resolver.has_conflicting_doeda_suffix(&word, core.clone())
        {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::BoundPredicateSuffix,
                analysis: candidate.verified.core.clone(),
                evidence: token,
            });
        }
        if ends_token
            && resolver.conflicts_with_declared_nominal_predicate_tail(
                &word,
                core.clone(),
                source_positions,
                DEFAULT_LATTICE_NODE_LIMIT,
            )
        {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::DeclaredCompoundPredicatePos,
                analysis: candidate.consumed.clone(),
                evidence: token.start..candidate.verified.core.end,
            });
        }
        if ends_token
            && resolver.predicate_crosses_unfusible_connective(
                &word,
                core,
                source_positions,
                DEFAULT_LATTICE_NODE_LIMIT,
            )
        {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::UnlicensedFusedConnective,
                analysis: candidate.consumed.clone(),
                evidence: token,
            });
        }
    }
    nominal::assess_nominal_annotation(haystack, candidate, branch, resolver)
        .or_else(|| nominal::assess_bound_affix(haystack, candidate, branch, resolver))
        .unwrap_or_else(|| modifier::observe_nominal_head(haystack, candidate, branch, resolver))
}

fn is_independent_doeda(branch: &CandidateProgram, atom: &AtomPlan) -> bool {
    !branch.origins.is_empty()
        && branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)]
                .lemma
                .as_ref()
                == "되다"
        })
}
