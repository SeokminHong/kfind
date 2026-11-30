use std::{ops::Range, sync::LazyLock};

use kfind_morph::{
    CoarsePos, ConstraintResolver, ParticleVerifier, verify_copula_surface_after_nominal,
};
use kfind_query::{AtomPlan, CandidateProgram};

use crate::boundary::{
    bounded_surrounding_token_span, is_boundary_after, is_boundary_before, is_sentence_end_after,
    next_character_with_end, previous_character,
};

use super::{ExecutedCandidate, MAX_CONSUMPTION_BYTES, context, starts_prose_clause};

static PARTICLES: LazyLock<ParticleVerifier> = LazyLock::new(ParticleVerifier::default);

pub(super) fn rejects_counting_conflict(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    let Some(surface) = haystack.get(span.clone()) else {
        return false;
    };
    let is_hana = ["하나", "하나", "하나", "하나"]
        .iter()
        .any(|form| surface == form.as_bytes());
    let is_han = candidate.verified.core == *span
        && (surface == "한".as_bytes() || surface == "한".as_bytes());
    let is_year = ["해", "해"].iter().any(|year| {
        surface.strip_prefix(year.as_bytes()).is_some_and(|tail| {
            tail.is_empty() || tail == "면".as_bytes() || tail == "면".as_bytes()
        })
    });
    if !(is_han || is_hana || is_year) || !is_boundary_before(haystack, span.start) {
        return false;
    }
    let mut analyses = branch.origins.iter().map(|origin| {
        let analysis = &atom.analyses[usize::from(origin.analysis_index)];
        (analysis.coarse_pos, analysis.lemma.as_ref())
    });
    let Some(analysis) = analyses.next() else {
        return false;
    };
    if !analyses.all(|other| other == analysis) {
        return false;
    }
    if is_year {
        return analysis == (CoarsePos::Verb, "하다")
            && is_boundary_after(haystack, span.end)
            && context::previous_word_on_line(haystack, span.start).is_some_and(
                |(previous_start, previous)| {
                    previous == "한"
                        && context::normalized_token(haystack, span.clone()).is_some_and(|unit| {
                            has_duration_bound(haystack, previous_start, span.end, &unit, resolver)
                        })
                },
            );
    }
    if is_hana {
        return analysis == (CoarsePos::Verb, "하다")
            && is_boundary_after(haystack, span.end)
            && context::next_word_on_line(haystack, span.end).is_some_and(|(_, next)| {
                ConstraintResolver::has_purchase_inflection(&next)
                    || ConstraintResolver::has_grant_inflection(&next)
            })
            && context::previous_word_on_line(haystack, span.start).is_some_and(
                |(_, previous)| {
                    let noun = previous
                        .strip_suffix("이나")
                        .or_else(|| previous.strip_suffix(['을', '를', '나']))
                        .unwrap_or(&previous);
                    let particle = &previous[noun.len()..];
                    // The focus particle can precede the count in 가게나 하나 내주다
                    // (NIKL 322608), even when the noun can also take 하다.
                    (matches!(particle, "나" | "이나")
                        && resolver.has_exact_nominal_surface(noun)
                        && PARTICLES.verify_exact(noun, particle).is_some())
                        || (!resolver.is_attested_do_object(noun)
                            && (resolver.has_exact_noun_with_optional_particles(&previous)
                                || resolver.has_object_marked_nominal(&previous)))
                },
            );
    }
    if !is_boundary_after(haystack, span.end) {
        return analysis == (CoarsePos::Determiner, "한")
            && has_conjunctive_adverb_at_clause_start(haystack, span, resolver);
    }
    let Some((next_end, next)) = context::next_word_on_line(haystack, span.end) else {
        return false;
    };
    let previous = context::previous_word_with_start(haystack, span.start);
    if analysis == (CoarsePos::Noun, "한")
        && !previous.as_ref().is_some_and(|(start, modifier)| {
            !haystack[*start..span.start]
                .iter()
                .any(|byte| matches!(byte, b'\r' | b'\n'))
                && (resolver.has_predicate_adnominal_surface(modifier)
                    || resolver.has_adnominal_dependent_noun(modifier, "한")
                    || resolver.has_whole_determiner(modifier)
                    || resolver.has_nominal_genitive_surface(modifier))
        })
        && (has_duration_bound(haystack, span.start, next_end, &next, resolver)
            || (starts_prose_clause(haystack, span.start)
                && has_elapsed_duration_modifier(haystack, next_end, &next, resolver)))
    {
        return true;
    }
    if analysis == (CoarsePos::Verb, "하다") {
        // -쯤 can modify the count without ruling out an adnominal predicate.
        let approximate_frequency = next.strip_prefix("번").is_some_and(|tail| {
            tail.starts_with("쯤")
                && resolver.has_counted_unit_approximation("번", tail, "한")
                && !has_adnominal_do_object(haystack, span.start, resolver)
        });
        if approximate_frequency
            || has_duration_bound(haystack, span.start, next_end, &next, resolver)
            || has_action_count_per_interval(
                haystack,
                span.start,
                next_end,
                &next,
                previous
                    .as_ref()
                    .map(|(start, word)| (*start, word.as_ref())),
                resolver,
            )
        {
            return true;
        }
        // The approximate determiner precedes another number and its unit (KRDict 73278).
        let has_unit = |count: &str, unit: &str| {
            resolver.has_inflected_counted_unit(count, unit)
                || unit.char_indices().skip(1).any(|(split, _)| {
                    resolver.has_counted_unit_approximation(&unit[..split], &unit[split..], count)
                })
        };
        let digit_end = next.bytes().take_while(u8::is_ascii_digit).count();
        let has_quantity = (digit_end != 0
            && digit_end < next.len()
            && has_unit(&next[..digit_end], &next[digit_end..]))
            || context::next_word_on_line(haystack, next_end)
                .is_some_and(|(_, unit)| has_unit(&next, &unit));
        if has_quantity
            && !previous.as_ref().is_some_and(|(start, word)| {
                !haystack[*start..span.start]
                    .iter()
                    .any(|byte| matches!(byte, b'\r' | b'\n'))
                    && (resolver.has_exact_adverb_surface(word)
                        || resolver.has_object_marked_nominal(word)
                        || resolver.has_subject_marked_nominal(word)
                        || resolver.has_topic_marked_nominal(word)
                        || resolver.has_nominal_oblique(word))
            })
        {
            return true;
        }
    }
    let Some((previous_start, previous)) = previous else {
        return false;
    };
    match analysis {
        (CoarsePos::Verb, "하다") if matches!(previous.as_ref(), "단" | "오직") => {
            // 한정 표현 뒤의 수 관형사와 단위 명사가 뒤 체언의 수량을 지정한다.
            // https://krdict.korean.go.kr/kor/dicSearch/SearchView?ParaWordNo=29733
            next.strip_suffix('의')
                .is_some_and(|unit| resolver.has_standalone_counted_unit("한", unit))
                && context::next_word_on_line(haystack, next_end).is_some_and(|(_, next)| {
                    next.strip_suffix('만')
                        .is_some_and(|host| resolver.has_exact_nominal_surface(host))
                })
        }
        (CoarsePos::Verb, "하다") | (CoarsePos::Noun, "한") if previous == "중" => {
            let Some((group_start, group)) =
                context::previous_word_with_start(haystack, previous_start)
            else {
                return false;
            };
            let prior = context::previous_word(haystack, group_start);
            if resolver.has_same_partitive_counter(&group, prior.as_deref(), &next) {
                return true;
            }
            let group = group.strip_suffix('들').unwrap_or(&group);
            !prior.is_some_and(|word| {
                resolver.has_subject_marked_nominal(&word)
                    || resolver.has_object_marked_nominal(&word)
            }) && ((resolver.is_person_nominal(group)
                && (resolver.has_inflected_counted_unit("한", &next)
                    || resolver.has_counted_unit_with_copula("한", &next)))
                || (resolver.is_spatial_nominal(group)
                    && resolver.has_counted_place_surface("한", &next)))
        }
        (CoarsePos::Verb, "하다") => {
            if haystack[previous_start..span.start]
                .iter()
                .any(|byte| matches!(byte, b'\r' | b'\n'))
            {
                return false;
            }
            if resolver.has_predicate_adnominal_surface(&previous)
                && !resolver.has_exact_nominal_surface(&previous)
                && !resolver.has_object_marked_nominal(&previous)
                && resolver.has_independent_nominal_head(&next)
            {
                return true;
            }
            if !(previous.ends_with('는') || resolver.has_adjective_adnominal_surface(&previous))
                || !resolver.has_adnominal_dependent_noun(&previous, "한")
            {
                return false;
            }
            if resolver.has_exact_nominal_surface(&next) {
                return resolver.has_exact_adverb_surface(&next)
                    && context::next_word_on_line(haystack, next_end).is_some_and(
                        |(_, predicate)| resolver.has_independent_final_predicate(&predicate),
                    );
            }
            resolver.has_exact_adverb_surface(&next)
                || resolver.has_adjective_adnominal_surface(&next)
                || resolver.has_complete_connective_path(&next)
        }
        (CoarsePos::Determiner, "한") => {
            previous.ends_with('로')
                && resolver.has_nominal_oblique(&previous)
                && context::previous_word(haystack, previous_start)
                    .is_some_and(|object| resolver.has_object_marked_nominal(&object))
                && !resolver.has_inflected_counted_unit("한", &next)
                && !resolver.has_counted_place_surface("한", &next)
                && (resolver.has_subject_marked_nominal(&next)
                    || resolver.has_topic_marked_nominal(&next)
                    || resolver.has_independent_nominal_head(&next)
                        && context::next_word_on_line(haystack, next_end).is_some_and(
                            |(_, head)| {
                                resolver.has_subject_marked_nominal(&head)
                                    || resolver.has_topic_marked_nominal(&head)
                            },
                        ))
        }
        _ => false,
    }
}

