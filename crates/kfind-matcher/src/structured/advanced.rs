use std::ops::ControlFlow;
use std::sync::Arc;

use kfind_data::ComponentResource;
use kfind_query::RoutedMatch;

use super::advanced_phrase::CompoundSearch;
#[cfg(feature = "contextual-evidence")]
use super::advanced_phrase::Verification;
use super::{InputView, ProjectedMatch};
use crate::robust::{RobustMatcher, RobustnessPolicy};
use crate::{MorphMatcher, SearchDiagnostics, SearchStatus};

/// A reusable recovery and precision policy over a morphology matcher.
#[derive(Debug)]
pub(super) struct AdvancedSearch {
    matcher: AdvancedMatcher,
    precise: bool,
    #[cfg(feature = "contextual-evidence")]
    frames: Option<Arc<kfind_data::PredicateFrames>>,
}

#[derive(Debug)]
enum AdvancedMatcher {
    Single(Box<RobustMatcher>),
    Compound(CompoundSearch),
}

impl AdvancedSearch {
    pub(super) fn retains_compound_candidates(&self) -> bool {
        let AdvancedMatcher::Compound(matcher) = &self.matcher else {
            return false;
        };
        #[cfg(feature = "contextual-evidence")]
        {
            !self.precise || !matcher.skips_recovery()
        }
        #[cfg(not(feature = "contextual-evidence"))]
        {
            let _ = matcher;
            true
        }
    }

    pub(super) fn has_recovery_anchor(&self, source: &[u8]) -> bool {
        match &self.matcher {
            AdvancedMatcher::Single(matcher) => matcher.has_recovery_anchor(source),
            AdvancedMatcher::Compound(matcher) => matcher.has_recovery_anchor(source),
        }
    }

    pub fn new(
        matcher: Arc<MorphMatcher>,
        component: Option<Arc<ComponentResource>>,
        fuzzy: bool,
        precise: bool,
    ) -> Self {
        let plan = matcher.plan();
        let policy = if fuzzy && plan.atoms.iter().any(|atom| !atom.analyses.is_empty()) {
            RobustnessPolicy::Exploratory
        } else {
            RobustnessPolicy::Off
        };
        let matcher = if plan.atoms.len() > 1 || plan.graph.is_some() {
            AdvancedMatcher::Compound(CompoundSearch::new(matcher, component, policy))
        } else {
            AdvancedMatcher::Single(Box::new(RobustMatcher::new(matcher, policy, component)))
        };
        Self {
            matcher,
            precise,
            #[cfg(feature = "contextual-evidence")]
            frames: None,
        }
    }

    #[cfg(feature = "contextual-evidence")]
    #[must_use]
    pub fn with_frames(mut self, frames: Arc<kfind_data::PredicateFrames>) -> Self {
        self.frames = Some(frames);
        self
    }

    #[cfg(feature = "contextual-evidence")]
    pub fn precision_profile(&self) -> Option<super::PrecisionProfile> {
        use super::PrecisionProfile;
        self.precise.then_some(if self.frames.is_some() {
            PrecisionProfile::SyntaxAndFrames
        } else {
            PrecisionProfile::Syntax
        })
    }

    /// Returns the prepared search's status before any source lines are read.
    #[must_use]
    pub fn initial_status(&self) -> SearchStatus {
        if self.precise && !cfg!(feature = "contextual-evidence") {
            return SearchStatus::Unsupported;
        }
        match &self.matcher {
            AdvancedMatcher::Single(matcher) => matcher.initial_recovery_status(),
            AdvancedMatcher::Compound(matcher) => matcher.initial_status(),
        }
    }

