use super::PrecisionProfile;
use crate::{SearchDiagnostics, SearchStatus};

/// How the match enumeration ended.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub enum SearchEnumeration {
    #[default]
    Complete,
    Limited,
    Stopped,
}

impl SearchEnumeration {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Limited => "limited",
            Self::Stopped => "stopped",
        }
    }
}

/// Enumeration and verification have independent completion states.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub struct SearchProgress {
    pub enumeration: SearchEnumeration,
    pub verification: SearchStatus,
    pub precision_profile: Option<PrecisionProfile>,
    /// Whether bounded Markdown processing could leave cross-region presentation unresolved.
    pub presentation_limited: bool,
}

impl SearchProgress {
    #[must_use]
    pub const fn new(
        enumeration: SearchEnumeration,
        verification: SearchStatus,
        precision_profile: Option<PrecisionProfile>,
    ) -> Self {
        Self {
            enumeration,
            verification,
            precision_profile,
            presentation_limited: false,
        }
    }

    pub fn observe_verification(&mut self, status: SearchStatus, diagnostics: &SearchDiagnostics) {
        self.presentation_limited |= diagnostics.presentation_limited();
        self.verification = self.verification.max(status);
        if diagnostics.structural_verification_incomplete() {
            self.verification = self.verification.max(SearchStatus::Partial);
        }
    }
}
