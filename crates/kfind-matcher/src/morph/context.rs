use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

use kfind_morph::{
    BoundedTokenContext, CandidateSpans, ConstraintDecision, ConstraintResolver, MorphContinuation,
    PreparedStructuralContext, QueryMorphPattern,
};
use kfind_query::{BoundaryPolicy, VerifiedSpan};
use unicode_normalization::{UnicodeNormalization, is_nfc};

use super::PreparedExactTokenGraphs;
use crate::window::{AnalysisWindowRef, nfc_status_and_scalar_count};
use crate::{DEFAULT_ANALYSIS_WINDOW_LIMITS, SearchDiagnostics, is_token_character};

const MAX_PREPARED_CONTEXT_CACHE_ENTRIES: usize = 256;

#[derive(Default)]
pub(super) struct StructuralCache<'a> {
    diagnostics: Option<&'a SearchDiagnostics>,
    windows: HashMap<(usize, usize, bool, bool), Option<PreparedStructuralContextAnalysis<'a>>>,
    prepared_contexts: PreparedStructuralContextCache,
}

impl<'a> StructuralCache<'a> {
    pub(super) fn new(diagnostics: Option<&'a SearchDiagnostics>) -> Self {
        Self {
            diagnostics,
            ..Self::default()
        }
    }

    pub(super) fn clear_windows(&mut self) {
        self.windows.clear();
    }

    pub(super) fn prepare(
        &mut self,
        haystack: &'a [u8],
        window: &Range<usize>,
        core: Range<usize>,
        preparation: StructuralPreparation<'_>,
    ) -> Option<&PreparedStructuralContextAnalysis<'a>> {
        self.windows
            .entry((
                window.start,
                window.end,
                preparation.include_nominal_copula,
                preparation.include_nominal_derivation_predicate,
            ))
            .or_insert_with(|| {
                PreparedStructuralContextAnalysis::extract(
                    haystack,
                    core,
                    preparation,
                    &mut self.prepared_contexts,
                )
            })
            .as_ref()
    }

    pub(super) fn record_unavailable(&self) {
        if let Some(diagnostics) = self.diagnostics {
            diagnostics.record_unavailable();
        }
    }
}

pub(super) fn needs_nominal_derivation(patterns: &[QueryMorphPattern]) -> bool {
    patterns.iter().any(|pattern| {
        pattern.fine_pos.is_nominal()
            && matches!(pattern.continuation, MorphContinuation::NominalParticles)
            && pattern.component_capability.allows_runtime()
    })
}

#[derive(Debug)]
pub(super) struct PreparedStructuralContextAnalysis<'a> {
    current: AnalysisWindowRef<'a>,
    prepared: Arc<PreparedStructuralContext>,
}

#[derive(Default)]
struct PreparedStructuralContextCache {
    fingerprint_builder: RandomState,
    entries: HashMap<u64, Vec<CachedPreparedContext>>,
    entry_count: usize,
}

struct CachedPreparedContext {
    raw_context: Box<[u8]>,
    current: Range<usize>,
    node_limit: usize,
    include_nominal_copula: bool,
    include_nominal_derivation_predicate: bool,
    prepared: Option<Arc<PreparedStructuralContext>>,
}

pub(super) struct StructuralRequest<'a> {
    pub(super) candidate: &'a VerifiedSpan,
    pub(super) anchor: Range<usize>,
    pub(super) consumed: Range<usize>,
    pub(super) patterns: &'a [QueryMorphPattern],
}

pub(super) struct StructuralPreparation<'a> {
    pub(super) resolver: &'a ConstraintResolver,
    pub(super) node_limit: usize,
    pub(super) include_nominal_copula: bool,
    pub(super) include_nominal_derivation_predicate: bool,
    pub(super) prepared_exact_tokens: &'a PreparedExactTokenGraphs,
}

