use kfind_morph::{ConstraintResolver, verify_copula_surface_after_nominal};
use kfind_query::{CandidateConsumption, CandidateProgram};

use crate::boundary::{
    bounded_surrounding_token_span, is_boundary_after, is_boundary_before, is_sentence_end_after,
    next_character_with_end,
};

use super::{ExecutedCandidate, MAX_CONSUMPTION_BYTES, context};

const COUNT_TOTAL_COMPONENTS: &[(&str, &str)] =
    include!("../../../../../../data/rules/nikl-count-total-components.rs");

pub(in crate::morph::candidate_policy) fn has_count_total_component(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if *core != candidate.consumed
        || !matches!(
            branch.consumption,
            CandidateConsumption::NominalParticleChain { .. }
        )
        || !is_boundary_before(haystack, core.start)
        || is_boundary_after(haystack, core.end)
    {
        return false;
    }
    let Some(unit) = context::normalized_token(haystack, core.clone()) else {
        return false;
    };
    let Some((_, total)) = COUNT_TOTAL_COMPONENTS
        .iter()
        .find(|(counter, _)| *counter == unit)
    else {
        return false;
    };
    let Ok(whole) = bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    if !context::normalized_token(haystack, whole.clone()).is_some_and(|word| {
        word.strip_prefix(total)
            .is_some_and(|tail| matches!(tail, "는" | "가"))
    }) {
        return false;
    }
    let Some((end, first)) = context::next_word_on_line(haystack, whole.end) else {
        return false;
    };
    let has_count = |count: &str, tail: &str, end| {
        (resolver.has_standalone_counted_unit(count, &unit)
            || (ConstraintResolver::is_mixed_cardinal(count) && resolver.has_exact_counter(&unit)))
            && if tail.is_empty() {
                is_sentence_end_after(haystack, end)
                    || next_character_with_end(haystack, end)
                        .is_some_and(|(_, next)| matches!(next, '(' | '（'))
            } else {
                unit.chars()
                    .next_back()
                    .is_some_and(|last| verify_copula_surface_after_nominal(last, tail))
            }
    };
    first
        .split_once(unit.as_ref())
        .is_some_and(|(count, tail)| has_count(count, tail, end))
        || context::next_word_on_line(haystack, end).is_some_and(|(unit_end, second)| {
            second
                .strip_prefix(unit.as_ref())
                .is_some_and(|tail| has_count(&first, tail, unit_end))
        })
}
