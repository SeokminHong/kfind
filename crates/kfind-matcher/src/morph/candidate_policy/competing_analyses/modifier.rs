use kfind_morph::ConstraintResolver;
use kfind_query::CandidateProgram;

use crate::boundary::{is_boundary_after, is_boundary_before};

use super::{ADNOMINAL_RULE_IDS, CompetitionAssessment, ExecutedCandidate, context};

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