impl<'a> PreparedStructuralContextAnalysis<'a> {
    fn extract(
        haystack: &'a [u8],
        candidate: Range<usize>,
        preparation: StructuralPreparation<'_>,
        prepared_cache: &mut PreparedStructuralContextCache,
    ) -> Option<Self> {
        let StructuralPreparation {
            resolver,
            node_limit,
            include_nominal_copula,
            include_nominal_derivation_predicate,
            prepared_exact_tokens,
        } = preparation;
        let current_span = AnalysisWindowRef::extract_raw_span(
            haystack,
            candidate,
            DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes,
        )
        .ok()?;
        let previous_span = adjacent_token_span(
            haystack,
            current_span.start,
            Direction::Previous,
            DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes,
        )
        .ok()?;
        let next_span = adjacent_token_span(
            haystack,
            current_span.end,
            Direction::Next,
            DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes,
        )
        .ok()?;
        let context_span = previous_span
            .as_ref()
            .map_or(current_span.start, |span| span.start)
            ..next_span.as_ref().map_or(current_span.end, |span| span.end);
        if context_span.len() > DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes {
            return None;
        }
        let raw_context = haystack.get(context_span.clone())?;
        let current_text = std::str::from_utf8(haystack.get(current_span.clone())?).ok()?;
        let relative_current = current_span.start.checked_sub(context_span.start)?
            ..current_span.end.checked_sub(context_span.start)?;
        if let Some(prepared) = prepared_cache.get(
            raw_context,
            &relative_current,
            node_limit,
            include_nominal_copula,
            include_nominal_derivation_predicate,
        ) {
            let current = AnalysisWindowRef::from_raw(
                current_span,
                current_text,
                DEFAULT_ANALYSIS_WINDOW_LIMITS.max_normalized_scalars,
            )
            .ok()?;
            return prepared.map(|prepared| Self { current, prepared });
        }
        let next_separated_by_list_punctuation = next_span.as_ref().is_some_and(|span| {
            std::str::from_utf8(&haystack[current_span.end..span.start])
                .is_ok_and(|separator| separator.contains([',', '·']))
        });
        let context_text = std::str::from_utf8(raw_context).ok()?;
        let (context_is_nfc, scalar_count) = nfc_status_and_scalar_count(context_text);
        if scalar_count > DEFAULT_ANALYSIS_WINDOW_LIMITS.max_normalized_scalars {
            return None;
        }
        let (current, previous, next) = if context_is_nfc {
            let previous = previous_span
                .as_ref()
                .and_then(|span| haystack.get(span.clone()))
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .map(Cow::Borrowed);
            let next = next_span
                .as_ref()
                .and_then(|span| haystack.get(span.clone()))
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .map(Cow::Borrowed);
            (
                AnalysisWindowRef::from_nfc(current_span, current_text),
                previous,
                next,
            )
        } else {
            (
                AnalysisWindowRef::from_raw(
                    current_span,
                    current_text,
                    DEFAULT_ANALYSIS_WINDOW_LIMITS.max_normalized_scalars,
                )
                .ok()?,
                previous_span.and_then(|span| normalized_token(haystack, span)),
                next_span.and_then(|span| normalized_token(haystack, span)),
            )
        };
        let context = BoundedTokenContext {
            previous: previous.as_deref(),
            current: current.normalized(),
            next: next.as_deref(),
            next_separated_by_list_punctuation,
        };
        let prepared = prepared_exact_tokens
            .get_or_prepare(
                current.normalized(),
                include_nominal_copula,
                include_nominal_derivation_predicate,
                resolver,
                node_limit,
            )
            .and_then(|token| {
                resolver
                    .prepare_context_with_token_graph(context, token)
                    .ok()
            })
            .or_else(|| {
                resolver
                    .prepare_context_for_candidate(
                        context,
                        node_limit,
                        include_nominal_copula,
                        include_nominal_derivation_predicate,
                    )
                    .ok()
            })
            .map(Arc::new);
        prepared_cache.insert(
            raw_context,
            relative_current,
            node_limit,
            include_nominal_copula,
            include_nominal_derivation_predicate,
            prepared.clone(),
        );
        prepared.map(|prepared| Self { current, prepared })
    }

