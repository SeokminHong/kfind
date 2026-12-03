//! Opt-in access to kfind's mutable query-planning internals.
//!
//! Use these bindings to assemble lexicons, inspect query plans, and examine
//! contextual evidence. [`crate::Engine::compile`] prepares general searches.

use crate::{
    CompileMatcherError, CompileOptions, Engine, Matcher, SearchCompileError, SearchQueryOptions,
};
use kfind_data::DataError;
use kfind_matcher::MorphMatcher;
#[cfg(feature = "robust")]
pub use kfind_matcher::robust::{
    RecoveryDiagnostics, RecoveryEvidence, RecoveryRule, RecoverySearchReport,
    RecoverySearchStatus, RecoveryVerification, RobustMatch, RobustMatcher, RobustnessPolicy,
};
use std::sync::Arc;

pub use crate::structured::{ComponentRequirement, PreparedSearchQuery};
pub use kfind_query::{Lexicons, QueryComposition, QueryPlan};

/// A compiled morphology-only query over UTF-8 byte slices.
#[derive(Debug)]
pub struct MorphologyMatcher {
    pub(crate) inner: Arc<MorphMatcher>,
}

/// A research surface exposing the contextual analysis of candidates.
#[cfg(feature = "contextual-evidence")]
#[derive(Debug)]
pub struct ContextualMatcher {
    pub(crate) matcher: MorphologyMatcher,
    pub(crate) resolver: Option<kfind_morph::ConstraintResolver>,
}

/// Plans a query before loading the component required by the distribution profile.
pub fn prepare_search_query(
    engine: &Engine,
    query: &str,
    options: SearchQueryOptions,
) -> Result<PreparedSearchQuery, SearchCompileError> {
    engine.prepare_search_query(query, options)
}

/// Opt-in constructors for caller-assembled lexicons.
pub trait EngineExt: Sized {
    /// Creates an engine from caller-configured lexicons.
    #[must_use]
    fn from_lexicons(lexicons: Lexicons) -> Self;

    /// Creates an engine from caller-configured lexicons and a component resource.
    fn from_lexicons_with_component(
        lexicons: Lexicons,
        component_resource: impl Into<Vec<u8>>,
    ) -> Result<Self, DataError>;

    fn compile_morphology(
        &self,
        query: &str,
        options: &CompileOptions,
    ) -> Result<Matcher, CompileMatcherError>;

    fn compile_literal(&self, text: &str) -> Result<Matcher, CompileMatcherError>;

    #[cfg(feature = "robust")]
    fn compile_robust(
        &self,
        query: &str,
        options: &CompileOptions,
        policy: RobustnessPolicy,
    ) -> Result<RobustMatcher, CompileMatcherError>;

    #[cfg(feature = "contextual-evidence")]
    fn compile_contextual(
        &self,
        query: &str,
        options: &CompileOptions,
    ) -> Result<ContextualMatcher, CompileMatcherError>;
}

impl EngineExt for Engine {
    fn from_lexicons(lexicons: Lexicons) -> Self {
        Self::from_lexicons(lexicons)
    }

    fn from_lexicons_with_component(
        lexicons: Lexicons,
        component_resource: impl Into<Vec<u8>>,
    ) -> Result<Self, DataError> {
        Self::from_lexicons_with_component(lexicons, component_resource)
    }

    fn compile_morphology(
        &self,
        query: &str,
        options: &CompileOptions,
    ) -> Result<Matcher, CompileMatcherError> {
        Self::compile_morphology(self, query, options)
    }

    fn compile_literal(&self, text: &str) -> Result<Matcher, CompileMatcherError> {
        Self::compile_literal(self, text)
    }

    #[cfg(feature = "robust")]
    fn compile_robust(
        &self,
        query: &str,
        options: &CompileOptions,
        policy: RobustnessPolicy,
    ) -> Result<RobustMatcher, CompileMatcherError> {
        Self::compile_robust(self, query, options, policy)
    }

    #[cfg(feature = "contextual-evidence")]
    fn compile_contextual(
        &self,
        query: &str,
        options: &CompileOptions,
    ) -> Result<ContextualMatcher, CompileMatcherError> {
        Self::compile_contextual(self, query, options)
    }
}

/// Opt-in access to a matcher's compiled query plan.
pub trait MatcherExt {
    /// Returns the mutable expert query-plan representation.
    #[must_use]
    fn plan(&self) -> &QueryPlan;
}

impl MatcherExt for Matcher {
    fn plan(&self) -> &QueryPlan {
        self.inner.plan()
    }
}

impl MatcherExt for crate::SearchMatcher {
    fn plan(&self) -> &QueryPlan {
        self.program.standard().plan()
    }
}

#[cfg(feature = "contextual-evidence")]
impl MatcherExt for ContextualMatcher {
    fn plan(&self) -> &QueryPlan {
        self.matcher().plan()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CompileOptions;

    #[test]
    fn expert_traits_require_explicit_opt_in() {
        let lexicons = Lexicons::embedded().unwrap();
        let engine = Engine::from_lexicons(lexicons);
        let matcher = engine
            .compile_morphology("걷다", &CompileOptions::default())
            .unwrap();

        assert_eq!(matcher.plan().atoms.len(), 1);
    }
}
