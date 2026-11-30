use std::ops::Range;

use kfind_morph::{
    CoarsePos, ConstraintResolver, DEFAULT_LATTICE_NODE_LIMIT, PredicatePos, PredicatePosSet,
    RuleId, has_rieul_final, matches_negative_auxiliary_inflection,
    verify_copula_ending_after_nominal,
};
use kfind_query::{AtomPlan, CandidateConsumption, CandidateProgram, Lexicons};

use crate::boundary::{
    bounded_surrounding_token_span, is_boundary_after, is_boundary_before, is_sentence_end_after,
    next_character_with_end, surrounding_token_span,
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
    has_negative_connective_instead_of_future_question(haystack, candidate, branch, resolver)
        || nominal::has_short_negation_frame(haystack, candidate, branch, atom, resolver)
        || has_incompatible_negative_auxiliary_host(haystack, candidate, branch, atom, resolver)
        || nominal::has_ha_inflection_instead_of_noun(haystack, candidate, branch, atom, resolver)
        || has_competing_state_auxiliary(haystack, candidate, branch, atom, resolver)
        || nominal::has_completion_auxiliary_instead_of_pronoun(
            haystack, candidate, branch, atom, resolver,
        )
        || nominal::has_competing_nominal_with_gu(haystack, candidate, resolver)
        || nominal::has_bound_nominal_prefix(haystack, candidate, branch, resolver)
        || nominal::has_bound_nominal_suffix(haystack, candidate, branch, resolver)
        || nominal::has_competing_whole_nominal(haystack, candidate, branch, resolver)
        || nominal::has_nominal_instead_of_deictic_contraction(
            haystack, candidate, branch, resolver,
        )
        || nominal::has_fused_nominal_in_question(haystack, candidate, branch, resolver)
        || nominal::has_predicate_instead_of_inner_nominal(
            haystack, candidate, branch, atom, resolver,
        )
        || nominal::has_predicate_instead_of_inner_adverb(
            haystack, candidate, branch, atom, resolver,
        )
        || nominal::has_nama_proper_name_frame(haystack, candidate, branch, resolver)
        || nominal::has_copular_topic_instead_of_adverbial(haystack, candidate, branch, resolver)
        || has_future_adnominal_instead_of_accusative(haystack, candidate, branch, resolver)
        || nominal::has_nominal_interrogative_frame(haystack, candidate, branch, resolver)
        || nominal::has_comparative_nominal_frame(haystack, candidate, branch, resolver)
        || has_derived_doeda_instead_of_independent_verb(
            haystack, candidate, branch, atom, resolver,
        )
        || has_competing_derived_predicate(haystack, candidate, branch, resolver)
}

fn has_incompatible_negative_auxiliary_host(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let mut analyses = branch
        .origins
        .iter()
        .map(|origin| &atom.analyses[usize::from(origin.analysis_index)]);
    let Some(analysis) = analyses.next() else {
        return false;
    };
    if !matches!(analysis.coarse_pos, CoarsePos::Verb | CoarsePos::Adjective)
        || !ConstraintResolver::has_dual_pos_negative_auxiliary(&analysis.lemma)
        || !is_boundary_before(haystack, candidate.consumed.start)
    {
        return false;
    }
    let Some((host_start, host)) =
        context::previous_word_on_line(haystack, candidate.consumed.start)
    else {
        return false;
    };
    let positions = resolver.negative_connective_host_positions(&host);
    let verb = PredicatePosSet::one(PredicatePos::Verb);
    let adjective = PredicatePosSet::one(PredicatePos::Adjective);
    let pos = if positions == verb
        || (positions == (verb | adjective)
            && analysis.coarse_pos == CoarsePos::Adjective
            && (resolver.has_accusative_verb_connective(&host)
                || host
                    .strip_suffix('지')
                    .is_some_and(|stem| resolver.has_accusative_verb_stem(stem)))
            && context::previous_word_on_line(haystack, host_start)
                .is_some_and(|(_, object)| resolver.has_object_marked_nominal(&object)))
    {
        CoarsePos::Verb
    } else if positions == adjective {
        CoarsePos::Adjective
    } else {
        return false;
    };
    analysis.coarse_pos != pos
        && analyses.all(|other| other.lemma == analysis.lemma && other.coarse_pos != pos)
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

fn has_competing_state_auxiliary(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let (source_positions, allows_attached) = match branch.consumption {
        CandidateConsumption::PredicateContinuation {
            source_positions, ..
        } => (source_positions, true),
        CandidateConsumption::StructuralPredicateEnding {
            source_positions, ..
        } => (source_positions, false),
        _ => return false,
    };
    if source_positions != kfind_morph::PredicatePosSet::one(PredicatePos::Adjective)
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)]
                .lemma
                .as_ref()
                == "있다"
        })
    {
        return false;
    }
    let span = &candidate.consumed;
    let independent = is_boundary_before(haystack, span.start);
    if !independent && !(allows_attached && is_boundary_after(haystack, span.end)) {
        return false;
    }
    let Ok(whole) = bounded_surrounding_token_span(haystack, span.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    let Some(auxiliary) = context::normalized_token(haystack, span.start..whole.end) else {
        return false;
    };
    if independent {
        return context::previous_word_on_line(haystack, span.start).is_some_and(
            |(start, host)| {
                (resolver.has_progressive_auxiliary_frame(&host, &auxiliary)
                    || resolver.has_spaced_result_state_auxiliary_frame(&host, &auxiliary))
                    && (!(resolver.has_exact_nominal_surface(&host)
                        || resolver.has_subject_marked_nominal(&host)
                        || resolver.has_topic_marked_nominal(&host))
                        || context::previous_word_on_line(haystack, start).is_some_and(
                            |(_, object)| {
                                resolver.has_object_marked_nominal(&object)
                                    || resolver
                                        .has_attested_compound_predicate_connective(&object, &host)
                            },
                        ))
            },
        );
    }
    context::normalized_token(haystack, whole.start..span.start)
        .is_some_and(|host| resolver.has_result_state_auxiliary_frame(&host, &auxiliary))
}

