use std::{ops::Range, sync::OnceLock};

use kfind_data::DataFinePos;
use kfind_morph::{
    CoarsePos, ConstraintResolver, DEFAULT_LATTICE_NODE_LIMIT, LexicalAlternation,
    ParticleVerifier, PredicateEntry, PredicateFlags, PredicatePos, PredicatePosSet, RuleId,
    SurfaceBranchSpec, generate_predicate_branches, has_rieul_final,
    matches_negative_auxiliary_inflection, verify_copula_ending_after_nominal,
    verify_copula_surface_after_nominal, verify_predicate_continuation,
};
use kfind_query::{AtomPlan, CandidateConsumption, CandidateProgram, Lexicons, Morphology};
use unicode_normalization::UnicodeNormalization;

use crate::boundary::{
    bounded_surrounding_token_span, is_boundary_after, is_boundary_before, is_sentence_end_after,
    next_character_with_end, previous_character, surrounding_token_span,
};

use super::super::{
    ADNOMINAL_RULE_IDS, ExecutedCandidate, MAX_CONSUMPTION_BYTES, context,
    follows_predicate_adnominal, has_counted_unit_copula_ending, has_jiyo_suffix,
    has_quotative_adnominal_head,
};

mod argument;
mod demonstrative;
mod nominal;
mod partitive;
mod quantity;
mod selection;

pub(super) use nominal::has_departure_doctrine_name;
pub(super) use quantity::has_count_total_component;

const DROP_RIEUL_OBJECT_CONTRASTS: &[(&str, &str)] =
    include!("../../../../../data/rules/krdict-drop-rieul-object-contrasts.rs");
const PLANNING_HEADS: &[&str] = include!("../../../../../data/rules/krdict-planning-heads.rs");

pub(super) fn rejects(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
    particles: &ParticleVerifier,
) -> bool {
    (branch.origins.iter().any(|origin| {
        origin
            .rule_path
            .iter()
            .any(|rule| rule.as_str() == "contraction.ha-gi")
    }) && context::normalized_token(haystack, candidate.anchor.clone())
        .is_some_and(|anchor| resolver.has_exact_nominal_surface(&anchor)))
        || (candidate
            .suffix_rules
            .iter()
            .any(|rule| rule.as_str() == "particle.comitative.hago")
            && has_hago_predicate_frame(haystack, &candidate.verified.token, resolver))
        || has_competing_iran_particle_analysis(haystack, candidate, resolver)
        || (candidate
            .suffix_rules
            .last()
            .is_some_and(|rule| rule.as_str() == "ending.prospective-final")
            && !is_boundary_after(haystack, candidate.consumed.end))
        || lacks_contracted_quotative_head(haystack, candidate, branch, resolver)
        || has_topic_instead_of_propositive_adnominal(haystack, candidate, resolver)
        || has_adverb_instead_of_hao_final_u(haystack, candidate, resolver)
        || has_competing_hao_connective(haystack, candidate, branch, resolver)
        || has_motion_go_frame(haystack, candidate, branch, atom, resolver)
        || argument::has_independent_entry_frame(haystack, candidate, branch, atom, resolver)
        || argument::has_clause_final_go_frame(haystack, candidate, branch, resolver)
        || argument::has_directional_go_condition(haystack, candidate, branch, resolver)
        || argument::has_counted_circuit_frame(haystack, candidate, branch, atom, resolver)
        || argument::has_late_schedule_frame(haystack, candidate, branch, atom, resolver)
        || selection::has_incompatible_argument(haystack, candidate, branch, atom, resolver)
        || argument::has_directive_with_origin_and_direction(haystack, candidate, branch, resolver)
        || argument::has_volitional_clause(haystack, candidate, branch, atom, resolver)
        || nominal::has_competing_nominal_with_gu(haystack, candidate, resolver)
        || has_prohibitive_negation(haystack, candidate, branch, atom, resolver)
        || has_negative_connective_instead_of_future_question(haystack, candidate, branch, resolver)
        || nominal::has_bound_nominal_prefix(haystack, candidate, branch, resolver)
        || nominal::has_bound_nominal_suffix(haystack, candidate, branch, resolver)
        || argument::has_conditional_motion_instead_of_nominal(
            haystack, candidate, branch, atom, resolver,
        )
        || nominal::has_competing_whole_nominal(haystack, candidate, branch, resolver)
        || demonstrative::has_demonstrative_frame(haystack, candidate, branch, atom, resolver)
        || nominal::has_nominal_instead_of_deictic_contraction(
            haystack, candidate, branch, resolver,
        )
        || nominal::has_fused_nominal_in_question(haystack, candidate, branch, resolver)
        || nominal::has_repeated_organization_title(haystack, candidate, branch, resolver)
        || nominal::has_former_office_determiner(haystack, candidate, branch, atom, resolver)
        || nominal::has_predicate_instead_of_inner_nominal(
            haystack, candidate, branch, atom, resolver,
        )
        || nominal::has_predicate_instead_of_inner_adverb(
            haystack, candidate, branch, atom, resolver,
        )
        || nominal::has_adverb_instead_of_genitive(haystack, candidate, resolver)
        || nominal::has_adverb_between_argument_and_predicate(
            haystack, candidate, branch, atom, resolver,
        )
        || nominal::has_degree_adverb_in_predicate_frame(haystack, candidate, branch, resolver)
        || has_nominal_quotative_frame(haystack, candidate, branch, resolver)
        || quantity::has_counted_unit_copula(haystack, candidate, branch, resolver)
        || quantity::has_spaced_dictionary_numeric_unit(haystack, candidate, branch, resolver)
        || quantity::has_elapsed_measure_frame(haystack, candidate, branch, atom, resolver)
        || quantity::has_quantifying_adverb_frame(haystack, candidate, branch, atom, resolver)
        || quantity::has_quantity_nominal_conflict(haystack, candidate, branch, resolver)
        || quantity::has_currency_conversion_determiner(haystack, candidate, branch, resolver)
        || quantity::has_comparative_adverb_frame(haystack, candidate, branch, atom, resolver)
        || quantity::has_quoted_name_instead_of_degree(haystack, candidate, branch, atom, resolver)
        || quantity::has_object_before_han_and_final_copula(
            haystack, candidate, branch, atom, resolver,
        )
        || partitive::rejects_counting_conflict(haystack, candidate, branch, atom, resolver)
        || has_jiyo_object_frame(haystack, candidate, branch, atom, resolver)
        || has_whole_alternative_conjunction(haystack, candidate, branch, resolver)
        || nominal::has_nominal_head_after_alternating(haystack, candidate, branch, resolver)
        || nominal::has_nama_proper_name_frame(haystack, candidate, branch, resolver)
        || has_conflicting_honorific(haystack, candidate, branch, atom, resolver)
        || has_humble_transitive_frame(haystack, candidate, branch, atom, resolver)
        || has_object_inside_adnominal_result(haystack, candidate, branch, resolver)
        || has_nominal_head_instead_of_resultative_adnominal(haystack, candidate, resolver)
        || nominal::has_nominal_frame_for_volitional(haystack, candidate, branch, resolver)
        || overlaps_competing_ending(haystack, candidate, branch, resolver, particles)
        || has_pronoun_topic_instead_of_adnominal(haystack, candidate, branch, atom, resolver)
        || nominal::has_adnominal_instead_of_pronoun_topic(haystack, candidate, branch, resolver)
        || nominal::has_final_occurrence_nominalization(haystack, candidate, branch, resolver)
        || nominal::has_short_negation_frame(haystack, candidate, branch, atom, resolver)
        || nominal::has_ha_inflection_instead_of_noun(haystack, candidate, branch, atom, resolver)
        || has_nominal_instead_of_future_adnominal(haystack, candidate, branch, resolver)
        || has_topic_before_independent_predicate(haystack, candidate, branch, resolver)
        || nominal::has_copular_topic_instead_of_adverbial(haystack, candidate, branch, resolver)
        || has_adverb_instead_of_inferred_nominalization(haystack, candidate, branch, resolver)
        || has_future_adnominal_instead_of_accusative(haystack, candidate, branch, resolver)
        || quantity::has_postnominal_count_frame(haystack, candidate, branch, resolver)
        || quantity::has_concessive_particle_frame(haystack, candidate, branch, resolver)
        || nominal::has_nominal_interrogative_frame(haystack, candidate, branch, resolver)
        || nominal::has_nonpredicate_report_frame(haystack, candidate, branch, resolver)
        || nominal::has_comparative_nominal_frame(haystack, candidate, branch, resolver)
        || has_nominal_quotative_rera(haystack, candidate, resolver)
        || has_competing_wa_analysis(haystack, candidate, branch, resolver)
        || has_competing_state_auxiliary(haystack, candidate, branch, atom, resolver)
        || nominal::has_completion_auxiliary_instead_of_pronoun(
            haystack, candidate, branch, atom, resolver,
        )
        || has_competing_property_adjective(haystack, candidate, branch, atom, resolver)
        || has_incompatible_negative_auxiliary_host(haystack, candidate, branch, atom, resolver)
        || has_derived_doeda_instead_of_independent_verb(
            haystack, candidate, branch, atom, resolver,
        )
        || has_sentence_initial_concessive_adverb(haystack, candidate, branch, resolver)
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

fn has_competing_property_adjective(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    if (!branch.anchor.starts_with("있".as_bytes())
        && !branch
            .anchor
            .starts_with("\u{110b}\u{1175}\u{11bb}".as_bytes()))
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            let analysis = &atom.analyses[usize::from(origin.analysis_index)];
            analysis.coarse_pos == CoarsePos::Verb && analysis.lemma.as_ref() == "있다"
        })
    {
        return false;
    }
    let start = candidate.anchor.start;
    let Ok(whole) =
        bounded_surrounding_token_span(haystack, candidate.anchor.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    let Some(property) = context::normalized_token(haystack, start..whole.end) else {
        return false;
    };
    if start == whole.start {
        if property == "있어서" && has_named_temporal_scope(haystack, &whole, resolver) {
            return true;
        }
        return resolver.has_adjective_adnominal_surface(&property)
            && context::previous_word_on_line(haystack, start).is_some_and(
                |(noun_start, noun)| {
                    resolver.has_property_adjective_from_noun(&noun, &property)
                        && (!resolver.has_exact_proper_name_surface(&noun)
                            || (!context::previous_word_on_line(haystack, noun_start).is_some_and(
                                |(_, word)| {
                                    (word.ends_with('에') || word.ends_with("에는"))
                                        && resolver.has_nominal_oblique(
                                            word.strip_suffix('는').unwrap_or(&word),
                                        )
                                },
                            ) && has_parallel_property_adjective(
                                haystack, whole.end, &noun, resolver,
                            )))
                },
            );
    }
    context::normalized_token(haystack, whole.start..start)
        .is_some_and(|noun| resolver.has_property_adjective_from_noun(&noun, &property))
}

