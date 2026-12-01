use std::ops::Range;

use kfind_morph::{
    CoarsePos, ConstraintResolver, FinePos, ParticleVerifier, is_syntax_line_break,
    verify_copula_surface_after_nominal,
};
use kfind_query::{AtomPlan, CandidateConsumption, CandidateDecision, CandidateProgram};
use unicode_general_category::{GeneralCategory, get_general_category};

use crate::boundary::{
    bounded_surrounding_token_span, is_boundary_after, is_token_character, next_character_with_end,
    previous_character,
};

use super::super::{context, valid_utf8_suffix};

pub(super) fn rejects(
    haystack: &[u8],
    span: &Range<usize>,
    core: &Range<usize>,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    particles: &ParticleVerifier,
) -> bool {
    let Some(close) = previous_character(haystack, span.start) else {
        return false;
    };
    let enclosure = match close {
        ')' => Some(('(', true)),
        ']' => Some(('[', true)),
        '`' => Some((close, false)),
        '%' | '％' => None,
        _ => match quote_opener(close) {
            Some(open) => Some((open, false)),
            None => return false,
        },
    };
    let ends_word = is_boundary_after(haystack, span.end);
    if (!ends_word && !enclosure.is_some_and(|(_, supplement)| supplement))
        || (matches!(branch.consumption, CandidateConsumption::Anchor)
            && matches!(branch.decision, CandidateDecision::Boundary(_)))
        || !branch.origins.iter().all(|origin| {
            let analysis = &atom.analyses[usize::from(origin.analysis_index)];
            analysis.fine_pos != FinePos::Copula
                && matches!(
                    analysis.coarse_pos,
                    CoarsePos::Noun
                        | CoarsePos::Pronoun
                        | CoarsePos::Numeral
                        | CoarsePos::Determiner
                        | CoarsePos::Adverb
                        | CoarsePos::Verb
                        | CoarsePos::Adjective
                )
        })
    {
        return false;
    }
    let suffix_span = if ends_word {
        span.clone()
    } else {
        let Ok(whole) = bounded_surrounding_token_span(
            haystack,
            span.clone(),
            crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes,
        ) else {
            return false;
        };
        whole
    };
    let Some(suffix) = context::normalized_token(haystack, suffix_span) else {
        return false;
    };
    let Some((open, supplement)) = enclosure else {
        return previous_character(haystack, span.start - close.len_utf8()).is_some_and(
            |character| get_general_category(character) == GeneralCategory::DecimalNumber,
        ) && (particles.verify_exact("퍼센트", &suffix).is_some()
            || (matches!(
                branch.consumption,
                CandidateConsumption::NominalParticleChain { .. }
            ) && context::normalized_token(haystack, core.clone())
                .is_some_and(|core| ConstraintResolver::is_quantity_approximation_suffix(&core))
                && ConstraintResolver::has_complete_quantity_approximation(&suffix)));
    };
    let backtick = close == '`';
    let quotative = !supplement && !backtick && suffix == "고";
    let explicit_copula = !ends_word && supplement && suffix.starts_with('이');
    let possible_particle = ends_word
        && particles
            .model()
            .allomorphs
            .iter()
            .any(|form| suffix.starts_with(form.surface.as_ref()));
    if !(quotative || explicit_copula || possible_particle) {
        return false;
    }
    let end = if backtick {
        span.start
    } else {
        span.start - close.len_utf8()
    };
    let left = valid_utf8_suffix(&haystack[..end]);
    let line = left.rsplit(['\r', '\n']).next().unwrap_or_default();
    let line_start_visible = line.len() < left.len() || left.len() == end;
    let enclosure = if backtick {
        paired_backtick_contents(line)
            .filter(|_| {
                if line_start_visible {
                    return true;
                }
                let prefix = &haystack[..end - left.len()];
                // The missing bytes cannot start or escape a delimiter in the retained line.
                !prefix.ends_with(b"\\")
                    && memchr::memrchr3(b'`', b'\r', b'\n', prefix)
                        .is_none_or(|index| prefix[index] != b'`')
            })
            .map(|enclosed| ("", enclosed))
    } else {
        let opener = if open == '"' && line_start_visible {
            paired_ascii_double_quote_opener(line)
        } else {
            matching_opener(line, open, close)
        };
        opener.map(|opener| (&line[..opener], &line[opener + open.len_utf8()..]))
    };
    let Some((before, enclosed)) = enclosure else {
        return false;
    };
    if !enclosed.chars().any(is_token_character) {
        return false;
    }
    if quotative
        || (explicit_copula
            && before.chars().next_back().is_some_and(|last| {
                is_token_character(last) && verify_copula_surface_after_nominal(last, &suffix)
            }))
    {
        return true;
    }
    let tail = enclosed.trim_end_matches([')', ']']);
    possible_particle
        && ((supplement && verifies_after(before, &suffix, particles))
            || verifies_after(tail, &suffix, particles)
            || before_trailing_supplement(enclosed)
                .is_some_and(|host| verifies_after(host, &suffix, particles)))
}