fn has_negative_connective_instead_of_future_question(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let is_future_question = |rule: &RuleId| rule.as_str() == "ending.doubt-rieulji";
    let span = &candidate.consumed;
    if !is_boundary_before(haystack, span.start)
        || !(candidate.suffix_rules.iter().any(is_future_question)
            || (!branch.origins.is_empty()
                && branch
                    .origins
                    .iter()
                    .all(|origin| origin.rule_path.iter().any(is_future_question))))
    {
        return false;
    }
    let Ok(whole) = bounded_surrounding_token_span(haystack, span.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    let Some((_, next)) = context::next_word_on_line(haystack, whole.end) else {
        return false;
    };
    let has_negative_auxiliary = next.starts_with('않')
        && matches_negative_auxiliary_inflection(&next, PredicatePos::AuxiliaryVerb);
    let has_limiting_prohibition = next == "말고";
    if !has_negative_auxiliary && !has_limiting_prohibition {
        return false;
    }
    context::normalized_token(haystack, whole).is_some_and(|word| {
        word.rsplit_once('지').is_some_and(|(stem, particles)| {
            stem.chars().next_back().is_some_and(has_rieul_final)
                && ((has_negative_auxiliary
                    && (particles.is_empty()
                        || resolver.has_nominal_focus_particle_tail(particles))
                    && resolver.has_exact_non_copula_predicate_surface(stem))
                    || (has_limiting_prohibition
                        && particles == "만"
                        && resolver.has_exact_action_predicate_surface(stem)))
        })
    })
}

fn has_future_adnominal_instead_of_accusative(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    if !haystack
        .get(span.clone())
        .is_some_and(|text| text.ends_with("을".as_bytes()) || text.ends_with("ᆯ".as_bytes()))
        || !is_boundary_before(haystack, span.start)
        || !is_boundary_after(haystack, span.end)
    {
        return false;
    }
    let is_object = |rule: &RuleId| rule.as_str() == "particle.object";
    let bare_nominal = matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) && matches!(candidate.suffix_rules.as_slice(), [rule] if is_object(rule));
    let nominalized = !bare_nominal
        && !branch.origins.is_empty()
        && branch.origins.iter().all(|origin| {
            let mut rules = origin.rule_path.iter().chain(&candidate.suffix_rules).rev();
            rules.next().is_some_and(is_object)
                && rules
                    .next()
                    .is_some_and(|rule| rule.as_str() == "ending.nominalizer")
        });
    if !bare_nominal && !nominalized {
        return false;
    }
    let Some((end, following_word)) = context::next_word_on_line(haystack, span.end) else {
        return false;
    };
    if !context::normalized_token(haystack, span.clone())
        .is_some_and(|host| host.ends_with('을') && resolver.has_predicate_adnominal_surface(&host))
    {
        return false;
    }
    if is_sentence_end_after(haystack, end)
        && following_word.char_indices().skip(1).any(|(split, _)| {
            let (host, suffix) = following_word.split_at(split);
            host.chars().next_back().is_some_and(|last| {
                verify_copula_ending_after_nominal(last, suffix, |rule| {
                    Lexicons::is_final_ending_rule(rule.as_str())
                })
            }) && resolver.has_complete_nominal_surface(host)
        })
        && !resolver.has_final_verb_after_object(&following_word)
    {
        return true;
    }
    nominalized
        && resolver.has_adnominal_auxiliary_tail(&following_word, true, false)
        && (!resolver.has_exact_nominal_surface(&following_word)
            || context::next_word_on_line(haystack, end).is_some_and(|(end, next)| {
                context::next_word_on_line(haystack, end).is_some_and(|(end, following)| {
                    resolver.has_copular_adnominal_frame(&following_word, &next, &following)
                        || (resolver.has_predicate_adnominal_analysis(&following_word)
                            && resolver.has_predicate_adnominal_analysis(&next)
                            && !resolver.has_whole_modifier(&next)
                            && resolver.has_independent_nominal_head(&following))
                        || (resolver.has_subject_marked_nominal(&next)
                            && is_sentence_end_after(haystack, end)
                            && (resolver
                                .has_independent_final_predicate_without_object(&following)
                                || resolver.has_existential_final_predicate(&following)))
                })
            }))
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
