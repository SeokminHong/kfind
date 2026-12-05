use std::ops::Range;
use std::sync::Arc;

use grep_matcher::{LineTerminator, Matcher as _};
use kfind_data::ComponentResource;
use kfind_data::PredicateFrames;

#[cfg(feature = "robust")]
use super::advanced::AdvancedSearch;
use super::{ComponentRequirement, InputView, ProjectedMatch, SearchFeatures, markdown};
use crate::morph::MatchMetadata;
use crate::{MorphMatcher, MorphMatcherBuildError, SearchDiagnostics, SearchStatus};
use kfind_query::QueryPlan;

/// A prepared search shared by source and file entry points.
#[derive(Clone, Debug)]
pub struct SearchProgram {
    standard: Arc<MorphMatcher>,
    #[cfg(feature = "robust")]
    advanced: Option<Arc<AdvancedSearch>>,
}

/// Progress within a standard Raw region whose physical line may continue.
pub enum RawPrefixProgress {
    Match,
    NeedsLaterBoundary,
    Advance {
        discard: usize,
        next_start: usize,
        matched: bool,
        verification: SearchStatus,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProjectionDetails {
    Spans,
    Origins,
    All,
}

/// Contextual analysis selected at compile time by a Precise search's resource profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrecisionProfile {
    Syntax,
    SyntaxAndFrames,
}

impl PrecisionProfile {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::SyntaxAndFrames => "syntax-and-frames",
        }
    }
}

impl From<Arc<MorphMatcher>> for SearchProgram {
    fn from(standard: Arc<MorphMatcher>) -> Self {
        Self {
            standard,
            #[cfg(feature = "robust")]
            advanced: None,
        }
    }
}

impl SearchProgram {
    /// Reports whether native workers require room for compound candidate batches.
    #[doc(hidden)]
    pub fn retains_compound_candidates(&self) -> bool {
        #[cfg(feature = "robust")]
        {
            self.advanced
                .as_ref()
                .is_some_and(|advanced| advanced.retains_compound_candidates())
        }
        #[cfg(not(feature = "robust"))]
        {
            false
        }
    }

    pub fn compile(
        plan: Arc<QueryPlan>,
        component: Option<Arc<ComponentResource>>,
        features: SearchFeatures,
        frames: Option<Arc<PredicateFrames>>,
    ) -> Result<Self, MorphMatcherBuildError> {
        let standard = match &component {
            Some(resource)
                if features.component_requirement(&plan) != ComponentRequirement::Unused =>
            {
                MorphMatcher::with_component_resource(plan, Arc::clone(resource))
            }
            _ => MorphMatcher::new(plan),
        }?;
        #[cfg(not(all(feature = "robust", feature = "contextual-evidence")))]
        let _ = frames;
        #[cfg(feature = "robust")]
        let program = Self::with_features(
            Arc::new(standard),
            component,
            features,
            #[cfg(feature = "contextual-evidence")]
            frames,
        );
        #[cfg(not(feature = "robust"))]
        let program = Self::from(Arc::new(standard));
        Ok(program)
    }

    #[cfg(feature = "robust")]
    fn with_features(
        standard: Arc<MorphMatcher>,
        component: Option<Arc<ComponentResource>>,
        features: SearchFeatures,
        #[cfg(feature = "contextual-evidence")] frames: Option<Arc<PredicateFrames>>,
    ) -> Self {
        if !features.is_advanced() {
            return Self::from(standard);
        }
        let advanced = AdvancedSearch::new(
            Arc::clone(&standard),
            component,
            features.fuzzy(),
            features.precise(),
        );
        #[cfg(feature = "contextual-evidence")]
        let advanced = match frames {
            Some(frames) => advanced.with_frames(frames),
            None => advanced,
        };
        Self {
            standard,
            advanced: Some(Arc::new(advanced)),
        }
    }

    #[must_use]
    pub fn standard(&self) -> &MorphMatcher {
        &self.standard
    }

    #[must_use]
    pub fn is_advanced(&self) -> bool {
        #[cfg(feature = "robust")]
        {
            self.advanced.is_some()
        }
        #[cfg(not(feature = "robust"))]
        false
    }

    #[must_use]
    pub fn initial_status(&self) -> SearchStatus {
        #[cfg(feature = "robust")]
        if let Some(advanced) = &self.advanced {
            return advanced.initial_status();
        }
        SearchStatus::Complete
    }