    pub(super) fn resolve(
        &self,
        request: StructuralRequest<'_>,
        has_proper_name_subject_frame: impl FnOnce() -> bool,
        preserves_connective_ji: impl FnOnce() -> bool,
    ) -> Option<ConstraintDecision> {
        let core = self
            .current
            .normalized_span(request.candidate.core.clone())?;
        let anchor = self.current.normalized_span(request.anchor)?;
        let consumed = self.current.normalized_span(request.consumed)?;
        let token = 0..self.current.normalized().len();
        let spans = CandidateSpans {
            core,
            anchor,
            consumed,
            token,
        };
        Some(self.prepared.resolve_candidate_with_clause_context(
            spans,
            request.patterns,
            has_proper_name_subject_frame,
            preserves_connective_ji,
        ))
    }

    pub(super) fn has_nominal_copula_host(&self, span: Range<usize>) -> bool {
        self.current
            .normalized_span(span)
            .is_some_and(|span| self.prepared.has_nominal_copula_host(&span))
    }

    pub(super) fn has_unaligned_nominal_prefix_before_connective_ji(
        &self,
        span: Range<usize>,
    ) -> bool {
        self.current.normalized_span(span).is_some_and(|span| {
            self.prepared
                .has_unaligned_nominal_prefix_before_connective_ji(&span)
        })
    }

    pub(super) fn has_unaligned_nominal_prefix_before_connective_go(
        &self,
        span: Range<usize>,
    ) -> bool {
        self.current.normalized_span(span).is_some_and(|span| {
            self.prepared
                .has_unaligned_nominal_prefix_before_connective_go(&span)
        })
    }

    pub(super) fn has_whole_noun_with_unaligned_ge_prefix(&self, span: Range<usize>) -> bool {
        self.current
            .normalized_span(span)
            .is_some_and(|span| self.prepared.has_whole_noun_with_unaligned_ge_prefix(&span))
    }

    pub(super) fn has_compound_nominal_prefix(
        &self,
        span: Range<usize>,
        consumed_particle: bool,
    ) -> bool {
        self.current.normalized_span(span).is_some_and(|span| {
            if consumed_particle {
                self.prepared
                    .has_compound_nominal_prefix_after_partial_particle(&span)
            } else {
                self.prepared.has_bare_compound_nominal_prefix(&span)
            }
        })
    }

    pub(super) fn has_aligned_nominal_prefix_before(
        &self,
        core: Range<usize>,
        consumed: Range<usize>,
        allow_common_noun: bool,
    ) -> bool {
        self.current
            .normalized_span(core)
            .zip(self.current.normalized_span(consumed))
            .is_some_and(|(core, consumed)| {
                (allow_common_noun
                    && self
                        .prepared
                        .has_aligned_nominal_prefix_before(&core, consumed.end))
                    || self
                        .prepared
                        .has_aligned_proper_name_prefix_before(&core, consumed.end)
            })
    }
}

impl PreparedStructuralContextCache {
    fn get(
        &self,
        raw_context: &[u8],
        current: &Range<usize>,
        node_limit: usize,
        include_nominal_copula: bool,
        include_nominal_derivation_predicate: bool,
    ) -> Option<Option<Arc<PreparedStructuralContext>>> {
        let fingerprint = self.fingerprint(
            raw_context,
            current,
            node_limit,
            include_nominal_copula,
            include_nominal_derivation_predicate,
        );
        self.entries.get(&fingerprint).and_then(|entries| {
            entries
                .iter()
                .find(|entry| {
                    entry.raw_context.as_ref() == raw_context
                        && entry.current == *current
                        && entry.node_limit == node_limit
                        && entry.include_nominal_copula == include_nominal_copula
                        && entry.include_nominal_derivation_predicate
                            == include_nominal_derivation_predicate
                })
                .map(|entry| entry.prepared.clone())
        })
    }

    fn insert(
        &mut self,
        raw_context: &[u8],
        current: Range<usize>,
        node_limit: usize,
        include_nominal_copula: bool,
        include_nominal_derivation_predicate: bool,
        prepared: Option<Arc<PreparedStructuralContext>>,
    ) {
        if self.entry_count >= MAX_PREPARED_CONTEXT_CACHE_ENTRIES {
            return;
        }
        let fingerprint = self.fingerprint(
            raw_context,
            &current,
            node_limit,
            include_nominal_copula,
            include_nominal_derivation_predicate,
        );
        self.entries
            .entry(fingerprint)
            .or_default()
            .push(CachedPreparedContext {
                raw_context: raw_context.into(),
                current,
                node_limit,
                include_nominal_copula,
                include_nominal_derivation_predicate,
                prepared,
            });
        self.entry_count += 1;
    }

