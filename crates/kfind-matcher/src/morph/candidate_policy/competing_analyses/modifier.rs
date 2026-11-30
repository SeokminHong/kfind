use kfind_morph::{ConstraintResolver, DEFAULT_LATTICE_NODE_LIMIT};
use kfind_query::CandidateProgram;

use crate::boundary::{is_boundary_after, is_boundary_before, is_sentence_end_after};

use super::{ADNOMINAL_RULE_IDS, ExecutedCandidate, context};

#[derive(Clone, Copy)]
pub(super) enum NominalModifier {
    Genitive,
    Adnominal,
}

// A standalone adverb can modify the predicate. The query's modifier analysis
// fails only when the local construction leaves it without a nominal head.
pub(super) fn missing_nominal_head(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> Option<NominalModifier> {
    let span = &candidate.consumed;
    let modifier = if matches!(candidate.suffix_rules.as_slice(), [rule]
        if rule.as_str() == "particle.genitive")
    {
        NominalModifier::Genitive
    } else if candidate.verified.core == *span
        && candidate.verified.token == *span
        && !branch.origins.is_empty()
        && branch.origins.iter().all(|origin| {
            candidate
                .suffix_rules
                .last()
                .or_else(|| origin.rule_path.last())
                .is_some_and(|rule| ADNOMINAL_RULE_IDS.contains(&rule.as_str()))
        })
    {
        NominalModifier::Adnominal
    } else {
        return None;
    };
    if !is_boundary_before(haystack, span.start)
        || !is_boundary_after(haystack, span.end)
        || !context::normalized_token(haystack, span.clone())
            .is_some_and(|word| resolver.has_exact_adverb_surface(&word))
    {
        return None;
    }
    let (mut end, mut next) = context::next_word_on_line(haystack, span.end)?;
    let has_exact_noun = |word: &str| resolver.has_exact_noun_with_optional_particles(word);
    let has_adnominal_head = |word: &str| {
        resolver.has_attested_nominal_with_verified_particles(word)
            || resolver.has_explicit_copula_after_nominal(word)
            || resolver.has_adnominal_auxiliary_tail(word, true, true)
    };
    let intervening = !is_sentence_end_after(haystack, end)
        && match modifier {
            NominalModifier::Genitive => {
                resolver.has_exact_adverb_surface(&next)
                    && !resolver.has_exact_nominal_surface(&next)
                    && !has_exact_noun(&next)
            }
            NominalModifier::Adnominal => {
                resolver.has_complete_connective_path(&next) && !has_adnominal_head(&next)
            }
        };
    if intervening {
        (end, next) = context::next_word_on_line(haystack, end)?;
    }
    if !is_sentence_end_after(haystack, end) {
        return None;
    }
    let closes_without_head = match modifier {
        NominalModifier::Genitive => {
            (resolver.has_independent_final_predicate(&next)
                || resolver.has_final_adjective_by_ending(&next)
                || resolver.has_existential_final_predicate(&next)
                || (intervening
                    && resolver
                        .has_attached_auxiliary_final_predicate(&next, DEFAULT_LATTICE_NODE_LIMIT)))
                && !resolver.has_nominal_with_optional_particles(&next)
                && !resolver.has_explicit_copula_after_nominal(&next)
        }
        NominalModifier::Adnominal => {
            (resolver.has_independent_final_predicate(&next)
                || resolver.has_complete_connective_path(&next))
                && !has_adnominal_head(&next)
        }
    };
    closes_without_head.then_some(modifier)
}