fn has_elapsed_duration_modifier(
    haystack: &[u8],
    count_end: usize,
    count: &str,
    resolver: &ConstraintResolver,
) -> bool {
    let unit_end = if resolver.has_attached_duration_measure(count) {
        count_end
    } else {
        let Some((end, unit)) = context::next_word_on_line(haystack, count_end) else {
            return false;
        };
        if !resolver.has_duration_suffix_host(&unit, Some(count), true) {
            return false;
        }
        end
    };
    // 되다 takes an elapsed period (KRDict 89858); the relative needs a nominal head.
    context::next_word_on_line(haystack, unit_end).is_some_and(|(end, predicate)| {
        ConstraintResolver::has_doeda_inflection(&predicate)
            && resolver.has_predicate_adnominal_surface(&predicate)
            && context::next_word_on_line(haystack, end)
                .is_some_and(|(_, head)| resolver.has_independent_nominal_head(&head))
    })
}

fn has_adnominal_do_object(haystack: &[u8], start: usize, resolver: &ConstraintResolver) -> bool {
    context::previous_matching_word_on_line(haystack, start, |_, word| {
        !(resolver.has_subject_marked_nominal(word)
            || (!resolver.has_complete_connective_path(word)
                && (context::has_unmarked_adverbial_modifier(word, resolver)
                    || resolver.has_nominal_oblique(word))))
    })
    .is_some_and(|(_, word)| {
        resolver.has_object_marked_nominal(&word)
            || (resolver.is_attested_do_object(&word)
                && !resolver.has_complete_connective_path(&word))
    })
}

