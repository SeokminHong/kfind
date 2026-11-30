use std::{borrow::Cow, ops::Range};

use kfind_morph::{
    CoarsePos, ConstraintResolver, PredicatePos, PredicatePosSet,
    verify_copula_surface_after_nominal,
};
use kfind_query::{AtomPlan, CandidateConsumption, CandidateProgram};
use unicode_normalization::UnicodeNormalization;

use crate::{
    boundary::{
        bounded_surrounding_token_span, is_boundary_after, is_boundary_before,
        is_sentence_end_after, next_character_with_end, previous_character, surrounding_token_span,
    },
    morph::valid_utf8_prefix,
};

use super::{ExecutedCandidate, MAX_CONSUMPTION_BYTES, context, has_counted_unit_copula_ending};

const COMPARATIVE_ADVERBS: &[(&str, &str)] =
    include!("../../../../../../data/rules/krdict-comparative-adverbs.rs");
const COMPARATIVE_DEGREE_MODIFIERS: &[&str] =
    include!("../../../../../../data/rules/krdict-comparative-degree-modifiers.rs");

const COUNT_TOTAL_COMPONENTS: &[(&str, &str)] =
    include!("../../../../../../data/rules/nikl-count-total-components.rs");

pub(super) fn has_calendar_day_noun_frame(
    haystack: &[u8],
    span: &Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    if !matches!(haystack.get(span.clone()), Some(text)
        if text == "날".as_bytes() || text == "날".as_bytes())
        || !is_boundary_before(haystack, span.start)
        || !is_boundary_after(haystack, span.end)
    {
        return false;
    }
    let Some((_, modifier)) = context::previous_word_on_line(haystack, span.start) else {
        return false;
    };
    // 한국어기초사전 날 (62254)의 어느 날, 같은 날, 시민의 날.
    if let Some((after, boundary)) = next_character_with_end(haystack, span.end) {
        if matches!(boundary, ',' | '，') && matches!(modifier.as_ref(), "어느" | "같은") {
            return true;
        }
        if matches!(boundary, '\'' | '"' | '’' | '”')
            && resolver.has_nominal_genitive_surface(&modifier)
            && context::has_quoted_host(haystack, after)
        {
            return true;
        }
    }
    modifier == "같은"
        && context::next_word_on_line(haystack, span.end).is_some_and(|(_, event)| {
            event.strip_suffix(['도', '만']).is_some_and(|name| {
                resolver.is_scheduled_nominal(name)
                    && !resolver.has_exact_proper_name_surface(name)
                    && resolver.has_nominal_focus_particle_tail(&event[name.len()..])
            })
        })
}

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

pub(super) fn has_parenthesized_currency_modifier(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if candidate.consumed != *core
        || !matches!(
            branch.consumption,
            CandidateConsumption::NominalParticleChain { .. }
        )
    {
        return false;
    }
    let Some(opener @ ('(' | '（')) = previous_character(haystack, core.start) else {
        return false;
    };
    if !context::normalized_token(haystack, core.clone())
        .is_some_and(|word| ConstraintResolver::is_quantity_modifier(&word))
    {
        return false;
    }
    let opener_start = core.start - opener.len_utf8();
    let closer = if opener == '(' { ')' } else { '）' };
    let Some(right) = haystack.get(core.end..) else {
        return false;
    };
    let right = valid_utf8_prefix(&right[..right.len().min(MAX_CONSUMPTION_BYTES)]);
    let Some((amount, _)) = right.split_once(closer) else {
        return false;
    };
    if !amount.starts_with([' ', '\t']) || amount.contains(['\r', '\n']) {
        return false;
    }
    let amount_end = core.end + amount.len();
    let Some(converted) = context::normalized_token(haystack, core.end..amount_end) else {
        return false;
    };
    let Some(converted_unit) = resolver.currency_counter_suffix(&converted) else {
        return false;
    };
    let Some((unit_start, original)) = context::previous_word_on_line(haystack, opener_start)
    else {
        return false;
    };
    let Some(original_unit) = resolver.currency_counter_suffix(&original) else {
        return false;
    };
    if original_unit == converted_unit
        || !converted
            .strip_suffix(converted_unit)
            .is_some_and(|count| is_currency_count(count.trim()))
    {
        return false;
    }
    let count_start = if original == original_unit {
        let Some((start, _)) = context::previous_word_on_line(haystack, unit_start) else {
            return false;
        };
        start
    } else {
        unit_start
    };
    // Postposed parentheses explain the preceding amount (NIKL FAQ 8881).
    number_start(haystack, count_start).is_some_and(|start| {
        context::normalized_token(haystack, start..opener_start).is_some_and(|amount| {
            amount
                .trim_end()
                .strip_suffix(original_unit)
                .is_some_and(|count| is_currency_count(count.trim_end()))
        })
    })
}

