use std::ops::Range;
use std::sync::Arc;

use grep_matcher::{LineTerminator, Matcher as _};
use kfind_data::ComponentResource;
use kfind_data::PredicateFrames;

#[cfg(feature = "robust")]
use super::advanced::AdvancedSearch;
use super::{ComponentRequirement, InputView, ProjectedMatch, SearchFeatures};
use crate::{MorphMatcher, MorphMatcherBuildError, SearchDiagnostics, SearchStatus};
use kfind_query::QueryPlan;

/// A prepared search shared by source and file entry points.
#[derive(Clone, Debug)]
pub struct SearchProgram {
    standard: Arc<MorphMatcher>,
    #[cfg(feature = "robust")]
    advanced: Option<Arc<AdvancedSearch>>,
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
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        let Some(presentation) = view.presentation(source, self.standard.plan().explicit_literal)
        else {
            return self.visit_prepared(source, view, diagnostics, emit);
        };

        let mut formatted = Vec::new();
        let (_, formatted_status) = self.visit_prepared(source, presentation, diagnostics, |hit| {
            formatted.push(hit);
            true
        });
        let mut formatted = formatted.into_iter().peekable();
        let (finished, status) = self.visit_prepared(source, view, diagnostics, |hit| {
            let span = &hit.routed.matched.span;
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
                .is_some_and(|other| other.routed.matched.span == *span)
            {
                formatted.next();
            }
            emit(hit)
        });
        (
            finished && formatted.all(emit),
            status.max(formatted_status),
        )
    }

    fn visit_prepared(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        let view = self.line_local_view(view);
        #[cfg(feature = "robust")]
        if let Some(advanced) = &self.advanced {
            return advanced.visit(source, view, diagnostics, emit);
        }
        (
            self.standard
                .visit_structured_matches(source, view, diagnostics, emit),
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
            return self.visit_matches(source, view, diagnostics, |hit| {
                emit(hit.routed.matched.span)
            });
        }
        #[cfg(feature = "robust")]
        if let Some(advanced) = &self.advanced {
            return advanced.visit(source, view, diagnostics, |hit| {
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
}
