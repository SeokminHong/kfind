use std::ops::Range;

use kfind_morph::{ConstraintResolver, DEFAULT_LATTICE_NODE_LIMIT};
use kfind_query::{AtomPlan, CandidateConsumption, CandidateProgram};

use crate::boundary::{
    bounded_surrounding_token_span, is_boundary_after, is_boundary_before, next_character_with_end,
    surrounding_token_span,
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
    resolver: &ConstraintResolver,
) -> CompetitionAssessment {
    let end = candidate.consumed.end;
    if !is_boundary_after(haystack, end)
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
        && is_boundary_after(haystack, end)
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
        if resolver.conflicts_with_declared_nominal_predicate_tail(
            &word,
            core.clone(),
            source_positions,
            DEFAULT_LATTICE_NODE_LIMIT,
        ) {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::DeclaredCompoundPredicatePos,
                analysis: candidate.consumed.clone(),
                evidence: token.start..candidate.verified.core.end,
            });
        }
        if resolver.predicate_crosses_unfusible_connective(
            &word,
            core,
            source_positions,
            DEFAULT_LATTICE_NODE_LIMIT,
        ) {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::UnlicensedFusedConnective,
                analysis: candidate.consumed.clone(),
                evidence: token,
            });
        }
    }
    modifier::observe_nominal_head(haystack, candidate, branch, resolver)
}

pub(super) fn rejects_other_boundary(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    nominal::has_bound_nominal_prefix(haystack, candidate, branch, resolver)
        || nominal::has_bound_nominal_suffix(haystack, candidate, branch, resolver)
        || nominal::has_competing_whole_nominal(haystack, candidate, branch, resolver)
        || nominal::has_fused_nominal_in_question(haystack, candidate, branch, resolver)
        || nominal::has_predicate_instead_of_inner_adverb(
            haystack, candidate, branch, atom, resolver,
        )
        || has_derived_doeda_instead_of_independent_verb(
            haystack, candidate, branch, atom, resolver,
        )
        || has_competing_derived_predicate(haystack, candidate, branch, resolver)
}

fn has_derived_doeda_instead_of_independent_verb(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if is_boundary_before(haystack, core.start)
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)]
                .lemma
                .as_ref()
                == "되다"
        })
    {
        return false;
    }
    let Ok(whole) =
        bounded_surrounding_token_span(haystack, candidate.consumed.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    let end = candidate.consumed.end;
    let Some(prefix) = context::normalized_token(haystack, whole.start..core.start) else {
        return false;
    };
    let Some(stem) = context::normalized_token(haystack, core.clone()) else {
        return false;
    };
    let anchor = prefix.len()..prefix.len() + stem.len();
    context::normalized_token(haystack, whole.clone())
        .is_some_and(|word| resolver.has_conflicting_doeda_suffix(&word, anchor.clone()))
        || (end < whole.end
            && context::normalized_token(haystack, whole.start..end).is_some_and(|word| {
                resolver.has_conflicting_doeda_suffix(&word, anchor)
                    && resolver.has_complete_connective_path(&word)
            })
            && context::normalized_token(haystack, end..whole.end)
                .is_some_and(|next| resolver.has_topic_marked_nominal(&next)))
}

fn has_competing_derived_predicate(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if !is_boundary_before(haystack, core.start)
        || is_boundary_after(haystack, candidate.consumed.end)
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            origin.rule_path.last().is_some_and(|rule| {
                matches!(
                    rule.as_str(),
                    "ending.aoeo"
                        | "ending.connective-ji"
                        | "ending.connective-go"
                        | "ending.nominalizer-gi"
                        | "ending.conditional"
                )
            })
        })
    {
        return false;
    }
    let whole = surrounding_token_span(haystack, core.clone());
    context::normalized_token(haystack, whole).is_some_and(|token| {
        context::normalized_token(haystack, core.clone())
            .is_some_and(|prefix| resolver.has_derived_ha_predicate_crossing(&token, prefix.len()))
    })
}
