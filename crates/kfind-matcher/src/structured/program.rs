use std::ops::Range;
use std::sync::Arc;

use grep_matcher::{LineTerminator, Matcher as _};
use kfind_data::ComponentResource;
use kfind_data::PredicateFrames;

#[cfg(feature = "robust")]
use super::advanced::AdvancedSearch;
use super::{ComponentRequirement, InputView, ProjectedMatch, SearchFeatures};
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

    pub fn visit_matches(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        self.visit_in_scope(source, view, diagnostics, ProjectionDetails::Origins, emit)
    }

    pub fn visit_source_matches(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        details: bool,
        emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        let details = if details {
            ProjectionDetails::All
        } else {
            ProjectionDetails::Spans
        };
        self.visit_in_scope(source, view, diagnostics, details, emit)
    }

    fn visit_in_scope(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        details: ProjectionDetails,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        let view = self.line_local_view(view);
        let Some(presentation) = view.presentation(source, self.standard.plan().explicit_literal)
        else {
            return self.visit_projected(source, view.raw_pass(), diagnostics, details, emit);
        };

        let raw = view.raw_pass();
        if !presentation.fits_auto_parser_budget(source) {
            diagnostics.record_presentation_limit();
            return self.visit_projected(source, raw, diagnostics, details, emit);
        }
        let mut status = self.initial_status();
        let finished = presentation.visit_independent_batches(source, |range| {
            let (finished, batch_status) = self.visit_presentation(
                &source[range.clone()],
                raw.at(range.start),
                presentation.at(range.start),
                diagnostics,
                details,
                &mut emit,
            );
            status = status.max(batch_status);
            if finished {
                std::ops::ControlFlow::Continue(())
            } else {
                std::ops::ControlFlow::Break(())
            }
        });
        match finished {
            Some(finished) => (finished.is_continue(), status),
            None => self.visit_presentation(source, raw, presentation, diagnostics, details, emit),
        }
    }

    fn visit_presentation(
        &self,
        source: &str,
        raw: InputView,
        presentation: InputView,
        diagnostics: &SearchDiagnostics,
        details: ProjectionDetails,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        let mut formatted = Vec::new();
        let (_, formatted_status) =
            self.visit_projected(source, presentation, diagnostics, details, |hit| {
                formatted.push(hit);
                true
            });
        let mut formatted = formatted.into_iter().peekable();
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
        (
            finished && formatted.all(emit),
            status.max(formatted_status),
        )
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
        if view
            .presentation(source, self.standard.plan().explicit_literal)
            .is_some()
        {
            return self.visit_in_scope(
                source,
                view,
                diagnostics,
                ProjectionDetails::Spans,
                |hit| emit(hit.routed.matched.span),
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

    #[must_use]
    pub fn independent_comment_prefix(&self, source: &str, view: InputView) -> usize {
        if self.standard.line_terminator() == Some(LineTerminator::byte(b'\n')) {
            view.independent_comment_prefix(source)
        } else {
            0
        }
    }

    /// Finds a complete Auto prefix whose matches cannot depend on later source.
    #[must_use]
    pub fn independent_auto_prefix(
        &self,
        source: &str,
        view: InputView,
    ) -> Option<(usize, InputView)> {
        if self.standard.line_terminator() == Some(LineTerminator::byte(b'\n')) {
            view.independent_auto_prefix(source)
        } else {
            None
        }
    }
}