pub(super) fn rejects_quoted_determiner_prefix(
    haystack: &[u8],
    core: &Range<usize>,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
    particles: &ParticleVerifier,
) -> bool {
    if branch.origins.is_empty()
        || !branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)].coarse_pos == CoarsePos::Determiner
        })
        || is_boundary_after(haystack, core.end)
    {
        return false;
    }
    let Some(open @ ('〈' | '《' | '「' | '『' | '“' | '‘' | '\'' | '"')) =
        previous_character(haystack, core.start)
    else {
        return false;
    };
    let max_bytes = crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes;
    let Ok(word) = bounded_surrounding_token_span(haystack, core.clone(), max_bytes) else {
        return false;
    };
    let Some((end, close)) = next_character_with_end(haystack, word.end) else {
        return false;
    };
    if quote_opener(close) != Some(open) || is_boundary_after(haystack, end) {
        return false;
    }
    let Ok(suffix) = bounded_surrounding_token_span(haystack, end..end, max_bytes) else {
        return false;
    };
    context::normalized_token(haystack, word).is_some_and(|word| {
        !resolver.has_whole_determiner(&word)
            && context::normalized_token(haystack, suffix)
                .is_some_and(|suffix| particles.verify_exact(&word, &suffix).is_some())
    })
}

fn quote_opener(close: char) -> Option<char> {
    match close {
        '〉' => Some('〈'),
        '》' => Some('《'),
        '」' => Some('「'),
        '』' => Some('『'),
        '”' => Some('“'),
        '’' => Some('‘'),
        '\'' | '"' => Some(close),
        _ => None,
    }
}

pub(super) fn enclosing_direct_quote(
    haystack: &[u8],
    clause: Range<usize>,
    close_end: usize,
    close: char,
) -> Option<Range<usize>> {
    if !matches!(close, '”' | '’' | '"') {
        return None;
    }
    let prefix = valid_utf8_suffix(&haystack[..clause.end]);
    let line = prefix.rsplit(is_syntax_line_break).next()?;
    let line_start = clause.end - line.len();
    let opening_offset = if close == '"' {
        if line.len() == prefix.len() && prefix.len() != clause.end {
            return None;
        }
        paired_ascii_double_quote_opener(line)?
    } else {
        matching_opener(line, quote_opener(close)?, close)?
    };
    let opener = line_start + opening_offset;
    (opener < clause.start).then_some(opener..close_end)
}

fn paired_ascii_double_quote_opener(line: &str) -> Option<usize> {
    memchr::memrchr(b'"', line.as_bytes()).filter(|&index| {
        memchr::memrchr_iter(b'"', &line.as_bytes()[..index])
            .count()
            .is_multiple_of(2)
    })
}

fn paired_backtick_contents(line: &str) -> Option<&str> {
    let mut cursor = 0;
    while let Some(mut opener) = next_backtick_run(line, cursor) {
        cursor = opener.end;
        let before = &line[..opener.start];
        if !(before.len() - before.trim_end_matches('\\').len()).is_multiple_of(2) {
            opener.start += 1;
        }
        if opener.is_empty() {
            continue;
        }
        let mut search = opener.end;
        while let Some(closer) = next_backtick_run(line, search) {
            search = closer.end;
            if closer.len() != opener.len() {
                continue;
            }
            if closer.end == line.len() {
                let enclosed = &line[opener.end..closer.start];
                return Some(
                    enclosed
                        .strip_prefix(' ')
                        .and_then(|text| text.strip_suffix(' '))
                        .unwrap_or(enclosed),
                );
            }
            cursor = closer.end;
            break;
        }
    }
    None
}

fn next_backtick_run(line: &str, from: usize) -> Option<Range<usize>> {
    let start = from + memchr::memchr(b'`', &line.as_bytes()[from..])?;
    let end = line.len() - line[start..].trim_start_matches('`').len();
    Some(start..end)
}

fn before_trailing_supplement(enclosed: &str) -> Option<&str> {
    let close = enclosed.chars().next_back()?;
    let open = match close {
        ')' => '(',
        ']' => '[',
        _ => return None,
    };
    let start = matching_opener(&enclosed[..enclosed.len() - close.len_utf8()], open, close)?;
    Some(&enclosed[..start])
}

fn matching_opener(line: &str, open: char, close: char) -> Option<usize> {
    if open == close {
        let index = line.rfind(open)?;
        return line[..index]
            .chars()
            .next_back()
            .is_none_or(|character| !is_token_character(character))
            .then_some(index);
    }
    let mut nested = 0;
    for (index, character) in line.char_indices().rev() {
        if character == close {
            nested += 1;
        } else if character == open {
            if nested == 0 {
                return Some(index);
            }
            nested -= 1;
        }
    }
    None
}

fn verifies_after(host: &str, suffix: &str, particles: &ParticleVerifier) -> bool {
    host.chars().next_back().is_some_and(is_token_character)
        && context::normalized_token(host.as_bytes(), 0..host.len())
            .is_some_and(|normalized| particles.verify_exact(&normalized, suffix).is_some())
}