    #[must_use]
    pub fn precision_profile(&self) -> Option<PrecisionProfile> {
        #[cfg(all(feature = "robust", feature = "contextual-evidence"))]
        if let Some(advanced) = &self.advanced {
            return advanced.precision_profile();
        }
        None
    }

    /// Confirms a match whose verification cannot depend on unseen bytes.
    #[must_use]
    pub fn confirmed_match_in_prefix(&self, source: &str, view: InputView, at: usize) -> bool {
        if self.standard.line_terminator() != Some(LineTerminator::byte(b'\n')) {
            return false;
        }
        let literal = self.standard.plan().explicit_literal;
        let qualified = if view.includes_raw_matches(literal) {
            view.raw_pass()
        } else if view.is_plain_line(source, literal) {
            view
        } else {
            return false;
        };
        let Some(confirmed_end) = source
            .len()
            .checked_sub(self.standard.source_boundary_halo())
        else {
            return false;
        };
        let diagnostics = SearchDiagnostics::default();
        let mut confirmed = false;
        let (_, status) = self.visit_spans(source, qualified, &diagnostics, |span| {
            if span.start < at {
                return true;
            }
            confirmed = span.end <= confirmed_end;
            false
        });
        confirmed
            && status == SearchStatus::Complete
            && !diagnostics.structural_verification_incomplete()
    }

    /// Confirms a standard match or exhausts the starts with full right context.
    #[must_use]
    pub fn raw_prefix_progress(
        &self,
        source: &str,
        at: usize,
        view: InputView,
        line_counted: bool,
        first_match_only: bool,
    ) -> Option<RawPrefixProgress> {
        if self.standard.line_terminator() != Some(LineTerminator::byte(b'\n')) {
            return None;
        }
        let advanced = self.is_advanced();
        let mut halo = self.standard.source_boundary_halo();
        let plan = self.standard.plan();
        let raw = view.uses_raw_source(plan.explicit_literal);
        if !raw && !view.has_identity_summary_prefix(source) {
            return None;
        }
        if advanced {
            // Recovery and precision can follow a repaired token into a
            // sentence window in either direction.
            let sentence = crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.raw_sentence_bytes();
            halo = halo.checked_add(sentence.checked_mul(2)?)?;
        }
        // Reserve the maximum phrase width beyond a committed start. A Raw
        // gap counts Unicode scalars, each of which can occupy four bytes.
        let frontier = || {
            let width = self.raw_phrase_width(halo)?;
            let next_start = source.floor_char_boundary(source.len().checked_sub(width)?);
            // The selector can enumerate starts in the retained left context.
            // Preserve its selection reach before the first eligible start.
            let overlap = if raw && !advanced {
                halo
            } else {
                halo.checked_add(width)?
            };
            let discard = source.floor_char_boundary(next_start.checked_sub(overlap)?);
            (discard > 0 && next_start > at).then_some((discard, next_start))
        };
        let offset = view.source_offset();
        let scoped = advanced && !first_match_only;
        #[cfg(feature = "robust")]
        let diagnostics = if scoped {
            let (_, next_start) = frontier()?;
            SearchDiagnostics::with_verification_starts(offset + at..offset + next_start)
        } else {
            SearchDiagnostics::default()
        };
        #[cfg(not(feature = "robust"))]
        let diagnostics = SearchDiagnostics::default();
        let (first, verification) = if advanced {
            let mut first = None;
            let (_, status) = self.visit_spans(source, view.raw_pass(), &diagnostics, |span| {
                if span.start < offset + at {
                    return true;
                }
                first = Some(span.start - offset..span.end - offset);
                false
            });
            if status != SearchStatus::Complete && !scoped {
                return Some(RawPrefixProgress::NeedsLaterBoundary);
            }
            (first, status)
        } else if line_counted {
            (None, SearchStatus::Complete)
        } else {
            (
                self.standard
                    .find_span_at_with_diagnostics(source.as_bytes(), at, &diagnostics),
                SearchStatus::Complete,
            )
        };
        if diagnostics.structural_verification_incomplete() {
            return None;
        }
        let matched = line_counted
            || first
                .as_ref()
                .is_some_and(|matched| matched.end.saturating_add(halo) <= source.len());
        if raw && matched && !advanced {
            return Some(RawPrefixProgress::Match);
        }
        let (discard, next_start) = frontier()?;
        if !matched && first.is_some_and(|matched| matched.start < next_start) {
            return None;
        }
        Some(RawPrefixProgress::Advance {
            discard,
            next_start,
            matched,
            verification,
        })
    }