fn has_named_temporal_scope(
    haystack: &[u8],
    connective: &Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    let Some((start, marked_name)) = context::previous_word_on_line(haystack, connective.start)
    else {
        return false;
    };
    let Some(name) = marked_name.strip_suffix('에') else {
        return false;
    };
    if !resolver.has_unambiguous_proper_name_surface(name)
        || !resolver.has_nominal_oblique(&marked_name)
        || context::previous_word_on_line(haystack, start).is_some()
    {
        return false;
    }
    let Some((mut at, _)) =
        context::next_word_on_line(haystack, connective.end).filter(|(_, word)| {
            word.strip_suffix(['은', '는'])
                .is_some_and(|time| resolver.is_temporal_nominal(time))
                && resolver.has_topic_marked_nominal(word)
        })
    else {
        return false;
    };
    while matches!(haystack.get(at), Some(b' ' | b'\t')) {
        at += 1;
    }
    let Some((quote_start, open)) = next_character_with_end(haystack, at) else {
        return false;
    };
    let close = match open {
        '\'' | '"' => open,
        '‘' => '’',
        '“' => '”',
        _ => return false,
    };
    let limit = at.saturating_add(MAX_CONSUMPTION_BYTES);
    at = quote_start;
    while let Some((end, ch)) = next_character_with_end(haystack, at) {
        if end > limit || matches!(ch, '\r' | '\n') {
            break;
        }
        if ch == close {
            let Ok(modifier) =
                bounded_surrounding_token_span(haystack, end..end, MAX_CONSUMPTION_BYTES)
            else {
                return false;
            };
            if !context::normalized_token(haystack, quote_start..at)
                .is_some_and(|label| label.split_whitespace().next_back() == Some(name))
                || !context::normalized_token(haystack, modifier.clone()).is_some_and(|tail| {
                    name.chars().next_back().is_some_and(|last| {
                        matches!(tail.as_ref(), "이라는" | "라는")
                            && verify_copula_surface_after_nominal(last, &tail)
                    })
                })
            {
                return false;
            }
            let Some((mut end, mut head)) = context::next_word_on_line(haystack, modifier.end)
            else {
                return false;
            };
            if resolver.has_nominal_genitive_surface(&head) {
                let Some(next) = context::next_word_on_line(haystack, end) else {
                    return false;
                };
                (end, head) = next;
            }
            return PLANNING_HEADS.contains(&head.as_ref())
                && context::next_word_on_line(haystack, end)
                    .is_some_and(|(_, word)| word == "아래");
        }
        at = end;
    }
    false
}