    /// Emits physical matches and reports whether enumeration and verification finished.
    pub fn visit(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        details: bool,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        if self.precise && !cfg!(feature = "contextual-evidence") {
            return (true, SearchStatus::Unsupported);
        }
        let matcher = match &self.matcher {
            AdvancedMatcher::Single(matcher) => matcher,
            AdvancedMatcher::Compound(compound) => {
                return compound.visit(
                    source,
                    view,
                    diagnostics,
                    #[cfg(feature = "contextual-evidence")]
                    if self.precise {
                        Verification::Precise(self.frames.as_deref())
                    } else {
                        Verification::Morphology
                    },
                    details,
                    emit,
                );
            }
        };
        let mut status = matcher.initial_recovery_status();
        let complete = view.visit_advanced_batches(
            source,
            matcher.standard(),
            diagnostics,
            |region, starts, _| {
                let observe_status = |at| {
                    starts.contains(&at)
                        && diagnostics.observes_verification_start(|| region.cover(at..at).start)
                };
                #[cfg(feature = "contextual-evidence")]
                if self.precise
                    && let Some(evaluated) = matcher.visit_canonical_precision(
                        region.text(),
                        self.frames.as_deref(),
                        details,
                        |atom| {
                            starts.contains(&atom.token.start)
                                && diagnostics.observes_verification_start(|| {
                                    region.cover(atom.token.clone()).start
                                })
                        },
                        |matched, evidence| {
                            if !starts.contains(&matched.span.start) {
                                return true;
                            }
                            let mut physical = region.project_match(RoutedMatch {
                                query_atom_indices: (0..matched.atoms.len()).collect(),
                                matched,
                            });
                            if let Some(evidence) = evidence {
                                physical
                                    .precision
                                    .push(region.project_precision(0, &evidence));
                            }
                            emit(physical)
                        },
                    )
                {
                    let (complete, verification) =
                        evaluated.unwrap_or((true, SearchStatus::Unsupported));
                    status = status.max(verification);
                    return if complete {
                        ControlFlow::Continue(())
                    } else {
                        ControlFlow::Break(())
                    };
                }
                #[cfg(feature = "contextual-evidence")]
                let mut precision =
                    (details && self.precise).then(crate::robust::PrecisionObservations::new);
                #[cfg(feature = "contextual-evidence")]
                let evaluated = if self.precise {
                    matcher.precision_for_atom_candidates(
                        region.text(),
                        self.frames.as_deref(),
                        None,
                        precision.as_mut().map_or(
                            crate::robust::PrecisionEvidence::None,
                            crate::robust::PrecisionEvidence::All,
                        ),
                        &observe_status,
                        None,
                    )
                } else {
                    Ok(matcher.find_all_with_structural_diagnostics(
                        region.text(),
                        diagnostics,
                        &observe_status,
                    ))
                };
                #[cfg(not(feature = "contextual-evidence"))]
                let evaluated = Ok::<_, ()>(matcher.find_all_with_structural_diagnostics(
                    region.text(),
                    diagnostics,
                    &observe_status,
                ));

                let Ok((hits, report)) = evaluated else {
                    status = status.max(SearchStatus::Unsupported);
                    return ControlFlow::Continue(());
                };
                status = status.max(report.status);
                for hit in hits {
                    if !starts.contains(&hit.matched.span.start) {
                        continue;
                    }
                    #[cfg(feature = "contextual-evidence")]
                    let decision = precision
                        .as_mut()
                        .and_then(|observations| {
                            observations.remove(&(hit.matched.span.start, hit.matched.span.end))
                        })
                        .map(|observation| region.project_precision(0, &observation));
                    let recovery = details
                        .then(|| {
                            hit.recovery.as_ref().map(|evidence| {
                                region.project_recovery(0, hit.matched.span.clone(), evidence)
                            })
                        })
                        .flatten();
                    let mut physical = region.project_match(RoutedMatch {
                        query_atom_indices: (0..hit.matched.atoms.len()).collect(),
                        matched: hit.matched,
                    });
                    physical.recovered = hit.recovery.is_some();
                    physical.recoveries.extend(recovery);
                    #[cfg(feature = "contextual-evidence")]
                    if let Some(decision) = decision {
                        physical.precision.push(decision);
                    }
                    if !emit(physical) {
                        return ControlFlow::Break(());
                    }
                }
                ControlFlow::Continue(())
            },
        );
        if diagnostics.structural_verification_incomplete() {
            status = status.max(SearchStatus::Partial);
        }
        (complete.is_continue(), status)
    }
}
