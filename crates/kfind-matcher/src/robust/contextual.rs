use std::collections::HashMap;
use std::ops::Range;

use kfind_data::PredicateFrames;
use kfind_morph::ConstraintResolver;
use kfind_query::PhraseMatch;

use super::coordinates::RecoveryProjectionError;
use super::{
    RecoveredWindow, RecoveryDiagnostics, RecoveryEvidence, RecoverySearchReport,
    RecoverySearchStatus, RecoveryVerification, RecoveryWorkspace, RobustMatch, RobustMatcher,
    project_match,
};
use crate::morph::{AdjacentTokenDirection, checked_adjacent_token_span};
use crate::window::AnalysisWindowRef;
use crate::{
    AnalysisWindowError, ContextualAlternative, ContextualConstructionEvidence,
    ContextualDisposition, ContextualQueryError, ContextualUnavailable,
    DEFAULT_ANALYSIS_WINDOW_LIMITS,
};

pub(crate) type PrecisionObservations = HashMap<(usize, usize), PrecisionObservation>;

pub(crate) enum PrecisionEvidence<'a> {
    None,
    All(&'a mut PrecisionObservations),
    Recovered(&'a mut PrecisionObservations),
}

#[derive(Default)]
pub(crate) struct PrecisionObservation {
    pub alternatives: Vec<ContextualAlternative>,
    pub status: RecoverySearchStatus,
}

impl PrecisionObservation {
    pub fn project(
        alternatives: Result<Vec<ContextualAlternative>, ContextualUnavailable>,
        mut status: RecoverySearchStatus,
        mut project: impl FnMut(Range<usize>) -> Option<Range<usize>>,
    ) -> Self {
        let alternatives = alternatives
            .unwrap_or_default()
            .into_iter()
            .map(|mut alternative| {
                for arguments in [
                    &mut alternative.observed_subjects,
                    &mut alternative.observed_objects,
                ] {
                    *arguments = std::mem::take(arguments)
                        .into_iter()
                        .filter_map(|range| {
                            let projected = project(range);
                            if projected.is_none() {
                                status = status.max(RecoverySearchStatus::Partial);
                            }
                            projected
                        })
                        .collect();
                }
                alternative
            })
            .collect();
        Self {
            alternatives,
            status,
        }
    }
}

enum Refinement {
    Verified,
    Incomplete(RecoverySearchStatus),
    Unavailable(RecoverySearchStatus),
    Excluded,
}

impl RobustMatcher {
    pub(crate) fn skips_recovery(&self) -> bool {
        matches!(self.recovery, super::RecoveryPlanState::Skipped)
    }

    pub(crate) fn canonical_precision_resolver(&self) -> Option<ConstraintResolver> {
        self.component
            .as_ref()
            .cloned()
            .map(ConstraintResolver::new)
    }

    pub(crate) fn canonical_candidate_verifier<'a>(
        &'a self,
        text: &'a str,
        resolver: Option<&'a ConstraintResolver>,
        frames: Option<&'a PredicateFrames>,
    ) -> Result<
        impl FnMut(&kfind_query::VerifiedSpan) -> (bool, RecoverySearchStatus) + 'a,
        ContextualQueryError,
    > {
        self.matcher
            .contextual_candidate_verifier(text, resolver, frames)
    }

    pub(crate) fn canonical_candidate_observer<'a>(
        &'a self,
        text: &'a str,
        resolver: Option<&'a ConstraintResolver>,
        frames: Option<&'a PredicateFrames>,
    ) -> Result<
        impl FnMut(&kfind_query::VerifiedSpan) -> PrecisionObservation + 'a,
        ContextualQueryError,
    > {
        self.matcher
            .contextual_candidate_observer(text, resolver, frames)
    }

    pub(crate) fn visit_canonical_precision(
        &self,
        input: &str,
        frames: Option<&PredicateFrames>,
        details: bool,
        observe_status: impl Fn(&kfind_query::VerifiedSpan) -> bool,
        emit: impl FnMut(PhraseMatch, Option<PrecisionObservation>) -> bool,
    ) -> Option<Result<(bool, RecoverySearchStatus), ContextualQueryError>> {
        if !self.skips_recovery() {
            return None;
        }
        let resolver = self.canonical_precision_resolver();
        Some(self.matcher.visit_contextual_precision(
            input,
            resolver.as_ref(),
            frames,
            details,
            observe_status,
            emit,
        ))
    }

    /// Applies syntax precision, adding frame checks when the caller supplies the resource.
    pub fn find_all_precision(
        &self,
        input: &str,
        frames: Option<&PredicateFrames>,
    ) -> Result<(Vec<RobustMatch>, RecoveryDiagnostics), ContextualQueryError> {
        let (matches, report) = self.find_all_precision_with_report(input, frames)?;
        Ok((matches, report.diagnostics))
    }

    /// Applies contextual precision and reports recovery completion for this input.
    pub fn find_all_precision_with_report(
        &self,
        input: &str,
        frames: Option<&PredicateFrames>,
    ) -> Result<(Vec<RobustMatch>, RecoverySearchReport), ContextualQueryError> {
        self.precision_for_atom_candidates(
            input,
            frames,
            None,
            PrecisionEvidence::None,
            &|_| true,
            None,
        )
    }

    pub(crate) fn precision_for_atom_candidates(
        &self,
        input: &str,
        frames: Option<&PredicateFrames>,
        candidates: Option<Vec<PhraseMatch>>,
        evidence: PrecisionEvidence<'_>,
        observe_status: &impl Fn(usize) -> bool,
        mut workspace: Option<&mut RecoveryWorkspace>,
    ) -> Result<(Vec<RobustMatch>, RecoverySearchReport), ContextualQueryError> {
        let resolver = self
            .component
            .as_ref()
            .map(|resource| ConstraintResolver::new(resource.clone()));
        let (mut details, canonical_details) = match evidence {
            PrecisionEvidence::None => (None, false),
            PrecisionEvidence::All(observations) => (Some(observations), true),
            PrecisionEvidence::Recovered(observations) => (Some(observations), false),
        };
        let (canonical, precision_status) = self.matcher.contextual_precision_with_status(
            input,
            resolver.as_ref(),
            frames,
            candidates,
            if canonical_details {
                details.as_deref_mut()
            } else {
                None
            },
            observe_status,
        )?;
        let (candidates, mut report) = self.find_with_recovery_workspace::<true, true>(
            input,
            canonical,
            &(),
            observe_status,
            workspace.as_deref_mut(),
        );
        report.status = report.status.max(precision_status);
        let diagnostics = &mut report.diagnostics;
        let mut verified = Vec::with_capacity(candidates.len());
        for mut candidate in candidates {
            if workspace
                .as_deref()
                .is_some_and(RecoveryWorkspace::exhausted)
            {
                break;
            }
            let Some(evidence) = candidate.recovery.as_mut() else {
                verified.push(candidate);
                continue;
            };
            if details.is_some()
                && workspace.as_deref_mut().is_some_and(|workspace| {
                    !workspace.reserve(4 * size_of::<((usize, usize), PrecisionObservation)>())
                })
            {
                break;
            }
            let mut observation = details.is_some().then(PrecisionObservation::default);
            let incomplete = match self.refine_recovery(
                input,
                &mut candidate.matched,
                evidence,
                resolver.as_ref(),
                frames,
                (observation.as_mut(), workspace.as_deref_mut()),
            )? {
                Refinement::Excluded => continue,
                Refinement::Verified => None,
                Refinement::Unavailable(status) => {
                    diagnostics.contextual_window_rejections += 1;
                    Some(status)
                }
                Refinement::Incomplete(status) => Some(status),
            };
            if let Some(status) = incomplete {
                evidence.contextual_incomplete = true;
                if observe_status(candidate.matched.span.start) {
                    report.status = report.status.max(status);
                }
                if let Some(observation) = &mut observation {
                    observation.status = observation.status.max(status);
                }
            }
            if let Some((observation, details)) = observation.zip(details.as_deref_mut()) {
                details.insert(
                    (candidate.matched.span.start, candidate.matched.span.end),
                    observation,
                );
            }
            verified.push(candidate);
        }
        Ok((verified, report))
    }

    fn refine_recovery(
        &self,
        input: &str,
        candidate: &mut PhraseMatch,
        evidence: &mut RecoveryEvidence,
        resolver: Option<&ConstraintResolver>,
        frames: Option<&PredicateFrames>,
        (mut observation, mut workspace): (
            Option<&mut PrecisionObservation>,
            Option<&mut RecoveryWorkspace>,
        ),
    ) -> Result<Refinement, ContextualQueryError> {
        let window = match contextual_window(input, evidence) {
            Ok(window) => window,
            Err(error) => {
                return Ok(Refinement::Unavailable(
                    ContextualUnavailable::Window(error).search_status(),
                ));
            }
        };
        let Some(edit) = window.normalized_span(evidence.raw_edit.clone()) else {
            return Ok(Refinement::Unavailable(RecoverySearchStatus::Partial));
        };
        let replacement = &evidence.analysis_input[evidence.analysis_edit.clone()];
        let repair = match RecoveredWindow::for_rule(&window, edit, replacement, evidence.rule) {
            Ok(repair) => repair,
            Err(RecoveryProjectionError::Window(error)) => {
                return Ok(Refinement::Unavailable(
                    ContextualUnavailable::Window(error).search_status(),
                ));
            }
            Err(RecoveryProjectionError::InvalidMapping) => {
                return Ok(Refinement::Unavailable(RecoverySearchStatus::Partial));
            }
        };

        let mut excluded = false;
        for contextual in self
            .matcher
            .contextual_recovery(repair.analysis(), resolver, frames)?
        {
            let hit = contextual.hit;
            let Some(matched) = project_match(&repair, &hit.matched, evidence.rule) else {
                continue;
            };
            if matched.span != candidate.span {
                continue;
            }
            let alternatives = match hit.alternatives {
                Ok(alternatives) => alternatives,
                Err(reason) => return Ok(Refinement::Incomplete(reason.search_status())),
            };
            if hit.disposition != ContextualDisposition::Retain {
                excluded = true;
                continue;
            }
            let partial = hit
                .partial_span
                .clone()
                .and_then(|span| repair.raw_span(span));
            let construction = contextual.construction.as_ref().and_then(|proof| {
                Some(ContextualConstructionEvidence {
                    requirement: proof.requirement,
                    support: proof.support,
                    anchor: repair.raw_span(proof.anchor.clone())?,
                    analyzed: repair.raw_span(proof.analyzed.clone())?,
                })
            });
            if partial.is_none() && hit.partial_span.is_some()
                || construction.is_none() && contextual.construction.is_some()
            {
                return Ok(Refinement::Unavailable(RecoverySearchStatus::Partial));
            }
            if workspace.as_deref_mut().is_some_and(|workspace| {
                let observed = if observation.is_some() {
                    alternatives.capacity() * size_of::<ContextualAlternative>()
                        + alternatives
                            .iter()
                            .map(|alternative| {
                                (alternative.observed_subjects.capacity()
                                    + alternative.observed_objects.capacity())
                                    * size_of::<Range<usize>>()
                            })
                            .sum::<usize>()
                } else {
                    0
                };
                !workspace.replace(
                    evidence.analysis_input.capacity()
                        + super::retained_phrase_bytes(candidate)
                        + super::retained_phrase_bytes(&evidence.analysis_match),
                    observed
                        + repair.analysis().len()
                        + super::retained_phrase_bytes(&matched)
                        + super::retained_phrase_bytes(&hit.matched),
                )
            }) {
                return Ok(Refinement::Unavailable(
                    RecoverySearchStatus::VerificationLimit,
                ));
            }
            *candidate = matched;
            evidence.raw_window = repair.raw_window();
            evidence.analysis_edit = repair.analysis_edit();
            evidence.analysis_input = repair.analysis().to_owned();
            evidence.analysis_match = hit.matched;
            evidence.raw_contextual_range = partial;
            evidence.raw_construction = construction;
            evidence.verification = if frames.is_some() {
                RecoveryVerification::FramePrecision
            } else {
                RecoveryVerification::SyntaxPrecision
            };
            if let Some(observation) = observation.take() {
                *observation = PrecisionObservation::project(
                    Ok(alternatives),
                    RecoverySearchStatus::Complete,
                    |span| repair.raw_span(span),
                );
            }
            if evidence.raw_contextual_range.is_some() {
                return Ok(Refinement::Incomplete(RecoverySearchStatus::Partial));
            }
            return Ok(Refinement::Verified);
        }
        if excluded {
            Ok(Refinement::Excluded)
        } else {
            Ok(Refinement::Unavailable(RecoverySearchStatus::Partial))
        }
    }
}

fn contextual_window<'a>(
    input: &'a str,
    evidence: &RecoveryEvidence,
) -> Result<AnalysisWindowRef<'a>, AnalysisWindowError> {
    let limits = DEFAULT_ANALYSIS_WINDOW_LIMITS;
    let raw = evidence.raw_window.clone();
    let previous = checked_adjacent_token_span(
        input.as_bytes(),
        raw.start,
        AdjacentTokenDirection::Previous,
        limits.max_raw_bytes,
    )?;
    let next = checked_adjacent_token_span(
        input.as_bytes(),
        raw.end,
        AdjacentTokenDirection::Next,
        limits.max_raw_bytes,
    )?;
    let range =
        previous.map_or(raw.start, |side| side.start)..next.map_or(raw.end, |side| side.end);
    if range.len() > limits.max_raw_bytes {
        return Err(AnalysisWindowError::RawBytes {
            minimum: range.len(),
            limit: limits.max_raw_bytes,
        });
    }
    let text = &input[range.clone()];
    AnalysisWindowRef::from_raw(range, text, limits.max_normalized_scalars)
}