    fn raw_phrase_width(&self, halo: usize) -> Option<usize> {
        phrase_width(&self.standard, halo)
    }

    /// Returns the retained left context and first start awaiting more input.
    /// Raw input can contain invalid UTF-8 outside of matched tokens.
    #[must_use]
    pub fn standard_raw_frontier(&self, source: &[u8], at: usize) -> Option<Range<usize>> {
        let halo = self.standard.source_boundary_halo();
        let width = self.raw_phrase_width(halo)?;
        let next_start = raw_char_boundary(source, source.len().checked_sub(width)?);
        let discard = raw_char_boundary(source, next_start.checked_sub(halo)?);
        (discard > 0 && next_start > at).then_some(discard..next_start)
    }

    /// Settles starts on an unfinished standard Raw line containing arbitrary bytes.
    #[must_use]
    pub fn standard_raw_byte_progress(
        &self,
        source: &[u8],
        at: usize,
    ) -> Option<RawPrefixProgress> {
        let diagnostics = SearchDiagnostics::default();
        let found = self
            .standard
            .find_span_at_with_diagnostics(source, at, &diagnostics);
        if diagnostics.structural_verification_incomplete() {
            return None;
        }
        let halo = self.standard.source_boundary_halo();
        if found
            .as_ref()
            .is_some_and(|matched| matched.end.saturating_add(halo) <= source.len())
        {
            return Some(RawPrefixProgress::Match);
        }
        let boundary = self.standard_raw_frontier(source, at)?;
        if found.is_some_and(|matched| matched.start < boundary.end) {
            return None;
        }
        Some(RawPrefixProgress::Advance {
            discard: boundary.start,
            next_start: boundary.end,
            matched: false,
            verification: SearchStatus::Complete,
        })
    }

    /// Returns the retained left context and first undecided Raw start for advanced verification.
    #[must_use]
    pub fn advanced_raw_frontier(&self, source: &str, at: usize) -> Option<Range<usize>> {
        verification_frontier(&self.standard, source, at)
    }

    /// Visits standard Raw spans after a previously checked source prefix.
    pub fn visit_standard_raw_spans_from(
        &self,
        source: &[u8],
        mut at: usize,
        diagnostics: &SearchDiagnostics,
        mut emit: impl FnMut(Range<usize>) -> bool,
    ) -> bool {
        while let Some(span) = self
            .standard
            .find_span_at_with_diagnostics(source, at, diagnostics)
        {
            at = span.end;
            if !emit(span) {
                return false;
            }
        }
        true
    }

    pub fn visit_matches(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        self.visit_in_scope(
            source,
            view,
            diagnostics,
            ProjectionDetails::Origins,
            &mut emit,
        )
    }

    pub fn visit_source_matches(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        details: bool,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        let details = if details {
            ProjectionDetails::All
        } else {
            ProjectionDetails::Spans
        };
        self.visit_in_scope(source, view, diagnostics, details, &mut emit)
    }

    fn visit_in_scope(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        details: ProjectionDetails,
        emit: &mut dyn FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        let view = self.line_local_view(view);
        if view.has_presentation(self.standard.plan().explicit_literal) {
            let mut regions = Self::presentation_regions(source, view, diagnostics);
            let first = regions.next();
            let raw = view.raw_pass();
            return if let Some(first) = first {
                self.visit_presentation(
                    source,
                    raw,
                    &mut std::iter::once(first).chain(regions),
                    diagnostics,
                    details,
                    emit,
                )
            } else {
                self.visit_projected(source, raw, diagnostics, details, emit)
            };
        }
        let view = view.raw_pass();
        if view.uses_raw_source(self.standard.plan().explicit_literal)
            || view.needs_document_parse(source)
        {
            return self.visit_projected(source, view, diagnostics, details, emit);
        }
        let mut status = self.initial_status();
        let finished =
            Self::local_presentation_regions(source, view, diagnostics).all(|(region, view)| {
                let (finished, batch_status) =
                    self.visit_projected(region, view, diagnostics, details, &mut *emit);
                status = status.max(batch_status);
                finished
            });
        (finished, status)
    }