fn has_duration_bound(
    haystack: &[u8],
    start: usize,
    unit_end: usize,
    text: &str,
    resolver: &ConstraintResolver,
) -> bool {
    let unit = text
        .strip_suffix("이면")
        .or_else(|| text.strip_suffix(['면', '이', '가']))
        .unwrap_or(text);
    if !resolver.has_duration_suffix_host(unit, Some("한"), true) {
        return false;
    }
    let ending = &text[unit.len()..];
    let Some((end, word)) = context::next_word_on_line(haystack, unit_end) else {
        return false;
    };
    // 정도 gives an approximate amount (KRDict 70876), and 넘다 takes a time
    // bound (64524).
    let measures_duration = match (ending, word.as_ref()) {
        ("", "정도에") => true,
        ("", "정도") => {
            context::next_word_on_line(haystack, end).is_some_and(|(_, next)| next == "만에")
        }
        ("" | "이" | "가", "조금" | "약간" | "좀") => {
            (ending.is_empty() || PARTICLES.verify_exact(unit, ending).is_some())
                && context::next_word_on_line(haystack, end).is_some_and(|(_, next)| next == "넘게")
                && resolver.has_connective_after_predicate("넘", "게")
        }
        // The sufficiency construction uses a conditional amount (KRDict 89858).
        ("이면" | "면", _) => {
            (is_sentence_end_after(haystack, end) || haystack.get(end) == Some(&b'\''))
                && unit
                    .chars()
                    .last()
                    .is_some_and(|last| verify_copula_surface_after_nominal(last, ending))
                && ConstraintResolver::has_doeda_inflection(&word)
        }
        _ => false,
    };
    if !measures_duration || resolver.is_attested_do_object(unit) {
        return false;
    }
    // In 수리를 해 한 달, the object already belongs to the completed connective.
    if context::previous_word_on_line(haystack, start).is_some_and(|(at, word)| {
        word == "해"
            && ConstraintResolver::has_do_inflection_with_ending(&word, &["ending.aoeo"])
            && context::previous_non_adverb_on_line(haystack, at, resolver)
                .is_some_and(|object| resolver.has_object_marked_nominal(&object))
    }) {
        return true;
    }
    !context::previous_non_adverb_on_line(haystack, start, resolver).is_some_and(|object| {
        resolver.has_object_marked_nominal(&object) || resolver.is_attested_do_object(&object)
    })
}

