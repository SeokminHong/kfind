use std::{borrow::Cow, sync::LazyLock};

use kfind_morph::{CoarsePos, ConstraintResolver, ParticleVerifier};
use kfind_query::{AtomPlan, CandidateConsumption, CandidateProgram};

use crate::boundary::{
    is_boundary_after, is_boundary_before, next_character_with_end, previous_character,
};

use super::{ExecutedCandidate, MAX_CONSUMPTION_BYTES, context, starts_prose_clause};

mod permission;

static PARTICLES: LazyLock<ParticleVerifier> = LazyLock::new(ParticleVerifier::default);
const DIRECTIVES: &[&str] = include!("../../../../../../data/rules/krdict-directive-refusal.rs");

pub(super) fn has_demonstrative_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    let anchor = branch.anchor.as_ref();
    if (anchor != "이".as_bytes() && anchor != "이".as_bytes())
        || !matches!(
            branch.consumption,
            CandidateConsumption::NominalParticleChain { .. }
        )
        || branch.origins.is_empty()
        || !is_boundary_before(haystack, span.start)
        || !is_boundary_after(haystack, span.end)
    {
        return false;
    }
    let Some(word) = context::normalized_token(haystack, span.clone()) else {
        return false;
    };
    if word == "이" {
        return branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)].coarse_pos == CoarsePos::Pronoun
        }) && has_demonstrative_nominal_group(haystack, span.end, resolver);
    }
    if !matches!(word.as_ref(), "이들" | "이에" | "이를")
        || !branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)].coarse_pos == CoarsePos::Noun
        })
    {
        return false;
    }
    // 이들 refers to people before their title or role (KRDict 27527).
    if word == "이들" {
        return context::next_word_on_line(haystack, span.end).is_some_and(|(_, person)| {
            person.char_indices().rev().any(|(start, character)| {
                let (noun, tail) = person.split_at(start + character.len_utf8());
                resolver.is_person_nominal(noun)
                    && (tail.is_empty() || PARTICLES.verify_exact(noun, tail).is_some())
            })
        });
    }
    if word == "이를" {
        return previous_word_before_optional_comma(haystack, span.start).is_some_and(
            |(start, predicate)| {
                context::previous_word_on_line(haystack, start).is_some_and(|(_, object)| {
                    has_issued_directive(&object, &predicate, resolver)
                        && has_refused_directive(haystack, span.end)
                }) || permission::has_named_action_before_permission(
                    haystack, start, &predicate, span.end, resolver,
                )
            },
        );
    }
    starts_prose_clause(haystack, span.start)
        && (has_successor_frame(haystack, span.end, resolver)
            || has_directive_frame(haystack, span.end, resolver)
            || permission::has_reported_action_topic(haystack, span.end, resolver))
}

fn has_demonstrative_nominal_group(
    haystack: &[u8],
    at: usize,
    resolver: &ConstraintResolver,
) -> bool {
    let Some((end, modifier)) = context::next_word_on_line(haystack, at) else {
        return false;
    };
    // In 이 같은 상황, 이 modifies the noun phrase (NIKL 320908).
    if modifier == "같은" {
        return resolver.has_adjective_adnominal_surface(&modifier)
            && context::next_word_on_line(haystack, end)
                .is_some_and(|(_, noun)| resolver.has_nominal_with_optional_particles(&noun));
    }
    modifier.len() >= 2
        && modifier.bytes().all(|byte| byte.is_ascii_uppercase())
        && context::next_word_on_line(haystack, end).is_some_and(|(end, nominal)| {
            resolver.has_nominal_genitive_surface(&nominal)
                && context::next_word_on_line(haystack, end).is_some_and(|(_, head)| {
                    resolver.has_subject_marked_nominal(&head)
                        || resolver.has_topic_marked_nominal(&head)
                })
        })
}

fn previous_word_before_optional_comma(
    haystack: &[u8],
    mut at: usize,
) -> Option<(usize, Cow<'_, str>)> {
    while matches!(previous_character(haystack, at), Some(' ' | '\t')) {
        at -= 1;
    }
    if let Some(comma @ (',' | '，')) = previous_character(haystack, at) {
        at -= comma.len_utf8();
    }
    context::previous_word_on_line(haystack, at)
}