pub(super) fn has_counted_quantity_after(
    haystack: &[u8],
    first_end: usize,
    first: &str,
    resolver: &ConstraintResolver,
) -> bool {
    let accepts_unit = |count: &str, unit: &str| {
        resolver.has_inflected_counted_unit(count, unit)
            || resolver.has_duration_suffix_host(unit, Some(count), true)
            || unit.char_indices().skip(1).any(|(split, _)| {
                resolver.has_counted_unit_approximation(&unit[..split], &unit[split..], count)
            })
    };
    let digit_end = first.bytes().take_while(u8::is_ascii_digit).count();
    (digit_end != 0
        && digit_end < first.len()
        && accepts_unit(&first[..digit_end], &first[digit_end..]))
        || context::next_word_on_line(haystack, first_end)
            .is_some_and(|(_, unit)| accepts_unit(first, &unit))
}

fn is_currency_count(text: &str) -> bool {
    let is_digits = |word: &str| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_digit());
    let is_number = |word| {
        is_digits(word)
            || ConstraintResolver::is_mixed_cardinal(word)
            || word
                .split_once('.')
                .is_some_and(|(integer, fraction)| is_digits(integer) && is_digits(fraction))
    };
    if is_number(text) {
        return true;
    }
    if text.is_empty()
        || text
            .split_once('.')
            .is_some_and(|(_, fraction)| fraction.contains(','))
        || text
            .split(|ch: char| !ch.is_ascii_digit() && ch != ',')
            .any(|run| {
                run.split_once(',').is_some_and(|(first, rest)| {
                    first.len() > 3
                        || first.is_empty()
                        || rest.split(',').any(|group| group.len() != 3)
                })
            })
    {
        return false;
    }
    let mut pieces = text.split_ascii_whitespace().peekable();
    let mut compact = String::with_capacity(text.len());
    while let Some(piece) = pieces.next() {
        if pieces.peek().is_some() && !piece.ends_with(['만', '억', '조', '경', '해']) {
            return false;
        }
        compact.extend(piece.chars().filter(|&ch| ch != ','));
    }
    is_number(&compact)
}

pub(super) fn has_quantity_nominal_conflict(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) {
        return false;
    }
    let core = &candidate.verified.core;
    let starts_word = is_boundary_before(haystack, core.start);
    if starts_word && is_boundary_after(haystack, core.end) {
        return false;
    }
    let Some(host) = context::normalized_token(haystack, core.clone()) else {
        return false;
    };
    if !starts_word && !ConstraintResolver::is_quantity_approximation_suffix(&host) {
        return false;
    }
    let Ok(whole) = bounded_surrounding_token_span(haystack, core.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    let (unit_start, unit) = if !starts_word
        && context::normalized_token(haystack, core.end..whole.end)
            .is_some_and(|tail| resolver.has_quantity_approximation_particle_tail(&tail))
    {
        let Some(unit) = context::normalized_token(haystack, whole.start..core.start) else {
            return false;
        };
        (whole.start, unit)
    } else if starts_word
        && context::normalized_token(haystack, whole.clone())
            .is_some_and(|token| resolver.has_comparative_nominal_expansion(&token, &host))
    {
        let preceding = context::previous_word_on_line(haystack, whole.start);
        if has_symbolic_measure_before(haystack, whole.start, preceding.as_ref()) {
            return true;
        }
        let Some(preceding) = preceding else {
            return false;
        };
        preceding
    } else {
        return false;
    };
    let count = context::previous_word_on_line(haystack, unit_start).map(|(_, count)| count);
    resolver.has_quantity_amount(&unit, count.as_deref())
        || (starts_word
            && resolver.has_whole_determiner(&unit)
            && (context::next_word_on_line(haystack, whole.end).is_some_and(|(_, next)| {
                let adjectives = PredicatePosSet::one(PredicatePos::Adjective);
                resolver.has_exact_predicate_connective_path(&next, adjectives)
                    || resolver.has_derived_predicate_connective_surface(&next, adjectives)
            }) || count.is_some_and(|argument| {
                resolver.has_object_marked_nominal(&argument)
                    || resolver.has_subject_marked_nominal(&argument)
                    || resolver.has_topic_marked_nominal(&argument)
            })))
}