fn has_action_count_per_interval(
    haystack: &[u8],
    start: usize,
    next_end: usize,
    next: &str,
    previous: Option<(usize, &str)>,
    resolver: &ConstraintResolver,
) -> bool {
    let participant = |word: &str| {
        resolver.has_topic_marked_nominal(word) || resolver.has_subject_marked_nominal(word)
    };
    // Heroes III 설명서에서 라운드와 턴은 행동 횟수를 적용하는 차례다.
    let interval = |word: &str| {
        word.strip_suffix('에').is_some_and(|unit| {
            matches!(unit, "턴" | "라운드") || resolver.has_standalone_counted_unit("한", unit)
        }) && resolver.has_nominal_oblique(word)
    };
    let interval_end = if interval(next) {
        if !previous.is_some_and(|(at, word)| {
            !haystack[at..start]
                .iter()
                .any(|byte| matches!(byte, b'\r' | b'\n'))
                && participant(word)
        }) {
            return false;
        }
        next_end
    } else {
        if !participant(next) {
            return false;
        }
        let Some((count_end, _)) =
            context::next_word_on_line(haystack, next_end).filter(|(_, word)| word == "한")
        else {
            return false;
        };
        let Some((end, _)) =
            context::next_word_on_line(haystack, count_end).filter(|(_, word)| interval(word))
        else {
            return false;
        };
        if !starts_prose_clause(haystack, start)
            && !previous.is_some_and(|(at, word)| {
                word == "같이" && has_version_comparison(haystack, at, resolver)
            })
        {
            return false;
        }
        end
    };
    let Some((end, _)) = context::next_word_on_line(haystack, interval_end)
        .filter(|(_, word)| matches!(word.as_ref(), "단" | "오직"))
    else {
        return false;
    };
    let Some((end, count)) = context::next_word_on_line(haystack, end) else {
        return false;
    };
    let Some((end, _)) = context::next_word_on_line(haystack, end).filter(|(_, word)| {
        word.strip_suffix('의')
            .is_some_and(|unit| resolver.has_standalone_counted_unit(&count, unit))
    }) else {
        return false;
    };
    let Some((end, _)) = context::next_word_on_line(haystack, end).filter(|(_, word)| {
        word.strip_suffix('만')
            .is_some_and(|host| resolver.has_exact_nominal_surface(host))
    }) else {
        return false;
    };
    context::next_word_on_line(haystack, end).is_some_and(|(end, modifier)| {
        context::next_word_on_line(haystack, end).is_some_and(|(end, possibility)| {
            resolver.has_possibility_nominal(&modifier, &possibility)
                && context::next_word_on_line(haystack, end)
                    .is_some_and(|(_, state)| resolver.has_final_possibility_predicate(&state))
        })
    })
}

