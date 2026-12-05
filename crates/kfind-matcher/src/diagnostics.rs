use std::cell::Cell;
use std::ops::Range;

/// Completion of the requested verification policy.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum SearchStatus {
    #[default]
    Complete,
    Partial,
    MissingResource,
    VerificationLimit,
    Unsupported,
    Failed,
}

impl SearchStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Partial => "partial",
            Self::Unsupported => "unsupported",
            Self::MissingResource => "missing-resource",
            Self::VerificationLimit => "verification-limit",
            Self::Failed => "failed",
        }
    }
}

/// Caller-owned diagnostics accumulated across searches in one scope.
///
/// A false flag does not guarantee exhaustive search: early exits, unsupported
/// morphology, and inputs outside the search scope are not diagnosed here.
#[derive(Debug, Default)]
pub struct SearchDiagnostics {
    structural_verification_incomplete: Cell<bool>,
    presentation_limited: Cell<bool>,
    verification_starts: Option<Range<usize>>,
    candidate_batch_peak: Cell<usize>,
    candidate_batch_retries: Cell<usize>,
    recovery_batch_reservation_peak: Cell<usize>,
}

impl SearchDiagnostics {
    /// Reports the accounted canonical-batch peak and the number of retries.
    #[doc(hidden)]
    pub fn candidate_workspace_observation(&self) -> (usize, usize) {
        (
            self.candidate_batch_peak.get(),
            self.candidate_batch_retries.get(),
        )
    }

    /// Returns the largest modeled recovery reservation in a batch.
    #[doc(hidden)]
    pub fn recovery_workspace_reservation_peak(&self) -> usize {
        self.recovery_batch_reservation_peak.get()
    }

    #[cfg(feature = "robust")]
    pub(crate) fn observe_recovery_batch(&self, bytes: usize) {
        self.recovery_batch_reservation_peak
            .set(self.recovery_batch_reservation_peak.get().max(bytes));
    }

    #[cfg(feature = "robust")]
    pub(crate) fn observe_candidate_batch(&self, bytes: usize) {
        self.candidate_batch_peak
            .set(self.candidate_batch_peak.get().max(bytes));
    }

    #[cfg(feature = "robust")]
    pub(crate) fn retry_candidate_batch(&self) {
        self.candidate_batch_retries
            .set(self.candidate_batch_retries.get() + 1);
    }

    /// Limits contextual diagnostic aggregation to committed source starts.
    /// The caller still supplies the surrounding input needed by the verifier.
    #[must_use]
    pub fn with_verification_starts(starts: Range<usize>) -> Self {
        Self {
            verification_starts: Some(starts),
            ..Self::default()
        }
    }

    pub(crate) fn for_verification_starts(&self, mut starts: Range<usize>) -> Self {
        if let Some(outer) = &self.verification_starts {
            starts.start = starts.start.max(outer.start);
            starts.end = starts.end.min(outer.end);
        }
        Self::with_verification_starts(starts)
    }

    #[cfg(feature = "robust")]
    pub(crate) fn observes_verification_start(&self, at: impl FnOnce() -> usize) -> bool {
        self.verification_starts
            .as_ref()
            .is_none_or(|starts| starts.contains(&at()))
    }

    /// Whether a structural candidate could not be evaluated in this scope.
    #[must_use]
    pub fn structural_verification_incomplete(&self) -> bool {
        self.structural_verification_incomplete.get()
    }

    pub(crate) fn record_unavailable(&self) {
        self.structural_verification_incomplete.set(true);
    }

    pub(crate) fn presentation_limited(&self) -> bool {
        self.presentation_limited.get()
    }

    pub(crate) fn record_presentation_limit(&self) {
        self.presentation_limited.set(true);
    }
}