pub(super) fn has_object_before_han_and_final_copula(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    matches!(haystack.get(core.clone()), Some(surface)
        if surface == "한".as_bytes() || surface == "한".as_bytes())
        && *core == candidate.consumed
        && !branch.origins.is_empty()
        && branch.origins.iter().all(|origin| {
            atom.analyses
                .get(usize::from(origin.analysis_index))
                .is_some_and(|analysis| analysis.coarse_pos == CoarsePos::Determiner)
        })
        && is_boundary_before(haystack, core.start)
        && is_boundary_after(haystack, core.end)
        && context::previous_word(haystack, core.start)
            .is_some_and(|object| resolver.has_object_marked_nominal(&object))
        && context::next_word_with_end(haystack, core.end).is_some_and(|(end, predicate)| {
            is_sentence_end_after(haystack, end)
                && resolver.has_final_copula_after_nominal(&predicate)
                && !resolver.has_exact_nominal_surface(&predicate)
        })
}

pub(super) fn has_counted_unit_copula(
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
    if pos == kfind_morph::PredicatePos::Copula
        || !has_counted_unit_copula_ending(haystack, core.end..candidate.consumed.end)
        || !is_boundary_before(haystack, core.start)
    {
        return false;
    }
    let Some(previous) = context::previous_word(haystack, core.start) else {
        return false;
    };
    haystack
        .get(core.clone())
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .is_some_and(|unit| {
            resolver.has_counted_unit_frame(&previous, &unit.nfc().collect::<String>())
        })
}

pub(super) fn has_spaced_dictionary_numeric_unit(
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
    let span = &candidate.consumed;
    if pos == PredicatePos::Copula
        || !is_boundary_before(haystack, span.start)
        || !is_boundary_after(haystack, span.end)
    {
        return false;
    }
    context::previous_word_with_start(haystack, span.start).is_some_and(|(start, previous)| {
        previous.bytes().all(|byte| byte.is_ascii_digit())
            && !haystack[start + previous.len()..span.start]
                .iter()
                .any(|byte| matches!(byte, b'\r' | b'\n'))
            && context::normalized_token(haystack, span.clone())
                .is_some_and(|token| resolver.has_complete_dictionary_numeric_unit_path(&token))
    })
}

pub(super) fn has_elapsed_measure_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    let consumed = &candidate.consumed;
    if (branch.anchor.as_ref() != "만".as_bytes()
        && branch.anchor.as_ref() != "\u{1106}\u{1161}\u{11ab}".as_bytes())
        || !candidate
            .suffix_rules
            .first()
            .is_some_and(|rule| matches!(rule.as_str(), "particle.locative" | "particle.genitive"))
        || !branch.origins.iter().all(|origin| {
            atom.analyses
                .get(usize::from(origin.analysis_index))
                .is_some_and(|analysis| analysis.coarse_pos == kfind_morph::CoarsePos::Numeral)
        })
        || !is_boundary_before(haystack, core.start)
        || !is_boundary_after(haystack, consumed.end)
    {
        return false;
    }
    context::previous_word_with_start(haystack, core.start).is_some_and(|(start, measure)| {
        let count = context::previous_word(haystack, start);
        resolver.has_elapsed_measure(&measure, count.as_deref())
    })
}

