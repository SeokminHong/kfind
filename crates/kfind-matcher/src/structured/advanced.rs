use std::ops::ControlFlow;
use std::sync::Arc;

use kfind_data::ComponentResource;
use kfind_query::RoutedMatch;

use super::{InputView, ProjectedMatch};
use crate::robust::{RobustMatcher, RobustnessPolicy};
use crate::{MorphMatcher, SearchDiagnostics, SearchStatus};

/// A reusable recovery and precision policy over a morphology matcher.
#[derive(Debug)]
pub struct AdvancedSearch {
    matcher: RobustMatcher,
    precise: bool,
    #[cfg(feature = "contextual-evidence")]
    frames: Option<kfind_data::PredicateFrames>,
}

impl AdvancedSearch {
    pub fn new(
        matcher: Arc<MorphMatcher>,
        component: Option<Arc<ComponentResource>>,
        fuzzy: bool,
        precise: bool,
    ) -> Self {
        let policy = if fuzzy {
            RobustnessPolicy::Exploratory
        } else {
            RobustnessPolicy::Off
        };
        Self {
            matcher: RobustMatcher::new(matcher, policy, component),
            precise,
            #[cfg(feature = "contextual-evidence")]
            frames: None,
        }
    }

    #[cfg(feature = "contextual-evidence")]
    #[must_use]
    pub fn with_frames(mut self, frames: kfind_data::PredicateFrames) -> Self {
        self.frames = Some(frames);
        self
    }

    /// Emits physical matches and reports whether enumeration and verification finished.
    pub fn visit(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        if self.precise && !cfg!(feature = "contextual-evidence") {
            return (true, SearchStatus::Unsupported);
        }
        let mut status = self.matcher.initial_recovery_status();
        let complete = view.visit(source, self.matcher.plan().explicit_literal, |region| {
            #[cfg(feature = "contextual-evidence")]
            let evaluated = if self.precise {
                self.matcher
                    .find_all_precision_with_report(region.text(), self.frames.as_ref())
            } else {
                Ok(self
                    .matcher
                    .find_all_with_structural_diagnostics(region.text(), diagnostics))
            };
            #[cfg(not(feature = "contextual-evidence"))]
            let evaluated = Ok::<_, ()>(
                self.matcher
                    .find_all_with_structural_diagnostics(region.text(), diagnostics),
            );

            let Ok((hits, report)) = evaluated else {
                status = status.max(SearchStatus::Unsupported);
                return ControlFlow::Continue(());
            };
            status = status.max(report.status);
            for hit in hits {
                let mut physical = region.project_match(RoutedMatch {
                    query_atom_indices: (0..hit.matched.atoms.len()).collect(),
                    matched: hit.matched,
                });
                physical.recovered = hit.recovery.is_some();
                if !emit(physical) {
                    return ControlFlow::Break(());
                }
            }
            ControlFlow::Continue(())
        });
        if diagnostics.structural_verification_incomplete() {
            status = status.max(SearchStatus::Partial);
        }
        (complete.is_continue(), status)
    }
}