fn has_parallel_property_adjective(
    haystack: &[u8],
    after_adnominal: usize,
    noun: &str,
    resolver: &ConstraintResolver,
) -> bool {
    let additive_nominal = |word: &str| {
        word.strip_suffix('도')
            .is_some_and(|host| resolver.has_complete_nominal_surface(host))
            && resolver.has_nominal_focus_particle_tail("도")
    };
    let Some((end, _)) = context::next_word_on_line(haystack, after_adnominal)
        .filter(|(_, word)| additive_nominal(word))
    else {
        return false;
    };
    let Some((end, _)) = context::next_word_on_line(haystack, end)
        .filter(|(_, word)| word.ends_with('고') && resolver.has_complete_connective_path(word))
    else {
        return false;
    };
    let separator_end = next_character_with_end(haystack, end)
        .filter(|(_, mark)| matches!(mark, ',' | '，'))
        .map_or(end, |(end, _)| end);
    context::next_word_on_line(haystack, separator_end)
        .filter(|(_, word)| additive_nominal(word))
        .and_then(|(end, _)| context::next_word_on_line(haystack, end))
        .is_some_and(|(_, word)| {
            word.strip_prefix(noun)
                .is_some_and(|property| resolver.has_property_adjective_from_noun(noun, property))
        })
}

fn has_motion_go_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    let nominal_topic = matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    );
    if nominal_topic
        && (!matches!(candidate.suffix_rules.as_slice(), [rule] if rule.as_str() == "particle.topic")
            || !matches!(haystack.get(span.clone()), Some(word)
                if word == "가는".as_bytes() || word == "가는".as_bytes()))
    {
        return false;
    }
    if branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            let analysis = &atom.analyses[usize::from(origin.analysis_index)];
            if nominal_topic {
                analysis.coarse_pos == CoarsePos::Noun && analysis.lemma.as_ref() == "가"
            } else {
                // KRDict 갈다 (59937, 62334) takes a replaced or ground object.
                analysis.lemma.as_ref() == "갈다"
            }
        })
    {
        return false;
    }
    if !is_boundary_before(haystack, span.start)
        || (nominal_topic && !is_boundary_after(haystack, span.end))
    {
        return false;
    }
    let Some((previous_start, previous)) =
        context::previous_non_adverb_with_start_on_line(haystack, span.start, resolver)
    else {
        return false;
    };
    let Ok(whole) = bounded_surrounding_token_span(haystack, span.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    let has_motion_inflection = || {
        context::normalized_token(haystack, whole.clone())
            .is_some_and(|text| ConstraintResolver::has_motion_go_inflection(&text))
    };
    if resolver.has_purpose_connective_host(&previous) {
        return has_motion_inflection();
    }
    let destination = previous
        .strip_suffix("으로")
        .or_else(|| previous.strip_suffix("까지는"))
        .or_else(|| previous.strip_suffix("까지"))
        .or_else(|| previous.strip_suffix(['로', '에']));
    let spatial = if let Some(place) = destination {
        resolver.is_travel_destination(place)
            && resolver.has_nominal_with_optional_particles(&previous)
    } else {
        resolver.is_travel_destination(&previous)
    };
    spatial
        && context::next_word_on_line(haystack, whole.end)
            .is_some_and(|(_, head)| resolver.has_travel_route_head(&head))
        && has_motion_inflection()
        && !context::previous_non_adverb_on_line(haystack, previous_start, resolver).is_some_and(
            |prior| {
                resolver.has_object_marked_nominal(&prior)
                    || resolver.has_whole_determiner(&prior)
                    || resolver.has_predicate_adnominal_surface(&prior)
                    || resolver.has_nominal_genitive_surface(&prior)
                    || (previous.ends_with('로') && resolver.has_exact_nominal_surface(&prior))
            },
        )
}