pub(super) fn has_quantifying_adverb_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    if (branch.anchor.as_ref() != "불과".as_bytes()
        && branch.anchor.as_ref() != "\u{1107}\u{116e}\u{11af}\u{1100}\u{116a}".as_bytes())
        || *core != candidate.consumed
        || !is_boundary_before(haystack, core.start)
        || !is_boundary_after(haystack, core.end)
        || !branch.origins.iter().all(|origin| {
            atom.analyses
                .get(usize::from(origin.analysis_index))
                .is_some_and(|analysis| analysis.coarse_pos == kfind_morph::CoarsePos::Noun)
        })
    {
        return false;
    }
    context::next_word_with_end(haystack, core.end).is_some_and(|(end, next)| {
        let unit = context::next_word(haystack, end);
        resolver.has_quantity_expression(&next, unit.as_deref())
    })
}

pub(super) fn has_postnominal_count_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    if branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            origin
                .rule_path
                .last()
                .is_some_and(|rule| matches!(rule.as_str(), "ending.aoeo" | "ending.connective-ji"))
        })
        || candidate.suffix_rules.iter().any(|rule| {
            !rule.as_str().starts_with("particle.") && rule.as_str() != "structural.ending-path"
        })
        || !is_boundary_before(haystack, candidate.consumed.start)
    {
        return false;
    }
    let span = surrounding_token_span(haystack, candidate.consumed.clone());
    let Some((mut next_end, mut first)) = context::next_word_on_line(haystack, span.end) else {
        return false;
    };
    if ConstraintResolver::is_quantity_modifier(&first) {
        let Some(next) = context::next_word_on_line(haystack, next_end) else {
            return false;
        };
        (next_end, first) = next;
    }
    let second = context::next_word_on_line(haystack, next_end);
    let complete_aoeo = span == candidate.consumed
        && branch.origins.iter().all(|origin| {
            origin
                .rule_path
                .last()
                .is_some_and(|rule| rule.as_str() == "ending.aoeo")
        });
    (resolver.has_postnominal_object_count(&first, second.as_ref().map(|(_, word)| word.as_ref()))
        || second.is_some_and(|(end, second)| {
            ConstraintResolver::split_counter_quantity(&first, &second).is_some_and(|count| {
                context::next_word_on_line(haystack, end).is_some_and(|(_, unit)| {
                    resolver.has_postnominal_object_count(count, Some(&unit))
                })
            })
        }))
        && context::normalized_token(haystack, span).is_some_and(|token| {
            resolver.has_exact_noun_with_optional_particles(&token)
                && !resolver.has_predicate_adnominal_surface(&token)
        })
        && !context::previous_word(haystack, candidate.consumed.start).is_some_and(|word| {
            resolver.has_object_marked_nominal(&word)
                || (complete_aoeo && resolver.has_nominal_oblique(&word))
        })
}