    fn fingerprint(
        &self,
        raw_context: &[u8],
        current: &Range<usize>,
        node_limit: usize,
        include_nominal_copula: bool,
        include_nominal_derivation_predicate: bool,
    ) -> u64 {
        let mut hasher = self.fingerprint_builder.build_hasher();
        raw_context.hash(&mut hasher);
        current.hash(&mut hasher);
        node_limit.hash(&mut hasher);
        include_nominal_copula.hash(&mut hasher);
        include_nominal_derivation_predicate.hash(&mut hasher);
        hasher.finish()
    }
}

#[derive(Clone, Copy)]
enum Direction {
    Previous,
    Next,
}

fn adjacent_token_span(
    bytes: &[u8],
    at: usize,
    direction: Direction,
    max_raw_bytes: usize,
) -> Result<Option<Range<usize>>, ()> {
    match direction {
        Direction::Previous => {
            let mut end = at;
            while let Some((start, character)) = previous_character(bytes, end)? {
                if matches!(character, '\r' | '\n') || at.saturating_sub(start) > max_raw_bytes {
                    return Ok(None);
                }
                if is_token_character(character) {
                    break;
                }
                end = start;
            }
            let mut start = end;
            while let Some((previous, character)) = previous_character(bytes, start)? {
                if at.saturating_sub(previous) > max_raw_bytes {
                    return Ok(None);
                }
                if !is_token_character(character) {
                    break;
                }
                start = previous;
            }
            Ok((start < end).then_some(start..end))
        }
        Direction::Next => {
            let mut start = at;
            while let Some((end, character)) = next_character(bytes, start)? {
                if matches!(character, '\r' | '\n') || end.saturating_sub(at) > max_raw_bytes {
                    return Ok(None);
                }
                if is_token_character(character) {
                    break;
                }
                start = end;
            }
            let mut end = start;
            while let Some((next, character)) = next_character(bytes, end)? {
                if next.saturating_sub(at) > max_raw_bytes {
                    return Ok(None);
                }
                if !is_token_character(character) {
                    break;
                }
                end = next;
            }
            Ok((start < end).then_some(start..end))
        }
    }
}

pub(super) fn previous_word(bytes: &[u8], at: usize) -> Option<Cow<'_, str>> {
    previous_word_with_start(bytes, at).map(|(_, word)| word)
}

pub(super) fn previous_word_on_line(bytes: &[u8], at: usize) -> Option<(usize, Cow<'_, str>)> {
    let (start, word) = previous_word_with_start(bytes, at)?;
    (!bytes[start..at]
        .iter()
        .any(|byte| matches!(byte, b'\r' | b'\n')))
    .then_some((start, word))
}

pub(super) fn is_locative_pronoun(word: &str) -> bool {
    matches!(word, "여기" | "거기" | "저기" | "어디")
}

pub(super) fn has_connective_go_verb_frame(
    haystack: &[u8],
    whole: &Range<usize>,
    core: &Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    previous_word_with_start(haystack, whole.start).is_some_and(|(start, previous)| {
        resolver.has_object_marked_nominal(&previous)
            || (resolver.has_nominal_oblique(&previous)
                && previous_word(haystack, start)
                    .is_some_and(|object| resolver.has_object_marked_nominal(&object))
                && next_word(haystack, whole.end)
                    .is_some_and(|next| resolver.has_progressive_auxiliary_inflection(&next))
                && normalized_token(haystack, core.clone())
                    .is_some_and(|stem| resolver.has_exact_action_predicate_surface(&stem)))
    })
}

pub(super) fn previous_word_with_start(bytes: &[u8], at: usize) -> Option<(usize, Cow<'_, str>)> {
    let span = adjacent_token_span(
        bytes,
        at,
        Direction::Previous,
        DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes,
    )
    .ok()??;
    let separator = std::str::from_utf8(bytes.get(span.end..at)?).ok()?;
    if !separator.chars().all(char::is_whitespace) {
        return None;
    }
    let start = span.start;
    normalized_token(bytes, span).map(|word| (start, word))
}