fn has_successor_frame(haystack: &[u8], at: usize, resolver: &ConstraintResolver) -> bool {
    let person_genitive = |at| {
        let (end, person) = context::next_word_on_line(haystack, at)?;
        let noun = person.strip_suffix('의')?;
        (resolver.is_person_nominal(noun.strip_suffix('들').unwrap_or(noun))
            && resolver.has_nominal_genitive_surface(&person))
        .then_some(end)
    };
    let Some((end, _)) =
        context::next_word_on_line(haystack, at).filter(|(_, word)| word == "따라")
    else {
        return false;
    };
    next_word_after_optional_comma(haystack, end)
        .filter(|(_, word)| word == "이들")
        .and_then(|(end, _)| person_genitive(end))
        .and_then(|end| context::next_word_on_line(haystack, end))
        .is_some_and(|(_, head)| {
            // 후임 takes a role or its previous holder (KRDict 87530).
            let nominal = if head.starts_with("후임자") {
                "후임자"
            } else {
                "후임"
            };
            head.strip_prefix(nominal).is_some_and(|tail| {
                tail.is_empty() || PARTICLES.verify_exact(nominal, tail).is_some()
            })
        })
}

fn has_directive_frame(haystack: &[u8], at: usize, resolver: &ConstraintResolver) -> bool {
    let Some((mut end, subject)) = context::next_word_on_line(haystack, at) else {
        return false;
    };
    if !resolver.has_subject_marked_nominal(&subject)
        && !resolver.has_topic_marked_nominal(&subject)
    {
        return false;
    }
    let limit = at.saturating_add(MAX_CONSUMPTION_BYTES);
    let mut previous = subject;
    while let Some((next, word)) = context::next_word_on_line(haystack, end) {
        if next > limit {
            break;
        }
        if has_issued_directive(&previous, &word, resolver) {
            return next_word_after_optional_comma(haystack, next).is_some_and(|(end, pronoun)| {
                pronoun == "이를" && has_refused_directive(haystack, end)
            });
        }
        if !resolver.has_nominal_with_optional_particles(&word) {
            break;
        }
        end = next;
        previous = word;
    }
    false
}

fn has_issued_directive(object: &str, delivery: &str, resolver: &ConstraintResolver) -> bool {
    let Some(inflection) = delivery
        .strip_prefix("하달")
        .or_else(|| delivery.strip_prefix("전달"))
    else {
        return false;
    };
    object.strip_suffix(['을', '를']).is_some_and(|noun| {
        DIRECTIVES.contains(&noun)
            && resolver.has_object_marked_nominal(object)
            && ConstraintResolver::has_do_inflection_with_ending(
                inflection,
                &[
                    "ending.connective-jiman",
                    "ending.connective-na",
                    "ending.connective-neunde",
                ],
            )
    })
}

fn has_refused_directive(haystack: &[u8], at: usize) -> bool {
    context::next_word_on_line(haystack, at).is_some_and(|(_, word)| {
        word.strip_prefix("거부")
            .or_else(|| word.strip_prefix("거절"))
            .is_some_and(|inflection| {
                ConstraintResolver::has_do_inflection_with_ending(
                    inflection,
                    &[
                        "ending.connective-go",
                        "ending.connective-jiman",
                        "ending.connective-na",
                        "ending.connective-neunde",
                        "ending.coordinate-myeo",
                        "ending.final-da",
                        "ending.declarative",
                        "ending.polite-declarative",
                        "ending.present-adnominal",
                        "ending.past-adnominal",
                        "ending.future-adnominal",
                    ],
                )
            })
    })
}

fn next_word_after_optional_comma(haystack: &[u8], at: usize) -> Option<(usize, Cow<'_, str>)> {
    let at = match next_character_with_end(haystack, at) {
        Some((after_comma, ',' | '，')) => after_comma,
        _ => at,
    };
    context::next_word_on_line(haystack, at)
}
