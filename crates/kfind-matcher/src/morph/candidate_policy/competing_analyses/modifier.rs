use std::ops::Range;

use kfind_morph::{
    ConstraintResolver, DEFAULT_LATTICE_NODE_LIMIT, PredicatePos, has_final, has_rieul_final,
    is_syntax_line_break,
};
use kfind_query::{CandidateConsumption, CandidateProgram};

use crate::boundary::{is_boundary_after, is_boundary_before, next_character_with_end};

use super::super::punctuated_particle::enclosing_direct_quote;
use super::{
    ADNOMINAL_RULE_IDS, CompetitionAssessment, CompetitionViolation, ExecutedCandidate,
    LocalConstraint, context,
};

#[inline(never)]
pub(super) fn directive_after_stranded_adnominal(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> Option<CompetitionViolation> {
    let span = &candidate.consumed;
    if candidate.verified.token != *span {
        return None;
    }
    match branch.consumption {
        CandidateConsumption::PredicateContinuation { pos, .. }
        | CandidateConsumption::StructuralPredicateEnding { pos, .. }
            if pos != PredicatePos::Copula => {}
        _ => return None,
    }
    let quote_rule = |rule: &kfind_morph::RuleId| rule.as_str() == "ending.directive-quotative";
    let suffix = context::normalized_token(haystack, candidate.verified.core.end..span.end)?;
    let overt_eu = suffix == "으라고";
    if !(overt_eu || suffix == "라고") {
        return None;
    }
    if !candidate.uses_ending(branch, quote_rule) {
        if !matches!(
            branch.consumption,
            CandidateConsumption::StructuralPredicateEnding { .. }
        ) {
            return None;
        }
        // A dictionary ending path records a generic EC. Check the directive allomorph
        // against the verified stem, using the same attachment as the generated ending.
        let stem = context::normalized_token(haystack, candidate.verified.core.clone())?;
        let last = stem.chars().next_back()?;
        if overt_eu != (has_final(last) && !has_rieul_final(last)) {
            return None;
        }
    }
    let (start, previous) = context::previous_word_on_line(haystack, span.start)?;
    if !previous.ends_with('을')
        || std::str::from_utf8(&haystack[start..span.start])
            .ok()?
            .contains(is_syntax_line_break)
    {
        return None;
    }
    if !resolver.has_required_separate_adnominal_ending(&previous, DEFAULT_LATTICE_NODE_LIMIT) {
        return None;
    }
    let evidence = report_clause_extent(haystack, start, span.end, resolver)?;
    Some(CompetitionViolation {
        constraint: LocalConstraint::AdnominalClauseAttachment,
        analysis: span.clone(),
        evidence,
    })
}

fn report_clause_extent(
    haystack: &[u8],
    start: usize,
    mut previous_end: usize,
    resolver: &ConstraintResolver,
) -> Option<Range<usize>> {
    loop {
        let (end, word) = context::next_word_on_line(haystack, previous_end)?;
        if end - start > crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes
            || std::str::from_utf8(&haystack[previous_end..end])
                .ok()?
                .contains(is_syntax_line_break)
        {
            return None;
        }
        let clause = start..end;
        let closed = match next_character_with_end(haystack, end) {
            None if end == haystack.len() => Some(clause),
            Some((_, '.' | '?' | '!' | '。' | '？' | '！')) => Some(clause),
            Some((close_end, close)) => enclosing_direct_quote(haystack, clause, close_end, close),
            None => None,
        };
        if let Some(closed) = closed {
            return resolver
                .has_final_predicate_without_nominal_head(&word)
                .then_some(closed);
        }
        if !resolver.is_adverb_without_nominal_or_clause_path(&word) {
            return None;
        }
        previous_end = end;
    }
}

pub(super) fn observe_nominal_head(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> CompetitionAssessment {
    let span = &candidate.consumed;
    let genitive = matches!(candidate.suffix_rules.as_slice(), [rule]
        if rule.as_str() == "particle.genitive");
    let adnominal = candidate.verified.core == *span
        && candidate.verified.token == *span
        && !branch.origins.is_empty()
        && branch.origins.iter().all(|origin| {
            candidate
                .suffix_rules
                .last()
                .or_else(|| origin.rule_path.last())
                .is_some_and(|rule| ADNOMINAL_RULE_IDS.contains(&rule.as_str()))
        });
    if !(genitive || adnominal)
        || !is_boundary_before(haystack, span.start)
        || !is_boundary_after(haystack, span.end)
        || !context::normalized_token(haystack, span.clone())
            .is_some_and(|word| resolver.has_exact_adverb_surface(&word))
    {
        return CompetitionAssessment::Unresolved;
    }
    let Some((end, word)) = context::next_word_on_line(haystack, span.end) else {
        return CompetitionAssessment::Unresolved;
    };
    let nominal_head = resolver.has_attested_nominal_with_verified_particles(&word)
        || resolver.has_explicit_copula_after_nominal(&word);
    let auxiliary_head = adnominal && resolver.has_adnominal_auxiliary_tail(&word, true, true);
    if !nominal_head && !auxiliary_head {
        return CompetitionAssessment::Unresolved;
    }
    let head = crate::boundary::surrounding_token_span(haystack, end..end);
    if nominal_head
        && let Some((end, following)) = context::next_word_on_line(haystack, end)
        && resolver.has_independent_final_predicate(&following)
    {
        CompetitionAssessment::Ambiguous {
            head,
            rival: span.start..end,
        }
    } else {
        CompetitionAssessment::Supported { head }
    }
}
