//! Anchor matching and local morphology verification.

mod anchor;
mod boundary;
mod diagnostics;
mod morph;
#[cfg(feature = "robust")]
pub mod robust;
pub mod structured;
mod window;

pub use anchor::{AnchorBuildError, AnchorBuildLimits, AnchorEngine, AnchorHit, AnchorHits};
pub use boundary::{BoundaryVerifier, is_token_character};
pub use diagnostics::{SearchDiagnostics, SearchStatus};
pub use morph::{
    CandidateExpr, CandidatePlan, LocalAnalysisCandidate, MatchLimitExceeded, MorphMatcher,
    MorphMatcherBuildError, VerificationCounters,
};
#[cfg(feature = "contextual-evidence")]
pub use morph::{
    ContextualAlternative, ContextualClauseArgument, ContextualCompoundPredicate,
    ContextualConstructionEvidence, ContextualConstructionMatch, ContextualConstructionRequirement,
    ContextualConstructionSupport, ContextualDisposition, ContextualMatch,
    ContextualPredicateEnding, ContextualQueryError, ContextualRelativeClause, ContextualSummary,
    ContextualUnavailable, FrameSupport, PredicateIdentity,
};
pub use window::{
    AnalysisWindow, AnalysisWindowError, AnalysisWindowLimits, DEFAULT_ANALYSIS_WINDOW_LIMITS,
};