fn has_prohibitive_negation(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    if branch.anchor.as_ref() != "안".as_bytes() && branch.anchor.as_ref() != "안".as_bytes()
    {
        return false;
    }
    let span = &candidate.consumed;
    let competes = match branch.consumption {
        CandidateConsumption::NominalParticleChain { .. } => {
            *span == candidate.verified.core
                && branch.origins.iter().all(|origin| {
                    atom.analyses[usize::from(origin.analysis_index)].coarse_pos
                        == kfind_morph::CoarsePos::Noun
                })
        }
        CandidateConsumption::PredicateContinuation { .. } => {
            *span == candidate.anchor
                && is_boundary_after(haystack, span.end)
                && !branch.origins.is_empty()
                && branch.origins.iter().all(|origin| {
                    origin
                        .rule_path
                        .last()
                        .is_some_and(|rule| rule.as_str() == "ending.past-adnominal")
                })
        }
        _ => false,
    };
    competes
        && is_boundary_before(haystack, span.start)
        && context::previous_word(haystack, span.start).is_some_and(|previous| {
            previous.ends_with("서는")
                && context::next_word_on_line(haystack, span.end).is_some_and(|(_, next)| {
                    resolver.has_prohibitive_negation_frame(&previous, &next)
                })
        })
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

fn has_nominal_instead_of_future_adnominal(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    !branch.origins.is_empty()
        && branch.origins.iter().all(|origin| {
            candidate
                .suffix_rules
                .last()
                .or_else(|| origin.rule_path.last())
                .is_some_and(|rule| rule.as_str() == "ending.future-adnominal")
        })
        && (context::accepts_pronoun_object(haystack, &candidate.consumed, resolver)
            || quantity::has_calendar_day_noun_frame(haystack, &candidate.consumed, resolver))
}

fn has_adverb_instead_of_inferred_nominalization(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    let is_nominalizer = |rule: &RuleId| rule.as_str() == "ending.nominalizer";
    if !(candidate.suffix_rules.last().is_some_and(is_nominalizer)
        || (candidate.anchor == *span
            && candidate.suffix_rules.is_empty()
            && !branch.origins.is_empty()
            && branch
                .origins
                .iter()
                .all(|origin| origin.rule_path.last().is_some_and(is_nominalizer))))
        || !is_boundary_before(haystack, span.start)
        || !is_boundary_after(haystack, span.end)
    {
        return false;
    }
    context::normalized_token(haystack, span.clone()).is_some_and(|token| {
        resolver.has_exact_adverb_surface(&token)
            && !resolver.has_exact_predicate_nominalization(&token)
            && context::next_word_on_line(haystack, span.end).is_some_and(|(end, next)| {
                resolver.has_independent_final_predicate(&next)
                    || resolver.has_exact_adverb_surface(&next)
                    || resolver
                        .has_attached_auxiliary_final_predicate(&next, DEFAULT_LATTICE_NODE_LIMIT)
                    || (resolver.has_predicate_adnominal_surface(&next)
                        && context::next_word_on_line(haystack, end).is_some_and(|(_, head)| {
                            resolver.has_nominal_with_optional_particles(&head)
                        }))
                    || resolver.has_adverbial_copula_predicate(&next)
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

fn has_nominal_head_instead_of_resultative_adnominal(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    resolver: &ConstraintResolver,
) -> bool {
    let [prefix @ .., last] = candidate.suffix_rules.as_slice() else {
        return false;
    };
    if !ADNOMINAL_RULE_IDS.contains(&last.as_str())
        || !prefix
            .iter()
            .any(|rule| rule.as_str() == "ending.auxiliary-jida")
    {
        return false;
    }
    let span = &candidate.consumed;
    is_boundary_before(haystack, span.start)
        && is_boundary_after(haystack, span.end)
        && context::normalized_token(haystack, span.clone())
            .is_some_and(|token| resolver.has_exact_nominal_surface(&token))
        && follows_predicate_adnominal(haystack, span.start, resolver)
        && context::next_word_on_line(haystack, span.end).is_some_and(|(end, next)| {
            is_sentence_end_after(haystack, end)
                && (resolver.has_independent_final_predicate(&next)
                    || resolver
                        .has_attached_auxiliary_final_predicate(&next, DEFAULT_LATTICE_NODE_LIMIT))
        })
}

fn overlaps_competing_ending(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
    particles: &ParticleVerifier,
) -> bool {
    let span = &candidate.consumed;
    let CandidateConsumption::PredicateContinuation {
        source_positions, ..
    } = branch.consumption
    else {
        return false;
    };
    if is_boundary_before(haystack, span.start) {
        return false;
    }
    let ends_word = is_boundary_after(haystack, span.end);
    if !ends_word
        && !haystack.get(span.end..).is_some_and(|rest| {
            rest.starts_with("는".as_bytes()) || rest.starts_with("는".as_bytes())
        })
    {
        return false;
    }
    let Some(tail) = context::normalized_token(haystack, span.start..span.end) else {
        return false;
    };
    let tail = tail.as_ref();
    let quotative_adnominal = match (tail, ends_word) {
        ("다는", true) | ("다", false) => Some("다는"),
        ("자는", true) | ("자", false) => Some("자는"),
        _ => None,
    };
    if !ends_word && quotative_adnominal.is_none() {
        return false;
    }
    let endings: &[&str] = match tail {
        "만" => &["지만", "건만"],
        "마는" => &["지마는", "건마는"],
        "나" => &["으나", "거나"],
        "서" | "서는" | "서도" | "서만" | "서야" | "서야만" => &[],
        _ if quotative_adnominal.is_some() || tail.starts_with("는다") => {
            std::slice::from_ref(&tail)
        }
        _ => return false,
    };
    let Ok(whole) = bounded_surrounding_token_span(haystack, span.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    let Some(token) = context::normalized_token(haystack, whole.clone()) else {
        return false;
    };
    if let Some(suffix) = tail.strip_prefix('서') {
        let stem_end = token.len() - suffix.len();
        let stem = &token[..stem_end];
        let capacity_particle = stem.strip_suffix("로서").is_some_and(|before| {
            [before.strip_suffix('으'), Some(before)]
                .into_iter()
                .flatten()
                .any(|host| {
                    particles
                        .verify_exact(host, &token[host.len()..])
                        .is_some_and(|matched| {
                            matched
                                .rule_path
                                .first()
                                .is_some_and(|rule| rule.as_str() == "particle.capacity.roseo")
                        })
                        && resolver.has_complete_nominal_surface(host)
                })
        });
        let connective = matches!(suffix, "" | "도" | "야" | "야만")
            && (resolver.has_scope_competing_connective(&token)
                || (suffix == "도"
                    && resolver.has_nominal_focus_particle_tail(suffix)
                    && resolver.has_scope_competing_connective(stem)));
        // A compound such as 돌아서다 has a full lexical stem in the source.
        return (capacity_particle || connective)
            && !resolver.has_exact_verb_stem(stem)
            && !resolver.has_declared_compound_predicate_component(
                &token,
                stem_end - '서'.len_utf8()..stem_end,
                source_positions,
            );
    }
    if let Some(ending) = quotative_adnominal {
        if !ends_word
            && context::normalized_token(haystack, span.start..whole.end).as_deref() != Some(ending)
        {
            return false;
        }
        return token.strip_suffix(ending).is_some_and(|host| {
            if !(has_quotative_adnominal_head(haystack, whole.end, resolver)
                || context::next_word_on_line(haystack, whole.end)
                    .is_some_and(|(_, next)| resolver.has_final_copula_after_dependent_noun(&next)))
            {
                return false;
            }
            let clause = &token[..token.len() - '는'.len_utf8()];
            let marker = host.len()..clause.len();
            (match ending {
                "다는" => {
                    resolver.has_independent_final_predicate(clause)
                        || resolver.has_existential_final_predicate(clause)
                        || resolver.has_final_copula_after_nominal(clause)
                        || resolver.has_attached_auxiliary_final_predicate(
                            clause,
                            DEFAULT_LATTICE_NODE_LIMIT,
                        )
                }
                _ => resolver.has_complete_connective_path(clause),
            }) && !resolver.has_declared_compound_predicate_component(
                &token,
                marker,
                source_positions,
            )
        });
    }
    // The candidate covers a competing ending or its final syllables.
    endings
        .iter()
        .find_map(|ending| token.strip_suffix(ending).map(|host| (host, *ending)))
        .is_some_and(|(host, ending)| {
            resolver.has_scope_competing_connective(&token)
                || resolver.has_connective_after_predicate(host, ending)
        })
}

fn has_pronoun_topic_instead_of_adnominal(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::PredicateContinuation { .. }
            | CandidateConsumption::StructuralPredicateEnding { .. }
    ) || core.start != span.start
        || core.end >= span.end
        || !is_boundary_before(haystack, span.start)
        || !is_boundary_after(haystack, span.end)
        || !context::normalized_token(haystack, core.end..span.end)
            .is_some_and(|suffix| suffix == "는")
        || !context::normalized_token(haystack, core.clone())
            .is_some_and(|host| resolver.has_exact_pronoun_surface(&host))
    {
        return false;
    }
    let independent_predicate = |end, word: &str| {
        is_sentence_end_after(haystack, end)
            && !resolver.has_exact_noun_with_optional_particles(word)
            && !resolver.has_whole_modifier(word)
            && (resolver.has_independent_final_predicate(word)
                || resolver
                    .has_attached_auxiliary_final_predicate(word, DEFAULT_LATTICE_NODE_LIMIT))
            && !resolver.has_explicit_copula_after_nominal(word)
    };
    if context::next_word_on_line(haystack, span.end).is_some_and(|(end, next)| {
        (resolver.has_exact_conjunctive_adverb(&next)
            && !resolver.has_exact_noun_with_optional_particles(&next))
            || independent_predicate(end, &next)
            || (resolver.has_exact_adverb_surface(&next)
                && !resolver.has_exact_noun_with_optional_particles(&next)
                && context::next_word_on_line(haystack, end)
                    .is_some_and(|(end, word)| independent_predicate(end, &word)))
    }) {
        return true;
    }
    !branch.origins.is_empty()
        && branch.origins.iter().all(|origin| {
            atom.analyses
                .get(usize::from(origin.analysis_index))
                .is_some_and(|analysis| {
                    matches!(&analysis.morphology, Morphology::Predicate(predicate)
                    if predicate.flags.contains(PredicateFlags::FORCED_INFLECTED_ALIAS))
                })
        })
        && context::normalized_token(haystack, span.clone()).is_some_and(|token| {
            resolver.has_topic_marked_nominal(&token)
                && !resolver.has_exact_predicate_ending_path(&token, PredicatePos::Verb)
                && !resolver.has_exact_predicate_ending_path(&token, PredicatePos::AuxiliaryVerb)
        })
}

fn has_sentence_initial_concessive_adverb(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    let span = &candidate.consumed;
    if core.start != span.start
        || core.end >= span.end
        || !matches!(
            branch.consumption,
            CandidateConsumption::PredicateContinuation { .. }
                | CandidateConsumption::StructuralPredicateEnding { .. }
        )
        || !is_boundary_after(haystack, span.end)
        || !context::normalized_token(haystack, core.end..span.end)
            .is_some_and(|ending| matches!(ending.as_ref(), "지만" | "지마는"))
        || !context::normalized_token(haystack, span.clone())
            .is_some_and(|word| resolver.has_exact_conjunctive_adverb(&word))
    {
        return false;
    }
    starts_prose_clause(haystack, span.start)
        && (context::next_word_on_line(haystack, span.end).is_some()
            || (haystack.get(span.end) == Some(&b',')
                && context::next_word_on_line(haystack, span.end + 1).is_some()))
}

fn starts_prose_clause(haystack: &[u8], mut start: usize) -> bool {
    while let Some(' ' | '\t') = previous_character(haystack, start) {
        start -= 1;
    }
    match previous_character(haystack, start) {
        None
        | Some('.' | '!' | '?' | '。' | '！' | '？' | '\n' | '\r' | '“' | '‘' | '「' | '『') => {
            true
        }
        Some('"' | '\'') => previous_character(haystack, start - 1)
            .is_none_or(|character| character.is_whitespace() || matches!(character, ':' | '(')),
        _ => false,
    }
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

fn has_competing_wa_analysis(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    if !candidate
        .suffix_rules
        .last()
        .is_some_and(|rule| rule.as_str() == "ending.humble-wa")
        && !branch.origins.iter().any(|origin| {
            origin
                .rule_path
                .last()
                .is_some_and(|rule| rule.as_str() == "ending.humble-wa")
        })
    {
        return false;
    }
    if !is_boundary_after(haystack, candidate.consumed.end) {
        return true;
    }
    let whole = surrounding_token_span(haystack, candidate.consumed.clone());
    let inside_token = candidate.consumed.start > whole.start;
    let start = whole.start;
    context::normalized_token(haystack, whole).is_some_and(|token| {
        token.strip_suffix('와').is_some_and(|host| {
            let derived_stem = !inside_token
                && host
                    .strip_suffix('하')
                    .is_some_and(|root| resolver.has_complete_nominal_surface(root));
            if derived_stem {
                return false;
            }
            (resolver.has_complete_nominal_surface(host)
                && !context::previous_word(haystack, start)
                    .is_some_and(|previous| resolver.has_object_marked_nominal(&previous)))
                || ((inside_token || resolver.has_vowel_connective_host(&token))
                    && !resolver.has_exact_non_copula_predicate_surface(host))
        })
    })
}

fn has_nominal_quotative_rera(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    resolver: &ConstraintResolver,
) -> bool {
    if !candidate
        .suffix_rules
        .last()
        .is_some_and(|rule| rule.as_str() == "ending.conjecture-rieulrera")
    {
        return false;
    }
    context::normalized_token(haystack, candidate.consumed.clone()).is_some_and(|token| {
        token.strip_suffix('라').is_some_and(|host| {
            resolver.has_exact_nominal_surface(host)
                && context::next_word(haystack, candidate.consumed.end)
                    .is_some_and(|next| resolver.has_predicate_adnominal_surface(&next))
        })
    })
}

fn lacks_contracted_quotative_head(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    matches!(
        branch.consumption,
        CandidateConsumption::PredicateContinuation {
            pos: kfind_morph::PredicatePos::Copula,
            ..
        }
    ) && candidate
        .suffix_rules
        .last()
        .is_some_and(|rule| rule.as_str() == "ending.copula-quotative-adnominal")
        && std::str::from_utf8(&haystack[candidate.anchor.end..candidate.consumed.end])
            .is_ok_and(|suffix| suffix.nfc().eq("란".chars()))
        && !has_quotative_adnominal_head(haystack, candidate.consumed.end, resolver)
}

fn has_topic_instead_of_propositive_adnominal(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    resolver: &ConstraintResolver,
) -> bool {
    candidate
        .suffix_rules
        .last()
        .is_some_and(|rule| rule.as_str() == "ending.propositive-quotative-adnominal")
        && context::normalized_token(haystack, candidate.consumed.clone()).is_some_and(|word| {
            word.strip_suffix('는').is_some_and(|host| {
                let latin_prefix = host.bytes().take_while(u8::is_ascii_alphabetic).count();
                resolver.has_complete_nominal_surface(host)
                    || (latin_prefix > 0
                        && latin_prefix < host.len()
                        && resolver.has_complete_nominal_surface(&host[latin_prefix..]))
            })
        })
        && (!context::normalized_token(haystack, candidate.verified.core.clone())
            .is_some_and(|stem| resolver.has_exact_action_predicate_surface(&stem))
            || context::previous_word(haystack, candidate.consumed.start)
                .is_some_and(|previous| resolver.has_whole_determiner(&previous))
            || !has_quotative_adnominal_head(haystack, candidate.consumed.end, resolver))
}

fn has_competing_iran_particle_analysis(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    resolver: &ConstraintResolver,
) -> bool {
    if !candidate
        .suffix_rules
        .last()
        .is_some_and(|rule| rule.as_str() == "particle.topic.iran-ran")
    {
        return false;
    }
    let whole = surrounding_token_span(haystack, candidate.verified.core.clone());
    let before = &haystack[..whole.start];
    if whole.start == candidate.verified.core.start
        && (before.ends_with(b"\"") || before.ends_with("”".as_bytes()))
    {
        return true;
    }
    context::normalized_token(haystack, whole.clone()).is_some_and(|token| {
        (resolver.has_exact_nominal_surface(&token)
            && context::next_word(haystack, whole.end)
                .is_some_and(|next| resolver.has_nominal_genitive_surface(&next)))
            || (!token.ends_with("이란")
                && resolver.has_predicate_adnominal_surface(&token)
                && has_quotative_adnominal_head(haystack, whole.end, resolver)
                && context::previous_word(haystack, whole.start).is_some_and(|previous| {
                    resolver.has_nominal_oblique(&previous)
                        || resolver.has_object_marked_nominal(&previous)
                }))
    })
}

fn has_jiyo_object_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    let tail = &haystack[core.end..];
    if !(tail.starts_with("지요".as_bytes())
        || tail.starts_with("죠".as_bytes())
        || tail.starts_with("ᄌ".as_bytes()))
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            atom.analyses
                .get(usize::from(origin.analysis_index))
                .is_some_and(|analysis| analysis.coarse_pos == kfind_morph::CoarsePos::Adjective)
        })
    {
        return false;
    }
    let span = surrounding_token_span(haystack, core.clone());
    if core.start != span.start
        || candidate.consumed.end > span.end
        || !is_sentence_end_after(haystack, span.end)
        || !has_jiyo_suffix(haystack, core.end..span.end)
        || !context::normalized_token(haystack, core.clone())
            .is_some_and(|stem| resolver.has_exact_action_predicate_surface(&stem))
    {
        return false;
    }
    let limit = span
        .start
        .saturating_sub(crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let mut before = span.start;
    while let Some((start, word)) = context::previous_word_with_start(haystack, before) {
        if start < limit || haystack[start..before].contains(&b'\n') {
            break;
        }
        if resolver.has_object_marked_nominal(&word) {
            return true;
        }
        if !resolver.has_exact_adverb_surface(&word) {
            break;
        }
        before = start;
    }
    false
}

fn has_topic_before_independent_predicate(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    let end = match candidate.suffix_rules.as_slice() {
        [prefix @ .., last]
            if last.as_str() == "ending.present-adnominal"
                && prefix
                    .iter()
                    .any(|rule| rule.as_str() == "ending.auxiliary-jida") =>
        {
            span.end
        }
        [] if branch.origins.iter().all(|origin| {
            origin
                .rule_path
                .last()
                .is_some_and(|rule| rule.as_str() == "ending.connective-ji")
        }) =>
        {
            let token = surrounding_token_span(haystack, span.clone());
            if !context::normalized_token(haystack, span.end..token.end)
                .is_some_and(|suffix| suffix == "는")
            {
                return false;
            }
            token.end
        }
        _ => return false,
    };
    is_boundary_before(haystack, span.start)
        && is_boundary_after(haystack, end)
        && context::normalized_token(haystack, span.start..end).is_some_and(|token| {
            token
                .strip_suffix('는')
                .is_some_and(|host| resolver.has_exact_nominal_surface(host))
        })
        && context::next_word_with_end(haystack, end).is_some_and(|(next_end, next)| {
            resolver.has_independent_final_predicate(&next)
                || (context::previous_word(haystack, span.start).is_none()
                    && resolver.has_exact_nominal_surface(&next)
                    && !resolver.has_exact_non_copula_predicate_surface(&next)
                    && context::next_word_with_end(haystack, next_end).is_some_and(
                        |(predicate_end, predicate)| {
                            is_sentence_end_after(haystack, predicate_end)
                                && (resolver.has_final_copula_after_nominal(&predicate)
                                    || predicate.strip_suffix('다').is_some_and(|noun| {
                                        noun.chars().next_back().is_some_and(|last| {
                                            kfind_morph::decompose_syllable(last)
                                                .is_some_and(|syllable| syllable.jongseong == 0)
                                        }) && resolver.has_exact_nominal_surface(noun)
                                    }))
                        },
                    ))
        })
}

fn has_whole_alternative_conjunction(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    if !matches!(candidate.suffix_rules.as_slice(), [rule] if rule.as_str() == "particle.topic")
        || !branch
            .structural_patterns()
            .iter()
            .any(|pattern| matches!(pattern.fine_pos, DataFinePos::Mag | DataFinePos::Maj))
    {
        return false;
    }
    let span = &candidate.consumed;
    is_boundary_before(haystack, span.start)
        && is_boundary_after(haystack, span.end)
        && context::normalized_token(haystack, span.clone())
            .is_some_and(|token| resolver.has_exact_conjunctive_adverb(&token))
        && context::previous_word(haystack, span.start)
            .is_some_and(|previous| resolver.has_alternative_connective(&previous))
}

fn has_object_inside_adnominal_result(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    use kfind_morph::PredicatePos;
    if !matches!(
        branch.consumption,
        CandidateConsumption::PredicateContinuation {
            pos: PredicatePos::Adjective,
            ..
        } | CandidateConsumption::StructuralPredicateEnding {
            pos: PredicatePos::Adjective,
            ..
        }
    ) || !branch.origins.iter().any(|origin| {
        candidate
            .suffix_rules
            .last()
            .or_else(|| origin.rule_path.last())
            .is_some_and(|rule| ADNOMINAL_RULE_IDS.contains(&rule.as_str()))
    }) {
        return false;
    }
    let span = &candidate.consumed;
    let Some((end, next)) = context::next_word_with_end(haystack, span.end) else {
        return false;
    };
    resolver.has_adnominal_result_complement(&next)
        && is_boundary_before(haystack, span.start)
        && context::previous_word(haystack, span.start)
            .is_some_and(|previous| resolver.has_object_marked_nominal(&previous))
        && context::next_word_with_end(haystack, end).is_some_and(|(next_end, next)| {
            let predicate = if resolver.has_subject_marked_nominal(&next) {
                context::next_word_with_end(haystack, next_end)
            } else {
                Some((next_end, next))
            };
            predicate.is_some_and(|(predicate_end, predicate)| {
                is_sentence_end_after(haystack, predicate_end)
                    && resolver.has_independent_final_predicate_without_object(&predicate)
            })
        })
}

fn has_conflicting_honorific(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    if branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            let mut rules = origin.rule_path.iter().map(RuleId::as_str);
            let honorific = rules.any(|rule| rule == "ending.honorific");
            honorific
                && rules
                    .chain(candidate.suffix_rules.iter().map(RuleId::as_str))
                    .any(|rule| {
                        matches!(
                            rule,
                            "ending.polite-imperative"
                                | "ending.final-ne"
                                | "ending.aoeo-seo"
                                | "ending.connective-do"
                        )
                    })
        })
    {
        return false;
    }
    let token = surrounding_token_span(haystack, candidate.verified.core.clone());
    let start = candidate.verified.core.start;
    if token.start < start {
        return context::normalized_token(haystack, token.clone()).is_some_and(|word| {
            resolver.has_exact_non_copula_predicate_surface(&word)
                && context::normalized_token(haystack, token.start..start)
                    .is_some_and(|prefix| !resolver.has_vowel_connective_host(&prefix))
        });
    }
    let Some(contrast) = accusative_verb_competitor(branch, atom) else {
        return false;
    };
    context::previous_word(haystack, start)
        .is_some_and(|previous| resolver.has_request_auxiliary_host(&previous))
        && context::normalized_token(haystack, token).is_some_and(|word| {
            resolver.has_vowel_auxiliary_inflection(&word, PredicatePos::Verb)
                && has_competitor_inflection(contrast, &word, |base, tail| {
                    base.iter()
                        .chain(tail)
                        .any(|rule| rule.as_str() == "ending.honorific")
                })
        })
}

fn accusative_verb_competitor(branch: &CandidateProgram, atom: &AtomPlan) -> Option<usize> {
    let mut contrasts = branch.origins.iter().map(|origin| {
        let lemma = atom
            .analyses
            .get(usize::from(origin.analysis_index))?
            .lemma
            .as_ref();
        DROP_RIEUL_OBJECT_CONTRASTS
            .binary_search_by_key(&lemma, |&(key, _)| key)
            .ok()
    });
    let contrast = contrasts.next()??;
    contrasts
        .all(|other| other == Some(contrast))
        .then_some(contrast)
}

fn has_humble_transitive_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    if !resolver.has_nominal_roles() {
        return false;
    }
    let Some(contrast) = accusative_verb_competitor(branch, atom) else {
        return false;
    };
    if !branch.origins.iter().any(|origin| {
        origin
            .rule_path
            .iter()
            .chain(&candidate.suffix_rules)
            .any(|rule| rule.as_str() == "ending.archaic-naida")
    }) && !matches!(candidate.suffix_rules.as_slice(),
            [rule] if rule.as_str() == "structural.ending-path"
                && context::normalized_token(haystack, candidate.consumed.clone())
                    .is_some_and(|token| token.ends_with("나이다") || token.ends_with("나이까")))
    {
        return false;
    }
    let token = surrounding_token_span(haystack, candidate.verified.core.clone());
    if candidate.verified.core.start != token.start || candidate.consumed.end != token.end {
        return false;
    }
    let Some((start, word)) =
        context::previous_non_adverb_with_start_on_line(haystack, token.start, resolver)
    else {
        return false;
    };
    let Some(host) = word.strip_suffix(['을', '를']) else {
        return false;
    };
    if !resolver.has_object_marked_nominal(&word) {
        return false;
    }
    let count = context::previous_word(haystack, start);
    !resolver.has_elapsed_measure(host, count.as_deref())
        && !resolver.is_temporal_nominal(host)
        && !resolver.has_quantity_expression(host, None)
        && !count
            .as_deref()
            .is_some_and(|count| resolver.has_inflected_counted_unit(count, host))
        && context::normalized_token(haystack, token).is_some_and(|word| {
            has_competitor_inflection(contrast, &word, |base, tail| {
                base.iter()
                    .chain(tail)
                    .any(|rule| rule.as_str() == "ending.archaic-naida")
            })
        })
}

fn has_competitor_inflection(
    index: usize,
    text: &str,
    accepts: impl Fn(&[RuleId], &[RuleId]) -> bool,
) -> bool {
    static COMPETITORS: OnceLock<Vec<Vec<SurfaceBranchSpec>>> = OnceLock::new();
    let forms = COMPETITORS.get_or_init(|| {
        DROP_RIEUL_OBJECT_CONTRASTS
            .iter()
            .map(|&(_, transitive)| {
                let entry = PredicateEntry::new(
                    transitive,
                    PredicatePos::Verb,
                    LexicalAlternation::Regular,
                );
                generate_predicate_branches(&entry).expect("valid dictionary predicate")
            })
            .collect()
    });
    forms[index].iter().any(|form| {
        text.strip_prefix(form.anchor.as_ref()).is_some_and(|tail| {
            if tail.is_empty() {
                return accepts(&form.rule_path, &[]);
            }
            verify_predicate_continuation(form.continuation, form.pos, &form.anchor, tail)
                .is_some_and(|ending| {
                    ending.token_end == text.len() && accepts(&form.rule_path, &ending.rule_path)
                })
        })
    })
}

fn has_nominal_quotative_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let (CandidateConsumption::PredicateContinuation { pos, .. }
    | CandidateConsumption::StructuralPredicateEnding { pos, .. }) = branch.consumption
    else {
        return false;
    };
    let core = &candidate.verified.core;
    if pos == kfind_morph::PredicatePos::Copula {
        return false;
    }
    let Some(suffix) = haystack
        .get(core.end..candidate.consumed.end)
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
    else {
        return false;
    };
    if !suffix.starts_with(['라', 'ᄅ'])
        || !["라고", "라고요", "라는"]
            .iter()
            .any(|ending| suffix.nfc().eq(ending.chars()))
        || !is_boundary_before(haystack, core.start)
    {
        return false;
    }
    haystack
        .get(core.clone())
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .is_some_and(|nominal| {
            resolver.has_exact_nominal_surface(&nominal.nfc().collect::<String>())
        })
        && follows_predicate_adnominal(haystack, core.start, resolver)
}

fn has_adverb_instead_of_hao_final_u(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    if !candidate
        .suffix_rules
        .last()
        .is_some_and(|rule| rule.as_str() == "ending.hao-final-u")
        || !is_boundary_before(haystack, span.start)
        || !context::normalized_token(haystack, span.clone())
            .is_some_and(|word| resolver.has_exact_adverb_surface(&word))
    {
        return false;
    }
    let previous = context::previous_word(haystack, span.start);
    if previous
        .as_deref()
        .is_some_and(|word| resolver.has_object_marked_nominal(word))
    {
        return false;
    }
    context::next_word_on_line(haystack, span.end).is_some_and(|(end, next)| {
        (next.ends_with("이다")
            && is_sentence_end_after(haystack, end)
            && resolver.has_final_copula_after_nominal(&next))
            || resolver.has_independent_final_predicate(&next)
            || (resolver.has_adjective_adnominal_surface(&next)
                && has_adnominal_argument_on_line(haystack, end, resolver))
            || (previous.as_deref().is_some_and(|word| {
                context::next_word_on_line(haystack, end).is_some_and(|(_, noun)| {
                    resolver.has_copular_adnominal_frame(word, &next, &noun)
                })
            }))
            || (resolver.has_exact_predicate_connective_path(
                &next,
                kfind_morph::PredicatePosSet::one(PredicatePos::Adjective),
            ) && context::next_word_on_line(haystack, end).is_some())
            || (has_direct_quote_with_irago(haystack, span.start, end)
                && resolver.has_jeok_nominal_derivation(&next))
    })
}

fn has_adnominal_argument_on_line(
    haystack: &[u8],
    end: usize,
    resolver: &ConstraintResolver,
) -> bool {
    let Some((end, nominal)) = context::next_word_on_line(haystack, end) else {
        return false;
    };
    let is_argument = |end, head: &str| {
        resolver.has_subject_marked_nominal(head)
            || (resolver.has_object_marked_nominal(head)
                && context::next_word_on_line(haystack, end).is_some_and(|(_, predicate)| {
                    resolver.has_independent_final_predicate(&predicate)
                        || resolver.has_complete_connective_path(&predicate)
                }))
    };
    is_argument(end, &nominal)
        || ((resolver.has_whole_determiner(&nominal)
            || resolver.has_exact_nominal_surface(&nominal))
            && context::next_word_on_line(haystack, end)
                .is_some_and(|(end, head)| is_argument(end, &head)))
}

fn has_direct_quote_with_irago(haystack: &[u8], start: usize, end: usize) -> bool {
    next_character_with_end(haystack, end).is_some_and(|(after_quote, close)| {
        matches!(
            (previous_character(haystack, start), close),
            (Some('"'), '"') | (Some('\''), '\'') | (Some('“'), '”') | (Some('‘'), '’')
        ) && bounded_surrounding_token_span(
            haystack,
            after_quote..after_quote,
            MAX_CONSUMPTION_BYTES,
        )
        .ok()
        .and_then(|span| context::normalized_token(haystack, span))
        .is_some_and(|word| word.starts_with("이라고"))
    })
}

fn has_competing_hao_connective(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let CandidateConsumption::PredicateContinuation {
        continuation,
        pos,
        source_positions,
        ..
    } = branch.consumption
    else {
        return false;
    };
    let respectful = candidate
        .suffix_rules
        .last()
        .is_some_and(|rule| rule.as_str() == "ending.hao-respectful-connective");
    let contracted_aoeo = continuation == kfind_morph::ContinuationState::AOrEo
        && candidate.consumed == candidate.verified.core
        && ["오", "ᄋ"]
            .iter()
            .any(|syllable| haystack[candidate.consumed.end..].starts_with(syllable.as_bytes()));
    if !respectful && !contracted_aoeo {
        return false;
    }
    let whole = surrounding_token_span(haystack, candidate.verified.core.clone());
    if candidate.verified.core.start != whole.start {
        return false;
    }
    if !respectful
        && !haystack
            .get(candidate.consumed.end..whole.end)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .is_some_and(|tail| tail.nfc().eq("오면".chars()) || tail.nfc().eq("오니".chars()))
    {
        return false;
    }
    let Some(token) = haystack
        .get(whole)
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
    else {
        return false;
    };
    let normalized = token.nfc().collect::<String>();
    let core_len = token[..candidate.verified.core.len()]
        .nfc()
        .map(char::len_utf8)
        .sum();
    resolver.has_extended_predicate_prefix_path(
        &normalized,
        core_len,
        source_positions | kfind_morph::PredicatePosSet::one(pos),
        DEFAULT_LATTICE_NODE_LIMIT,
    )
}

fn has_hago_predicate_frame(
    haystack: &[u8],
    token: &Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    let Some(surface) = context::normalized_token(haystack, token.clone()) else {
        return false;
    };
    let Some(stem) = surface
        .strip_suffix("고요")
        .or_else(|| surface.strip_suffix('고'))
    else {
        return false;
    };
    let previous = context::previous_word(haystack, token.start);
    let next = context::next_word(haystack, token.end);
    (previous.as_deref().is_some_and(|word| {
        resolver.has_object_marked_nominal(word) || resolver.has_negative_connective_host(word)
    }) || next.as_deref().is_some_and(|word| {
        word.starts_with('있') && resolver.has_exact_non_copula_predicate_surface("있")
    })) && resolver.has_exact_action_predicate_surface(stem)
        || (previous
            .as_deref()
            .is_some_and(|word| resolver.has_subject_marked_nominal(word))
            || next
                .as_deref()
                .is_some_and(|word| resolver.has_subject_marked_nominal(word)))
            && resolver.has_exact_adjective_surface(stem)
}