    fn local_presentation_regions<'source>(
        source: &'source str,
        view: InputView,
        diagnostics: &'source SearchDiagnostics,
    ) -> impl Iterator<Item = (&'source str, InputView)> {
        markdown::local_batches(source, view.parser_workspace()).map_while(
            move |(range, syntax)| {
                if !view.local_search_is_complete(source, &range, syntax) {
                    diagnostics.record_presentation_limit();
                    // Preserve the semantics of complete documents when the assigned workspace is small.
                    if source.len() <= 4 * 1024 * 1024
                        && matches!(syntax, markdown::LocalSyntax::Markdown)
                    {
                        return None;
                    }
                }
                let start = range.start;
                Some((&source[range], view.local_markdown(syntax).at(start)))
            },
        )
    }

    fn presentation_regions<'source>(
        source: &'source str,
        view: InputView,
        diagnostics: &'source SearchDiagnostics,
    ) -> impl Iterator<Item = (&'source str, InputView)> {
        view.presentation_sections(source)
            .flat_map(move |(range, view)| {
                let section = &source[range.clone()];
                let view = view.at(range.start);
                let local = (!view.needs_document_parse(section))
                    .then(|| Self::local_presentation_regions(section, view, diagnostics));
                let independent = local
                    .is_none()
                    .then(|| view.independent_batches(section))
                    .flatten();
                let whole = (local.is_none() && independent.is_none()).then_some((section, view));
                local
                    .into_iter()
                    .flatten()
                    .chain(
                        independent
                            .into_iter()
                            .flatten()
                            .map(move |range| (&section[range.clone()], view.at(range.start))),
                    )
                    .chain(whole)
            })
    }

    fn visit_presentation<'source>(
        &self,
        source: &'source str,
        raw: InputView,
        regions: &mut dyn Iterator<Item = (&'source str, InputView)>,
        diagnostics: &SearchDiagnostics,
        details: ProjectionDetails,
        emit: &mut dyn FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        let (finished, status, _) = raw_windows::merge(
            self,
            source,
            raw,
            regions,
            diagnostics,
            (details, raw.source_offset() + source.len()),
            emit,
        );
        (finished, status)
    }

    /// Merges an independent presentation region with Raw starts through the same cut.
    /// The retained source includes the Raw context outside the presentation range.
    pub fn visit_auto_window(
        &self,
        source: &str,
        view: InputView,
        presentation: Range<usize>,
        diagnostics: &SearchDiagnostics,
        details: Option<bool>,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus, usize) {
        let view = self.line_local_view(view);
        let raw = view.raw_pass();
        let end = view.source_offset() + presentation.end;
        let section = &source[presentation.clone()];
        let mut regions = Self::presentation_regions(
            section,
            view.at(presentation.start).with_raw_match_start(0),
            diagnostics,
        );
        let details = match details {
            Some(true) => ProjectionDetails::All,
            Some(false) => ProjectionDetails::Origins,
            None => ProjectionDetails::Spans,
        };
        raw_windows::merge(
            self,
            source,
            raw,
            &mut regions,
            diagnostics,
            (details, end),
            &mut emit,
        )
    }

    /// Merges a compact presentation with bounded reads of its original source.
    #[doc(hidden)]
    pub fn visit_auto_replay(
        &self,
        (presentation, view): (Option<&str>, InputView),
        (len, capacity, mut read): (
            usize,
            usize,
            impl FnMut(Range<usize>) -> std::io::Result<Vec<u8>>,
        ),
        diagnostics: &SearchDiagnostics,
        details: Option<bool>,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> std::io::Result<(bool, SearchStatus)> {
        let view = self.line_local_view(view);
        let origin = view.source_offset();
        let raw = view.replay_raw();
        let details = match details {
            Some(true) => ProjectionDetails::All,
            Some(false) => ProjectionDetails::Origins,
            None => ProjectionDetails::Spans,
        };
        let mut regions = presentation
            .into_iter()
            .map(|source| (source, view.deferred_markdown()));
        let (finished, status, _) = raw_windows::merge_source(
            self,
            raw_windows::RawSource::Replay {
                len,
                capacity,
                read: &mut read,
            },
            raw,
            &mut regions,
            diagnostics,
            (details, origin + len),
            &mut emit,
        )?;
        Ok((finished, status))
    }

    #[cfg(all(test, feature = "robust"))]
    fn merge_formatted_regions<'source>(
        &self,
        source: &'source str,
        raw: InputView,
        regions: &mut dyn Iterator<Item = (&'source str, InputView)>,
        diagnostics: &SearchDiagnostics,
        details: ProjectionDetails,
        emit: &mut dyn FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        let mut formatted_status = self.initial_status();
        let mut formatted = regions
            .flat_map(|(region, presentation)| {
                let mut formatted = Vec::new();
                let (_, status) =
                    self.visit_projected(region, presentation, diagnostics, details, |hit| {
                        formatted.push(hit);
                        true
                    });
                formatted_status = formatted_status.max(status);
                formatted
            })
            .peekable();
        let (finished, status) =
            self.visit_projected(source, raw, diagnostics, details, |mut hit| {
                let span = hit.routed.matched.span.clone();
                while formatted.peek().is_some_and(|other| {
                    let range = &other.routed.matched.span;
                    (range.start, range.end) < (span.start, span.end)
                }) {
                    if !emit(formatted.next().expect("formatted match was inspected")) {
                        return false;
                    }
                }
                while formatted
                    .peek()
                    .is_some_and(|other| other.routed.matched.span == span)
                {
                    hit.merge_analysis(
                        formatted.next().expect("formatted match was inspected"),
                        details == ProjectionDetails::All,
                    );
                }
                emit(hit)
            });
        let finished = finished && formatted.all(emit);
        (finished, status.max(formatted_status))
    }

    fn visit_projected(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        details: ProjectionDetails,
        #[cfg_attr(not(feature = "robust"), allow(unused_mut))] mut emit: impl FnMut(
            ProjectedMatch,
        ) -> bool,
    ) -> (bool, SearchStatus) {
        let view = self.line_local_view(view);
        #[cfg(feature = "robust")]
        if let Some(advanced) = &self.advanced {
            return advanced.visit(
                source,
                view,
                diagnostics,
                details == ProjectionDetails::All,
                |mut hit| {
                    if details == ProjectionDetails::Spans {
                        for atom in &mut hit.routed.matched.atoms {
                            atom.origins.clear();
                        }
                    }
                    emit(hit)
                },
            );
        }
        (
            self.standard.visit_projected(
                source,
                view,
                diagnostics,
                if details == ProjectionDetails::Spans {
                    MatchMetadata::SpanOnly
                } else {
                    MatchMetadata::Provenance
                },
                details == ProjectionDetails::All,
                emit,
            ),
            SearchStatus::Complete,
        )
    }

    pub fn visit_spans(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        mut emit: impl FnMut(Range<usize>) -> bool,
    ) -> (bool, SearchStatus) {
        let view = self.line_local_view(view);
        let literal = self.standard.plan().explicit_literal;
        if view.has_presentation(literal)
            || (!view.uses_raw_source(literal) && !view.needs_document_parse(source))
        {
            return self.visit_in_scope(
                source,
                view,
                diagnostics,
                ProjectionDetails::Spans,
                &mut |hit| emit(hit.routed.matched.span),
            );
        }
        let view = view.raw_pass();
        #[cfg(feature = "robust")]
        if let Some(advanced) = &self.advanced {
            return advanced.visit(source, view, diagnostics, false, |hit| {
                emit(hit.routed.matched.span)
            });
        }
        (
            self.standard
                .visit_structured_spans(source, view, diagnostics, emit),
            SearchStatus::Complete,
        )
    }

    fn line_local_view(&self, view: InputView) -> InputView {
        view.with_line_local_search(
            self.standard.line_terminator() == Some(LineTerminator::byte(b'\n')),
        )
    }

    /// Returns an independently searchable prefix inside a physical line.
    #[must_use]
    pub fn independent_summary_boundary(
        &self,
        line: &str,
        view: InputView,
        raw_line_already_counted: bool,
        at: usize,
    ) -> Option<usize> {
        let plan = self.standard.plan();
        if self.standard.line_terminator() != Some(LineTerminator::byte(b'\n')) {
            return None;
        }
        if let Some(end) = view.independent_plain_sentence(line, plan.explicit_literal)
            && (!view.includes_raw_matches(plan.explicit_literal)
                || !self.is_advanced()
                    && (raw_line_already_counted
                        || self.confirmed_match_in_prefix(&line[..end], view, at)))
        {
            return Some(end);
        }
        if !view.is_plain_line(line, plan.explicit_literal) {
            return None;
        }
        // Letters survive presentation whitespace normalization. Counting them
        // preserves both the scalar gap and the byte context on each side.
        let context = self.standard.source_boundary_halo();
        let gap = if plan.atoms.len() > 1 {
            plan.phrase_policy.max_gap
        } else {
            0
        };
        let required = context.checked_mul(2)?.checked_add(gap)?.checked_add(1)?;
        let mut letters = 0;
        let mut end = line.len();
        for (index, character) in line.char_indices().rev() {
            if guard_letter(character) {
                letters += 1;
            } else if !character.is_whitespace() || matches!(character, '\n' | '\r') {
                letters = 0;
                end = index;
            }
            if letters == required {
                let guard = &line[index..end];
                let clear = self.summary_guard_is_clear(guard)
                    && (view.uses_raw_source(plan.explicit_literal)
                        || !markdown::changes_whitespace(guard)
                        || self.summary_guard_is_clear(
                            &guard.split_whitespace().collect::<Vec<_>>().join(" "),
                        ));
                if clear {
                    return guard
                        .char_indices()
                        .filter(|(_, character)| guard_letter(*character))
                        .nth(required / 2)
                        .map(|(midpoint, _)| index + midpoint);
                }
                letters = 0;
                end = index;
            }
        }
        None
    }

    fn summary_guard_is_clear(&self, guard: &str) -> bool {
        let bytes = guard.as_bytes();
        #[cfg(feature = "robust")]
        if self
            .advanced
            .as_ref()
            .is_some_and(|advanced| advanced.has_recovery_anchor(bytes))
        {
            return false;
        }
        !self.standard.has_source_anchor(bytes)
    }

    /// Finds a complete presentation region whose matches cannot depend on later source.
    #[must_use]
    pub fn independent_presentation_prefix(
        &self,
        source: &str,
        view: InputView,
    ) -> Option<(usize, InputView)> {
        if self.standard.line_terminator() == Some(LineTerminator::byte(b'\n')) {
            view.independent_prefix(source)
        } else {
            None
        }
    }

    /// Finds a presentation restart inside an independently searchable paragraph.
    #[must_use]
    pub fn independent_presentation_inline_prefix(
        &self,
        source: &str,
        view: InputView,
    ) -> Option<usize> {
        if !self.standard.plan().explicit_literal
            && self.standard.line_terminator() == Some(LineTerminator::byte(b'\n'))
        {
            view.independent_inline_prefix(source)
        } else {
            None
        }
    }
}