pub(super) fn has_comparative_adverb_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let Some(&(lemma, _)) = COMPARATIVE_ADVERBS.iter().find(|(nfc, nfd)| {
        branch.anchor.as_ref() == nfc.as_bytes() || branch.anchor.as_ref() == nfd.as_bytes()
    }) else {
        return false;
    };
    let core = &candidate.verified.core;
    if !matches!(
        branch.consumption,
        CandidateConsumption::NominalParticleChain { .. }
    ) || *core != candidate.consumed
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            let analysis = &atom.analyses[usize::from(origin.analysis_index)];
            analysis.coarse_pos == CoarsePos::Noun && analysis.lemma.as_ref() == lemma
        })
        || !is_boundary_before(haystack, core.start)
        || !is_boundary_after(haystack, core.end)
    {
        return false;
    }
    let Some((next_end, next)) = context::next_word_on_line(haystack, core.end) else {
        return false;
    };
    if lemma == "더"
        && matches!(next.as_ref(), "이상" | "이상은")
        && !matches!(
            previous_character(haystack, core.start),
            Some('"' | '\'' | '“' | '‘' | '〈' | '《' | '<')
        )
        && has_negated_degree_phrase(haystack, core.start, next_end, resolver)
    {
        return true;
    }
    let adnominal = resolver.has_adjective_adnominal_surface(&next);
    let nominal_rival = resolver.has_exact_nominal_surface(&next);
    if !nominal_rival
        && context::previous_word_on_line(haystack, core.start)
            .is_some_and(|(_, word)| COMPARATIVE_DEGREE_MODIFIERS.contains(&word.as_ref()))
        && (resolver.has_exact_adverb_surface(&next)
            || resolver.has_adjective_change_of_state(&next)
            || ((adnominal
                || resolver.has_exact_predicate_ending_path(&next, PredicatePos::Adjective))
                && !resolver.has_exact_predicate_ending_path(&next, PredicatePos::Verb)))
    {
        return true;
    }
    let mut measured_adverb_homograph = false;
    let previous = context::previous_matching_word_on_line(haystack, core.start, |start, word| {
        if !resolver.has_exact_adverb_surface(word) {
            return true;
        }
        measured_adverb_homograph =
            measured_subject_start(haystack, start, word, resolver).is_some();
        measured_adverb_homograph
    });
    let preceding_subject = previous.as_ref().is_some_and(|(start, word)| {
        (resolver.has_subject_marked_nominal(word) && !nominal_rival)
            || ((measured_adverb_homograph
                || measured_subject_start(haystack, *start, word, resolver).is_some())
                && (!nominal_rival
                    || (adnominal
                        && context::next_word_on_line(haystack, next_end).is_some_and(
                            |(_, head)| resolver.has_nominal_with_optional_particles(&head),
                        ))))
    });
    ((has_marked_comparison_participants(haystack, core.start, resolver) || preceding_subject)
        && (adnominal
            || resolver.has_exact_predicate_ending_path(&next, PredicatePos::Adjective)
            || resolver.has_final_adjective_by_ending(&next)
            || (preceding_subject && resolver.has_adjective_change_of_state(&next))))
        || (previous.is_some_and(|(_, word)| resolver.has_object_marked_nominal(&word))
            && (resolver.has_independent_final_verb_with_object(&next)
                || resolver.has_accusative_verb_connective(&next)))
}

fn has_negated_degree_phrase(
    haystack: &[u8],
    degree_start: usize,
    mut at: usize,
    resolver: &ConstraintResolver,
) -> bool {
    let marked_subject = |word: &str| {
        resolver.has_subject_marked_nominal(word) || resolver.has_topic_marked_nominal(word)
    };
    let mut subject = context::previous_word_on_line(haystack, degree_start)
        .is_some_and(|(_, word)| marked_subject(&word));
    let limit = degree_start.saturating_add(MAX_CONSUMPTION_BYTES);
    while let Some((end, word)) = context::next_word_on_line(haystack, at) {
        if end > limit {
            break;
        }
        if subject
            && word.ends_with('지')
            && context::has_negative_connective_frame(haystack, end, &word, resolver)
        {
            return true;
        }
        subject |= marked_subject(&word);
        if !resolver.has_nominal_with_optional_particles(&word)
            && !resolver.has_exact_adverb_surface(&word)
            && !word.strip_suffix('고').is_some_and(|stem| {
                resolver.has_exact_non_copula_predicate_surface(stem)
                    || stem
                        .strip_suffix('하')
                        .is_some_and(|noun| resolver.has_complete_nominal_surface(noun))
            })
        {
            break;
        }
        at = end;
    }
    false
}

