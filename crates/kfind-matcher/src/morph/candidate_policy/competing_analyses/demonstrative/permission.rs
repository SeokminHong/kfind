use std::borrow::Cow;

use kfind_morph::{ConstraintResolver, has_final};

use crate::boundary::{
    bounded_surrounding_token_span, is_boundary_after, is_boundary_before, next_character_with_end,
};

use super::{MAX_CONSUMPTION_BYTES, PARTICLES, context, previous_word_before_optional_comma};

include!("../../../../../../../data/rules/krdict-reported-decision-nouns.rs");

// Decomposing a Hangul syllable can triple its UTF-8 length.
const MAX_QUOTATION_BYTES: usize = MAX_CONSUMPTION_BYTES * 3;

pub(super) fn has_reported_action_topic(
    haystack: &[u8],
    at: usize,
    resolver: &ConstraintResolver,
) -> bool {
    let Some((mut end, _)) = context::next_word_on_line(haystack, at)
        .filter(|(_, word)| matches!(word.as_ref(), "대해" | "대하여" | "관해" | "관하여"))
    else {
        return false;
    };
    let limit = end.saturating_add(MAX_QUOTATION_BYTES);
    while let Some((next, word)) = context::next_word_on_line(haystack, end) {
        if next > limit {
            break;
        }
        if (resolver.has_subject_marked_nominal(&word) || resolver.has_topic_marked_nominal(&word))
            && let Some((close, quote)) = quoted_words_after(haystack, next)
        {
            let Some((tail_end, tail)) = quotation_tail(haystack, close) else {
                return false;
            };
            if quote_has_action_permission(&quote, resolver) {
                return has_reporting_verb(haystack, tail_end, &tail);
            }
            let mut words = quote.split_whitespace().rev();
            let evaluates_decision = words
                .next()
                .is_some_and(|head| ASSESSMENT_NOUNS.contains(&head))
                && words.next().is_some_and(|modifier| {
                    resolver.has_adjective_adnominal_surface(modifier)
                        || resolver.has_derived_predicate_adnominal_surface(modifier)
                })
                && words.next().is_some_and(|topic| {
                    topic
                        .strip_suffix(['은', '는'])
                        .is_some_and(|noun| DECISION_NOUNS.contains(&noun))
                        && resolver.has_topic_marked_nominal(topic)
                });
            if !evaluates_decision {
                return false;
            }
            return matches!(tail.as_ref(), "라며" | "이라며")
                && quoted_words_after(haystack, tail_end).is_some_and(|(close, quote)| {
                    quote_has_action_permission(&quote, resolver)
                        && quotation_tail(haystack, close)
                            .is_some_and(|(end, tail)| has_reporting_verb(haystack, end, &tail))
                });
        }
        end = next;
    }
    false
}

fn quotation_tail(haystack: &[u8], close: usize) -> Option<(usize, Cow<'_, str>)> {
    let span =
        bounded_surrounding_token_span(haystack, close..close, MAX_CONSUMPTION_BYTES).ok()?;
    let end = span.end;
    context::normalized_token(haystack, span).map(|tail| (end, tail))
}

fn has_reporting_verb(haystack: &[u8], at: usize, ending: &str) -> bool {
    matches!(ending, "고" | "라고" | "이라고")
        && context::next_word_on_line(haystack, at).is_some_and(|(_, word)| {
            ConstraintResolver::has_do_inflection_with_ending(
                word.strip_prefix("말").unwrap_or(&word),
                &[
                    "ending.final-da",
                    "ending.declarative",
                    "ending.polite-declarative",
                ],
            )
        })
}

fn quoted_words_after(haystack: &[u8], mut at: usize) -> Option<(usize, Cow<'_, str>)> {
    let limit = at.saturating_add(MAX_QUOTATION_BYTES);
    while let Some((end, character)) = next_character_with_end(haystack, at) {
        if !matches!(character, ' ' | '\t') || end > limit {
            break;
        }
        at = end;
    }
    let (start, opening) = next_character_with_end(haystack, at)?;
    let closing = match opening {
        '\'' | '"' => opening,
        '‘' => '’',
        '“' => '”',
        '「' => '」',
        _ => return None,
    };
    let mut at = start;
    while let Some((end, character)) = next_character_with_end(haystack, at) {
        if end > limit || matches!(character, '\n' | '\r') {
            break;
        }
        if character == closing {
            return context::normalized_token(haystack, start..at).map(|text| (end, text));
        }
        at = end;
    }
    None
}

fn quote_has_action_permission(text: &str, resolver: &ConstraintResolver) -> bool {
    let bytes = text.as_bytes();
    text.match_indices("이를").any(|(start, pronoun)| {
        let end = start + pronoun.len();
        is_boundary_before(bytes, start)
            && is_boundary_after(bytes, end)
            && previous_word_before_optional_comma(bytes, start).is_some_and(
                |(previous_start, previous)| {
                    has_named_action_before_permission(
                        bytes,
                        previous_start,
                        &previous,
                        end,
                        resolver,
                    )
                },
            )
    })
}

pub(super) fn has_named_action_before_permission(
    haystack: &[u8],
    previous_start: usize,
    previous: &str,
    object_end: usize,
    resolver: &ConstraintResolver,
) -> bool {
    if !previous.strip_prefix('있').is_some_and(|ending| {
        matches!(ending, "으며" | "고") && resolver.has_connective_after_predicate("있", ending)
    }) {
        return false;
    }
    let Some((permission_end, _)) =
        context::next_word_on_line(haystack, object_end).filter(|(_, word)| {
            word.strip_prefix("허용").is_some_and(|ending| {
                ConstraintResolver::has_do_inflection_with_ending(
                    ending,
                    &["ending.present-adnominal", "ending.future-adnominal"],
                )
            })
        })
    else {
        return false;
    };
    if !context::next_word_on_line(haystack, permission_end).is_some_and(|(_, noun)| {
        noun.strip_prefix("것")
            .is_some_and(|tail| PARTICLES.verify_exact("것", tail).is_some())
    }) {
        return false;
    }
    let Some((start, _)) = context::previous_word_on_line(haystack, previous_start)
        .filter(|(_, subject)| resolver.has_subject_marked_nominal(subject))
    else {
        return false;
    };
    let Some((start, label)) = context::previous_word_on_line(haystack, start) else {
        return false;
    };
    let label_start = match label.as_ref() {
        "용어에" => start,
        "자체에" => {
            let Some((start, _)) =
                context::previous_word_on_line(haystack, start).filter(|(_, word)| word == "용어")
            else {
                return false;
            };
            start
        }
        _ => return false,
    };
    context::previous_word_on_line(haystack, label_start).is_some_and(|(_, term)| {
        let Some(action) = term.strip_suffix("라는") else {
            return false;
        };
        let action = action
            .strip_suffix('이')
            .filter(|base| base.chars().next_back().is_some_and(has_final))
            .or_else(|| {
                action
                    .chars()
                    .next_back()
                    .filter(|last| !has_final(*last))
                    .map(|_| action)
            });
        action.is_some_and(|noun| {
            resolver.is_attested_do_object(noun)
                || noun.char_indices().skip(1).any(|(split, _)| {
                    resolver.is_attested_do_object(&noun[split..])
                        && resolver.has_exact_nominal_surface(&noun[..split])
                })
        })
    })
}