fn guard_letter(character: char) -> bool {
    character.is_alphabetic() && !matches!(character, '\u{1100}'..='\u{11ff}')
}

mod raw_windows;

fn phrase_width(matcher: &MorphMatcher, halo: usize) -> Option<usize> {
    let plan = matcher.plan();
    let atoms = plan.atoms.len();
    let gap = plan
        .phrase_policy
        .max_gap
        .checked_mul(atoms - 1)?
        .checked_mul(4)?;
    halo.checked_mul(atoms)?.checked_add(gap)
}

pub(super) fn verification_frontier(
    matcher: &MorphMatcher,
    source: &str,
    at: usize,
) -> Option<Range<usize>> {
    let (left, right) = verification_context(matcher)?;
    let next_start = source.floor_char_boundary(source.len().checked_sub(right)?);
    let discard = source.floor_char_boundary(next_start.checked_sub(left)?);
    (discard > 0 && next_start > at).then_some(discard..next_start)
}

pub(super) fn verification_context(matcher: &MorphMatcher) -> Option<(usize, usize)> {
    let sentence = crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.raw_sentence_bytes();
    let halo = matcher
        .source_boundary_halo()
        .checked_add(sentence.checked_mul(2)?)?;
    let width = phrase_width(matcher, halo)?;
    Some((halo.checked_add(width)?, width))
}

fn raw_char_boundary(source: &[u8], position: usize) -> usize {
    let mut boundary = position;
    while boundary > position.saturating_sub(3)
        && source
            .get(boundary)
            .is_some_and(|byte| byte & 0b1100_0000 == 0b1000_0000)
    {
        boundary -= 1;
    }
    boundary
}