pub(super) fn has_concessive_particle_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> bool {
    if !(branch.consumption.composes_copula_host()
        || matches!(
            branch.consumption,
            CandidateConsumption::PredicateContinuation {
                pos: PredicatePos::Copula,
                ..
            } | CandidateConsumption::StructuralPredicateEnding {
                pos: PredicatePos::Copula,
                ..
            }
        ))
    {
        return false;
    }
    let span = surrounding_token_span(haystack, candidate.verified.core.clone());
    if candidate.consumed.end != span.end {
        return false;
    }
    let Some(token) = context::normalized_token(haystack, span.clone()) else {
        return false;
    };
    let Some(host) = token
        .strip_suffix("이라도")
        .or_else(|| token.strip_suffix("라도"))
    else {
        return false;
    };
    if !resolver.has_complete_nominal_surface(host)
        || context::has_preceding_subject_or_topic(haystack, span.start, resolver)
    {
        return false;
    }
    let Some((end, count)) = context::next_word_on_line(haystack, span.end) else {
        return false;
    };
    if is_sentence_end_after(haystack, end)
        && ConstraintResolver::has_propositive_do_inflection(&count)
        && resolver.is_attested_do_object(host)
    {
        return true;
    }
    let Some((end, unit)) = context::next_word_on_line(haystack, end) else {
        return false;
    };
    resolver.has_postnominal_object_count(&count, Some(&unit))
        && context::next_word_on_line(haystack, end).is_some_and(|(end, verb)| {
            is_sentence_end_after(haystack, end) && resolver.has_final_verb_after_object(&verb)
        })
}

pub(super) fn has_quoted_name_instead_of_degree(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let Some(&(word, _)) = COMPARATIVE_ADVERBS.iter().find(|(nfc, nfd)| {
        branch.anchor.as_ref() == nfc.as_bytes() || branch.anchor.as_ref() == nfd.as_bytes()
    }) else {
        return false;
    };
    let core = &candidate.verified.core;
    if *core != candidate.consumed
        || !is_boundary_before(haystack, core.start)
        || branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)].coarse_pos == CoarsePos::Adverb
        })
    {
        return false;
    }
    let Some((end, name)) = context::next_word_on_line(haystack, core.end) else {
        return false;
    };
    if !resolver.has_exact_nominal_surface(word)
        || !resolver.has_unambiguous_proper_name_surface(&name)
    {
        return false;
    }
    let Some((_, close)) = next_character_with_end(haystack, end) else {
        return false;
    };
    let open = match close {
        '>' => '<',
        '〉' => '〈',
        '》' => '《',
        '’' => '‘',
        '”' => '“',
        '\'' | '"' => close,
        _ => return false,
    };
    let limit = core
        .start
        .saturating_sub(crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let mut before = core.start;
    while before > limit {
        let Some(character) = previous_character(haystack, before) else {
            break;
        };
        if character == open {
            return true;
        }
        if character == close || matches!(character, '\r' | '\n' | '.' | '!' | '?') {
            break;
        }
        before -= character.len_utf8();
    }
    false
}