pub(super) fn next_word(bytes: &[u8], at: usize) -> Option<Cow<'_, str>> {
    next_word_with_end(bytes, at).map(|(_, word)| word)
}

pub(super) fn previous_non_adverb_on_line<'a>(
    bytes: &'a [u8],
    at: usize,
    resolver: &ConstraintResolver,
) -> Option<Cow<'a, str>> {
    previous_non_adverb_with_start_on_line(bytes, at, resolver).map(|(_, word)| word)
}

pub(super) fn previous_non_adverb_with_start_on_line<'a>(
    bytes: &'a [u8],
    at: usize,
    resolver: &ConstraintResolver,
) -> Option<(usize, Cow<'a, str>)> {
    previous_matching_word_on_line(bytes, at, |_, word| {
        !resolver.has_exact_adverb_surface(word)
    })
}

pub(super) fn previous_matching_word_on_line(
    bytes: &[u8],
    at: usize,
    mut matches: impl FnMut(usize, &str) -> bool,
) -> Option<(usize, Cow<'_, str>)> {
    let limit = at.saturating_sub(DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let mut end = at;
    while let Some((start, word)) = previous_word_with_start(bytes, end) {
        if start < limit
            || bytes[start..end]
                .iter()
                .any(|byte| matches!(byte, b'\r' | b'\n'))
        {
            break;
        }
        if matches(start, &word) {
            return Some((start, word));
        }
        end = start;
    }
    None
}

pub(super) fn has_unmarked_adverbial_modifier(word: &str, resolver: &ConstraintResolver) -> bool {
    (resolver.has_exact_adverb_surface(word) || resolver.has_adjective_ge_adverbial(word))
        && !resolver.has_subject_marked_nominal(word)
        && !resolver.has_object_marked_nominal(word)
        && !resolver.has_topic_marked_nominal(word)
}

pub(super) fn has_direction_argument(word: &str, resolver: &ConstraintResolver) -> bool {
    (word.ends_with(['에', '로', '께']) || word.ends_with("에게") || word.ends_with("한테"))
        && resolver.has_nominal_oblique(word)
        && !resolver.has_exact_nominal_surface(word)
}

pub(super) fn has_causal_gajida_tail(word: &str, resolver: &ConstraintResolver) -> bool {
    word.strip_prefix("가지고")
        .is_some_and(|tail| tail.is_empty() || resolver.has_nominal_focus_particle_tail(tail))
}

pub(super) fn has_quoted_host(haystack: &[u8], after_quote: usize) -> bool {
    let Some(close) = crate::boundary::previous_character(haystack, after_quote) else {
        return false;
    };
    let open = match close {
        '’' => '‘',
        '”' => '“',
        '\'' | '"' => close,
        _ => return false,
    };
    let end = after_quote - close.len_utf8();
    let limit = end.saturating_sub(DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let mut before = end;
    let mut has_content = false;
    while before > limit {
        let Some(character) = crate::boundary::previous_character(haystack, before) else {
            break;
        };
        if character == open {
            return has_content;
        }
        if matches!(character, '\r' | '\n') || character == close {
            break;
        }
        has_content |= !character.is_whitespace();
        before -= character.len_utf8();
    }
    false
}

pub(super) fn has_elapsed_time_frame(
    bytes: &[u8],
    at: usize,
    resolver: &ConstraintResolver,
    particles: &kfind_morph::ParticleVerifier,
) -> bool {
    let Some((end, first)) = next_word_on_line(bytes, at) else {
        return false;
    };
    let Some((second_end, second)) = next_word_on_line(bytes, end) else {
        return false;
    };
    let time_head = |word: &str| {
        word.strip_prefix("시간").is_some_and(|suffix| {
            suffix.is_empty() || particles.verify_exact("시간", suffix).is_some()
        })
    };
    let duration = |word: &str, count: Option<&str>| {
        let subject = word
            .strip_suffix(['이', '가'])
            .filter(|host| particles.verify_exact(host, &word[host.len()..]).is_some());
        let host = subject.unwrap_or(word);
        time_head(word)
            || resolver.has_duration_suffix_host(host, count, false)
            || count.is_none() && resolver.has_attached_duration_measure(host)
    };
    if time_head(&second) && ConstraintResolver::has_elapsed_time_predicate(&first, true) {
        return true;
    }
    (duration(&first, None) && ConstraintResolver::has_elapsed_time_predicate(&second, false))
        || (duration(&second, Some(&first))
            && next_word_on_line(bytes, second_end).is_some_and(|(_, third)| {
                ConstraintResolver::has_elapsed_time_predicate(&third, false)
            }))
}

pub(super) fn has_attached_ji_ending(
    haystack: &[u8],
    token: &Range<usize>,
    ending_end: usize,
    resolver: &ConstraintResolver,
) -> bool {
    let Some(word) = normalized_token(haystack, token.start..ending_end) else {
        return false;
    };
    if resolver.has_exact_nominal_surface(&word) || resolver.has_compound_noun_surface(&word) {
        return false;
    }
    if ending_end < token.end
        && normalized_token(haystack, token.clone()).is_some_and(|whole| {
            resolver.has_exact_nominal_surface(&whole) || resolver.has_compound_noun_surface(&whole)
        })
    {
        return false;
    }
    resolver.has_interrogative_ji_ending(&word)
        || has_negative_connective_frame(haystack, token.end, &word, resolver)
}

pub(super) fn has_negative_connective_frame(
    haystack: &[u8],
    token_end: usize,
    word: &str,
    resolver: &ConstraintResolver,
) -> bool {
    next_word_on_line(haystack, token_end).is_some_and(|(_, next)| {
        kfind_morph::matches_negative_auxiliary_inflection(
            &next,
            kfind_morph::PredicatePos::AuxiliaryVerb,
        ) || kfind_morph::matches_negative_auxiliary_inflection(
            &next,
            kfind_morph::PredicatePos::AuxiliaryAdjective,
        )
    }) && resolver.has_negative_connective_host(word)
}

pub(super) fn has_negative_resultative_frame(
    haystack: &[u8],
    whole: &Range<usize>,
    core_end: usize,
    source_component_only: bool,
    resolver: &ConstraintResolver,
) -> bool {
    let Some(tail) = haystack.get(core_end..whole.end) else {
        return false;
    };
    let suffix = ["지지".as_bytes(), "지지".as_bytes()];
    suffix.into_iter().any(|suffix| {
        tail.ends_with(suffix) && (tail.len() == suffix.len() || source_component_only)
    }) && next_word(haystack, whole.end).is_some_and(|next| {
        kfind_morph::matches_negative_auxiliary_inflection(
            &next,
            kfind_morph::PredicatePos::AuxiliaryVerb,
        )
    }) && normalized_token(haystack, whole.clone())
        .is_some_and(|token| resolver.has_negative_resultative_host(&token))
}

pub(super) fn accepts_pronoun_object(
    haystack: &[u8],
    span: &Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    if !crate::boundary::is_boundary_before(haystack, span.start)
        || !crate::boundary::is_boundary_after(haystack, span.end)
        || !normalized_token(haystack, span.clone())
            .is_some_and(|token| resolver.has_pronoun_object_contraction(&token))
    {
        return false;
    }
    let Some((end, predicate)) = next_word_with_end(haystack, span.end) else {
        return false;
    };
    if let Some(stem) = predicate.strip_suffix('지')
        && !crate::boundary::is_sentence_end_after(haystack, end)
    {
        return resolver.has_accusative_verb_stem(stem)
            && resolver.has_negative_connective_host(&predicate)
            && next_word(haystack, end).is_some_and(|auxiliary| {
                kfind_morph::matches_negative_auxiliary_inflection(
                    &auxiliary,
                    kfind_morph::PredicatePos::AuxiliaryVerb,
                )
            });
    }
    resolver.has_independent_final_verb_with_object(&predicate)
}

pub(super) fn accepts_pronoun_topic(
    haystack: &[u8],
    span: &Range<usize>,
    resolver: &ConstraintResolver,
    boundary: BoundaryPolicy,
) -> bool {
    crate::boundary::is_boundary_before(haystack, span.start)
        && crate::boundary::is_boundary_after(haystack, span.end)
        && normalized_token(haystack, span.clone()).is_some_and(|token| {
            resolver.has_pronoun_topic_contraction(&token)
                && (boundary != BoundaryPolicy::Any
                    || !resolver.has_whole_determiner(&token)
                    || next_word_on_line(haystack, span.end).is_some_and(|(end, next)| {
                        !resolver.has_nominal_with_optional_particles(&next)
                            || resolver.has_final_copula_after_nominal(&next)
                            || (resolver.has_exact_adverb_surface(&next)
                                && next_word_on_line(haystack, end).is_some_and(
                                    |(predicate_end, predicate)| {
                                        resolver.has_predicate_adnominal_surface(&predicate)
                                            || (crate::boundary::is_sentence_end_after(
                                                haystack,
                                                predicate_end,
                                            ) && resolver
                                                .has_independent_final_predicate(&predicate))
                                    },
                                ))
                    }))
                && !previous_word(haystack, span.start).is_some_and(|host| {
                    (resolver.has_nominal_genitive_surface(&host)
                        && resolver.has_exact_nominal_surface(&token))
                        || (resolver.has_unambiguous_proper_name_surface(&host)
                            && resolver.has_whole_determiner(&token)
                            && next_word(haystack, span.end).is_some_and(|head| {
                                resolver.has_nominal_with_optional_particles(&head)
                            }))
                })
        })
}

pub(super) fn accepts_attributive_pronoun(
    haystack: &[u8],
    span: &Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    crate::boundary::is_boundary_before(haystack, span.start)
        && crate::boundary::is_boundary_after(haystack, span.end)
        && next_word(haystack, span.end)
            .is_some_and(|next| resolver.has_independent_nominal_head(&next))
}

pub(super) fn has_proper_name_subject_frame(
    haystack: &[u8],
    token: &Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    if !previous_word(haystack, token.start)
        .is_some_and(|word| resolver.has_object_marked_nominal(&word))
    {
        return false;
    }
    let Some((subject_end, subject)) = next_word_with_end(haystack, token.end) else {
        return false;
    };
    if !resolver.has_subject_or_topic_marked_proper_name(&subject) {
        return false;
    }
    let Some((object_end, object)) = next_word_with_end(haystack, subject_end) else {
        return false;
    };
    resolver.has_object_marked_nominal(&object)
        && next_word_with_end(haystack, object_end).is_some_and(|(end, predicate)| {
            crate::boundary::is_sentence_end_after(haystack, end)
                && resolver.has_independent_final_predicate(&predicate)
        })
}

pub(super) fn has_contrastive_possibility_clause(
    haystack: &[u8],
    token: &Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    if !previous_word(haystack, token.start)
        .is_some_and(|word| resolver.has_subject_marked_nominal(&word))
    {
        return false;
    }
    let next_start = token.end + usize::from(haystack.get(token.end) == Some(&b','));
    let Some((subject_end, subject)) = next_word_on_line(haystack, next_start) else {
        return false;
    };
    if !resolver.has_subject_marked_nominal(&subject) {
        return false;
    }
    let Some((modifier_end, modifier)) = next_word_on_line(haystack, subject_end) else {
        return false;
    };
    let Some((noun_end, noun)) = next_word_on_line(haystack, modifier_end) else {
        return false;
    };
    normalized_token(haystack, token.clone()).is_some_and(|connective| {
        resolver.has_repeated_predicate_in_possibility_clause(&connective, &modifier, &noun)
    }) && next_word_on_line(haystack, noun_end)
        .is_some_and(|(_, predicate)| resolver.has_existential_final_predicate(&predicate))
}

pub(super) fn has_preceding_subject_or_topic(
    haystack: &[u8],
    at: usize,
    resolver: &ConstraintResolver,
) -> bool {
    let limit = at.saturating_sub(DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let mut before = at;
    while let Some((start, word)) = previous_word_with_start(haystack, before) {
        if start < limit {
            return false;
        }
        if resolver.has_subject_marked_nominal(&word) || resolver.has_topic_marked_nominal(&word) {
            return true;
        }
        if !resolver.has_exact_adverb_surface(&word) {
            return false;
        }
        before = start;
    }
    false
}

pub(super) fn has_following_final_predicate(
    haystack: &[u8],
    at: usize,
    resolver: &ConstraintResolver,
) -> bool {
    let limit = at.saturating_add(DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let mut before = at;
    while let Some((end, word)) = next_word_on_line(haystack, before) {
        if end > limit {
            return false;
        }
        if crate::boundary::is_sentence_end_after(haystack, end) {
            return resolver.has_independent_final_predicate(&word)
                || resolver.has_final_adjective_by_ending(&word);
        }
        if !resolver.has_exact_adverb_surface(&word) {
            return false;
        }
        before = end;
    }
    false
}

pub(super) fn has_interrogative_coordination(
    haystack: &[u8],
    first: &Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    let limit = first
        .end
        .saturating_add(DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let mut before = first.end;
    let mut through_connective = false;
    while let Some((end, word)) = next_word_on_line(haystack, before) {
        if end > limit {
            break;
        }
        let ending = word.strip_suffix(['가', '를', '는', '도']).unwrap_or(&word);
        if ending.strip_suffix('지').is_some_and(|host| {
            !resolver.has_exact_nominal_surface(ending)
                && (resolver.has_interrogative_ji_ending(ending)
                    || resolver.has_adjective_adnominal_surface(host))
        }) {
            return !through_connective
                || has_preceding_subject_or_topic(haystack, first.start, resolver);
        }
        if resolver.has_independent_final_predicate(&word) {
            break;
        }
        through_connective |= resolver.has_complete_connective_path(&word);
        before = end;
    }
    false
}

pub(super) fn next_word_with_end(bytes: &[u8], at: usize) -> Option<(usize, Cow<'_, str>)> {
    let span = adjacent_token_span(
        bytes,
        at,
        Direction::Next,
        DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes,
    )
    .ok()??;
    let separator = std::str::from_utf8(bytes.get(at..span.start)?).ok()?;
    if separator.is_empty() || !separator.chars().all(char::is_whitespace) {
        return None;
    }
    let end = span.end;
    normalized_token(bytes, span).map(|word| (end, word))
}

pub(super) fn next_word_on_line(bytes: &[u8], at: usize) -> Option<(usize, Cow<'_, str>)> {
    let (end, word) = next_word_with_end(bytes, at)?;
    (!bytes[at..end]
        .iter()
        .any(|byte| matches!(byte, b'\r' | b'\n')))
    .then_some((end, word))
}

pub(super) fn normalized_token(bytes: &[u8], span: Range<usize>) -> Option<Cow<'_, str>> {
    let token = std::str::from_utf8(bytes.get(span)?).ok()?;
    Some(if is_nfc(token) {
        Cow::Borrowed(token)
    } else {
        Cow::Owned(token.nfc().collect())
    })
}

fn previous_character(bytes: &[u8], at: usize) -> Result<Option<(usize, char)>, ()> {
    if at == 0 {
        return Ok(None);
    }
    let mut start = at - 1;
    while start > at.saturating_sub(4) && is_utf8_continuation(bytes[start]) {
        start -= 1;
    }
    let text = std::str::from_utf8(bytes.get(start..at).ok_or(())?).map_err(|_| ())?;
    let mut characters = text.chars();
    let character = characters.next().ok_or(())?;
    if characters.next().is_some() {
        return Err(());
    }
    Ok(Some((start, character)))
}

fn next_character(bytes: &[u8], at: usize) -> Result<Option<(usize, char)>, ()> {
    let Some(&first) = bytes.get(at) else {
        return Ok(None);
    };
    let width = utf8_width(first).ok_or(())?;
    let end = at
        .checked_add(width)
        .filter(|&end| end <= bytes.len())
        .ok_or(())?;
    let text = std::str::from_utf8(&bytes[at..end]).map_err(|_| ())?;
    let character = text.chars().next().ok_or(())?;
    Ok(Some((end, character)))
}

fn utf8_width(first: u8) -> Option<usize> {
    match first {
        0x00..=0x7f => Some(1),
        0xc2..=0xdf => Some(2),
        0xe0..=0xef => Some(3),
        0xf0..=0xf4 => Some(4),
        _ => None,
    }
}

fn is_utf8_continuation(byte: u8) -> bool {
    byte & 0b1100_0000 == 0b1000_0000
}