fn has_version_comparison(
    haystack: &[u8],
    comparison_at: usize,
    resolver: &ConstraintResolver,
) -> bool {
    let Some((mut at, comparison)) = context::previous_word_on_line(haystack, comparison_at) else {
        return false;
    };
    let Some(version) = comparison.strip_suffix(['와', '과']) else {
        return false;
    };
    let name = version.trim_end_matches(|ch: char| ch.is_ascii_digit());
    if name.is_empty() || name.len() == version.len() {
        return false;
    }
    while matches!(previous_character(haystack, at), Some(' ' | '\t')) {
        at -= 1;
    }
    let Some(comma @ (',' | '，')) = previous_character(haystack, at) else {
        return false;
    };
    let limit = at.saturating_sub(MAX_CONSUMPTION_BYTES);
    at -= comma.len_utf8();
    let mut following = None;
    while let Some((start, word)) = context::previous_word_on_line(haystack, at) {
        if start < limit {
            break;
        }
        if word.strip_suffix('에').is_some_and(|earlier| {
            earlier != version
                && earlier.strip_prefix(name).is_some_and(|number| {
                    !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
                })
        }) && following
            .as_deref()
            .is_some_and(|word| resolver.has_predicate_adnominal_analysis(word))
        {
            return true;
        }
        at = start;
        following = Some(word);
    }
    false
}

fn has_conjunctive_adverb_at_clause_start(
    haystack: &[u8],
    span: &Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    if !starts_prose_clause(haystack, span.start) {
        return false;
    }
    let Ok(whole) = bounded_surrounding_token_span(haystack, span.clone(), MAX_CONSUMPTION_BYTES)
    else {
        return false;
    };
    let Some((after_comma, ',' | '，')) = next_character_with_end(haystack, whole.end) else {
        return false;
    };
    if !context::normalized_token(haystack, whole)
        .is_some_and(|word| resolver.has_exact_conjunctive_adverb(&word))
    {
        return false;
    }
    let limit = after_comma.saturating_add(MAX_CONSUMPTION_BYTES);
    let mut at = after_comma;
    while let Some((end, word)) = context::next_word_on_line(haystack, at) {
        if end > limit {
            break;
        }
        if resolver.has_topic_marked_nominal(&word)
            || resolver.has_subject_marked_nominal(&word)
            || (at != after_comma && matches!(word.as_ref(), "이후" | "이전"))
        {
            return true;
        }
        if !resolver.has_complete_nominal_surface(&word)
            && !(word.ends_with(['과', '와'])
                && resolver.has_nominal_with_optional_particles(&word))
        {
            break;
        }
        at = end;
    }
    false
}