fn has_marked_comparison_participants(
    haystack: &[u8],
    end: usize,
    resolver: &ConstraintResolver,
) -> bool {
    let limit = end.saturating_sub(crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let mut before = end;
    let mut subject = false;
    let mut comparison = false;
    while let Some((start, word)) = context::previous_word_with_start(haystack, before) {
        if start < limit
            || haystack[start..before]
                .iter()
                .any(|byte| matches!(byte, b'\r' | b'\n'))
        {
            return false;
        }
        let mut preceding = start;
        if !comparison
            && word
                .strip_suffix("보다")
                .or_else(|| word.strip_suffix("보다는"))
                .is_some_and(|nominal| resolver.has_complete_nominal_surface(nominal))
        {
            comparison = true;
        } else if !subject
            && let Some(subject_start) = resolver
                .has_subject_marked_nominal(&word)
                .then_some(start)
                .or_else(|| measured_subject_start(haystack, start, &word, resolver))
        {
            subject = true;
            preceding = subject_start;
        } else if !(resolver.has_quantity_expression(&word, None)
            || ((resolver.has_exact_adverb_surface(&word)
                || ((subject || comparison) && resolver.has_predicate_adnominal_surface(&word)))
                && !resolver.has_exact_nominal_surface(&word)))
        {
            return false;
        }
        if subject && comparison {
            return true;
        }
        before = preceding;
    }
    false
}

fn measured_subject_start(
    haystack: &[u8],
    start: usize,
    word: &str,
    resolver: &ConstraintResolver,
) -> Option<usize> {
    let host = word.strip_suffix(['이', '가'])?;
    let particle = &word[host.len()..];
    measured_quantity_start(haystack, start, host, |unit| {
        resolver.has_nominative_numeric_unit(unit, particle)
    })
}

fn has_symbolic_measure_before(
    haystack: &[u8],
    comparison_start: usize,
    preceding: Option<&(usize, Cow<'_, str>)>,
) -> bool {
    let (start, host) = if let Some((start, host)) = preceding {
        (*start, host.as_ref())
    } else {
        let mut end = comparison_start;
        while let Some(character) = previous_character(haystack, end) {
            if matches!(character, '\r' | '\n') || comparison_start - end > MAX_CONSUMPTION_BYTES {
                return false;
            }
            if !character.is_whitespace() {
                break;
            }
            end -= character.len_utf8();
        }
        if end == comparison_start {
            return false;
        }
        (end, "")
    };
    measured_quantity_start(
        haystack,
        start,
        host,
        ConstraintResolver::is_symbolic_numeric_unit,
    )
    .is_some()
}

fn measured_quantity_start(
    haystack: &[u8],
    start: usize,
    host: &str,
    accepts_unit: impl FnOnce(&str) -> bool,
) -> Option<usize> {
    let (start, host) = if let Some(symbol) = previous_character(haystack, start).filter(|&ch| {
        (host.is_empty() && matches!(ch, '%' | '％' | '℃' | '\u{3300}'..='\u{33ff}'))
            || (host == "C" && ch == '°')
    }) {
        let symbol_start = start - symbol.len_utf8();
        let symbol_text = std::str::from_utf8(&haystack[symbol_start..start]).ok()?;
        if previous_character(haystack, symbol_start)
            .is_some_and(|ch| ch.is_ascii_alphabetic() || matches!(ch, 'µ' | 'μ'))
            && let Some((offset, prefix)) =
                context::previous_word_with_start(haystack, symbol_start)
        {
            (offset, Cow::Owned(format!("{prefix}{symbol_text}{host}")))
        } else {
            let unit = if host.is_empty() { symbol_text } else { "°C" };
            (symbol_start, Cow::Borrowed(unit))
        }
    } else if host.is_empty() {
        return None;
    } else {
        (start, Cow::Borrowed(host))
    };
    let digit_end = host.bytes().take_while(u8::is_ascii_digit).count();
    let unit = &host[digit_end..];
    let unit = if unit
        .chars()
        .any(|ch| matches!(ch, '％' | '℃' | '\u{3300}'..='\u{33ff}'))
    {
        Cow::Owned(unit.nfkc().collect::<String>())
    } else {
        Cow::Borrowed(unit)
    };
    if !accepts_unit(&unit) {
        return None;
    }
    if digit_end != 0 {
        return number_start(haystack, start);
    }
    let (count_start, count) = context::previous_word_with_start(haystack, start)?;
    if !count.bytes().all(|byte| byte.is_ascii_digit())
        || haystack[count_start..start]
            .iter()
            .any(|byte| matches!(byte, b'\r' | b'\n'))
    {
        return None;
    }
    number_start(haystack, count_start)
}

fn number_start(haystack: &[u8], mut start: usize) -> Option<usize> {
    let limit = start.saturating_sub(crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    while start > limit && matches!(haystack[start - 1], b'.' | b',') {
        let group_end = start - 1;
        let preceding_digits = haystack[limit..group_end]
            .iter()
            .rev()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if preceding_digits == 0 {
            break;
        }
        start = group_end - preceding_digits;
    }
    is_boundary_before(haystack, start).then_some(start)
}
