use std::cell::Cell;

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
}

impl SearchDiagnostics {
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
