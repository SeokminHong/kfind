use kfind_data::PredicateFrames;
use kfind_morph::ConstraintResolver;
use kfind_query::PhraseMatch;

use super::{
    RecoveredWindow, RecoveryDiagnostics, RecoveryEvidence, RecoverySearchReport,
    RecoverySearchStatus, RecoveryVerification, RobustMatch, RobustMatcher, project_match,
};
use crate::morph::{AdjacentTokenDirection, adjacent_token_span};
use crate::window::AnalysisWindowRef;
use crate::{
    ContextualConstructionEvidence, ContextualDisposition, ContextualQueryError,
    DEFAULT_ANALYSIS_WINDOW_LIMITS,
};

impl RobustMatcher {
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
        self.precision_for_atom_candidates(input, frames, None)
    }

    pub(crate) fn precision_for_atom_candidates(
        &self,
        input: &str,
        frames: Option<&PredicateFrames>,
        candidates: Option<Vec<PhraseMatch>>,
    ) -> Result<(Vec<RobustMatch>, RecoverySearchReport), ContextualQueryError> {
        let resolver = self
            .component
            .as_ref()
            .map(|resource| ConstraintResolver::new(resource.clone()));
        let (canonical, precision_status) = self.matcher.contextual_precision_with_status(
            input,
            resolver.as_ref(),
            frames,
            candidates,
        )?;
        let (candidates, mut report) =
            self.find_with_canonical::<true, true>(input, canonical, &());
        report.status = report.status.max(precision_status);
        let diagnostics = &mut report.diagnostics;
        let mut verified = Vec::with_capacity(candidates.len());
        for mut candidate in candidates {
            let Some(evidence) = candidate.recovery.as_mut() else {
                verified.push(candidate);
                continue;
            };
            let Some(window) = contextual_window(input, evidence) else {
                diagnostics.contextual_window_rejections += 1;
                continue;
            };
            let Some(edit) = window.normalized_span(evidence.raw_edit.clone()) else {
                diagnostics.contextual_window_rejections += 1;
                continue;
            };
            let replacement = &evidence.analysis_input[evidence.analysis_edit.clone()];
            let Some(repair) = RecoveredWindow::for_rule(&window, edit, replacement, evidence.rule)
            else {
                diagnostics.contextual_window_rejections += 1;
                continue;
            };
            for contextual in self.matcher.find_all_with_contextual_construction(
                repair.analysis(),
                resolver.as_ref(),
                frames,
            )? {
                let hit = contextual.hit;
                if hit.disposition != ContextualDisposition::Retain {
                    continue;
                }
                let Some(matched) = project_match(&repair, &hit.matched, evidence.rule) else {
                    continue;
                };
                if matched.span == candidate.matched.span {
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
                    if (partial.is_none() && hit.partial_span.is_some())
                        || (construction.is_none() && contextual.construction.is_some())
                    {
                        diagnostics.contextual_window_rejections += 1;
                        break;
                    }
                    candidate.matched = matched;
                    evidence.raw_window = repair.raw_window();
                    evidence.analysis_edit = repair.analysis_edit();
                    evidence.analysis_input = repair.analysis().to_owned();
                    evidence.analysis_match = hit.matched;
                    evidence.contextual_incomplete = hit.alternatives.is_err();
                    if evidence.contextual_incomplete {
                        report.status = report.status.max(RecoverySearchStatus::Partial);
                    }
                    evidence.raw_contextual_range = partial;
                    evidence.raw_construction = construction;
                    evidence.verification = if frames.is_some() {
                        RecoveryVerification::FramePrecision
                    } else {
                        RecoveryVerification::SyntaxPrecision
                    };
                    verified.push(candidate);
                    break;
                }
            }
        }
        if diagnostics.contextual_window_rejections != 0 {
            report.status = report.status.max(RecoverySearchStatus::Partial);
        }
        Ok((verified, report))
    }
}

fn contextual_window<'a>(
    input: &'a str,
    evidence: &RecoveryEvidence,
) -> Option<AnalysisWindowRef<'a>> {
    let limits = DEFAULT_ANALYSIS_WINDOW_LIMITS;
    let raw = evidence.raw_window.clone();
    let previous = adjacent_token_span(
        input.as_bytes(),
        raw.start,
        AdjacentTokenDirection::Previous,
        limits.max_raw_bytes,
    )
    .ok()?;
    let next = adjacent_token_span(
        input.as_bytes(),
        raw.end,
        AdjacentTokenDirection::Next,
        limits.max_raw_bytes,
    )
    .ok()?;
    let range =
        previous.map_or(raw.start, |side| side.start)..next.map_or(raw.end, |side| side.end);
    if range.len() > limits.max_raw_bytes {
        return None;
    }
    let text = &input[range.clone()];
    AnalysisWindowRef::from_raw(range, text, limits.max_normalized_scalars).ok()
}
