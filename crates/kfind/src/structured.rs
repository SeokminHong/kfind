use kfind_matcher::structured::{InputFormat, ProjectedMatch, SearchFeatures, SearchProgram};
pub use kfind_query::SearchMode;
use kfind_query::{CompileOptions, QueryPlan, compile_literal_query, compile_query};
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

pub use kfind_matcher::structured::{ComponentRequirement, SearchPolicyError};

use crate::{
    CompileMatcherError, Engine, InputScope, MatchLimitExceeded, Matcher, SearchDiagnostics,
    SearchStatus,
};

/// Selects the search behavior shared by one-shot and prepared queries.
#[derive(Clone, Copy, Debug, Default)]
pub struct SearchQueryOptions {
    pub mode: SearchMode,
    pub derived: bool,
    pub max_gap: Option<usize>,
    pub fuzzy: bool,
    pub precise: bool,
}

impl SearchQueryOptions {
    /// Validates input-independent policy and identifies queries that use the lexicon.
    pub fn requires_lexicon(self) -> Result<bool, SearchCompileError> {
        self.features().map(|(_, compile)| compile.is_some())
    }

    fn features(self) -> Result<(SearchFeatures, Option<CompileOptions>), SearchCompileError> {
        if self.mode == SearchMode::Literal {
            if self.derived || self.max_gap.is_some() || self.fuzzy || self.precise {
                return Err(SearchCompileError::LiteralSearchOptions);
            }
            return Ok((SearchFeatures::default(), None));
        }
        let compile = self.mode.compile_options(self.derived, self.max_gap);
        SearchFeatures::validate(
            compile.boundary,
            compile.normalization,
            self.fuzzy,
            self.precise,
        )
        .map(|features| (features, Some(compile)))
        .map_err(SearchCompileError::Policy)
    }
}

/// Invalid settings or query compilation failure in the scoped search API.
#[derive(Debug)]
#[non_exhaustive]
pub enum SearchCompileError {
    Query(CompileMatcherError),
    LiteralSearchOptions,
    Policy(SearchPolicyError),
}

impl Display for SearchCompileError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Query(error) => Display::fmt(error, formatter),
            Self::LiteralSearchOptions => {
                formatter.write_str("literal search cannot use morphology options")
            }
            Self::Policy(error) => Display::fmt(error, formatter),
        }
    }
}

impl Error for SearchCompileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Query(error) => Some(error),
            Self::Policy(error) => Some(error),
            _ => None,
        }
    }
}

/// A resource-independent query plan built before component loading.
pub struct PreparedSearchQuery {
    plan: Arc<QueryPlan>,
    features: SearchFeatures,
}

impl PreparedSearchQuery {
    #[must_use]
    pub fn component_requirement(&self) -> ComponentRequirement {
        self.features.component_requirement(&self.plan)
    }

    /// Indicates whether a profile supplying predicate frames must load them for this query.
    #[must_use]
    pub fn uses_predicate_frames(&self) -> bool {
        self.features.precise()
    }

    /// Compiles with the component resource installed in the supplied engine.
    pub fn compile(self, engine: &Engine) -> Result<SearchMatcher, SearchCompileError> {
        if engine.component_resource.is_none()
            && self.component_requirement() == ComponentRequirement::Required
        {
            return Err(SearchCompileError::Query(
                CompileMatcherError::ComponentResourceRequired,
            ));
        }
        let frames = if self.uses_predicate_frames() {
            engine.predicate_frames.clone()
        } else {
            None
        };
        let program = SearchProgram::compile(
            self.plan,
            engine.component_resource.clone(),
            self.features,
            frames,
        )
        .map_err(|error| SearchCompileError::Query(error.into()))?;
        Ok(SearchMatcher { program })
    }
}

impl Engine {
    /// Prepares a search query for reuse.
    pub fn compile_search(
        &self,
        query: &str,
        options: SearchQueryOptions,
    ) -> Result<SearchMatcher, SearchCompileError> {
        self.prepare_search_query(query, options)?.compile(self)
    }

    pub(crate) fn prepare_search_query(
        &self,
        query: &str,
        options: SearchQueryOptions,
    ) -> Result<PreparedSearchQuery, SearchCompileError> {
        let (features, compile) = options.features()?;
        let Some(compile) = compile else {
            let plan = compile_literal_query(query, &self.analyzer)
                .map_err(|error| SearchCompileError::Query(error.into()))?;
            return Ok(PreparedSearchQuery {
                plan: Arc::new(plan),
                features,
            });
        };
        let plan = compile_query(query, &compile, &self.analyzer)
            .map_err(|error| SearchCompileError::Query(error.into()))?;
        features
            .validate_plan(&plan)
            .map_err(SearchCompileError::Policy)?;
        Ok(PreparedSearchQuery {
            plan: Arc::new(plan),
            features,
        })
    }

    /// Compiles and runs a one-shot search against a source.
    pub fn search(
        &self,
        source: &str,
        query: &str,
        query_options: SearchQueryOptions,
        source_options: SourceOptions<'_>,
    ) -> Result<ScopedSearchResult, SearchCompileError> {
        Ok(self
            .compile_search(query, query_options)?
            .search(source, source_options))
    }
}

/// Selects the portion of an input to search and bounds returned results.
#[derive(Clone, Copy, Debug, Default)]
pub struct SourceOptions<'a> {
    pub scope: InputScope,
    pub extension: &'a str,
    pub limit: Option<usize>,
    pub details: bool,
}

#[derive(Debug)]
#[non_exhaustive]
pub struct ScopedSearchResult {
    pub matches: Vec<ProjectedMatch>,
    pub progress: SearchProgress,
}

/// How the match enumeration ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum SearchEnumeration {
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
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct SearchProgress {
    pub enumeration: SearchEnumeration,
    pub verification: SearchStatus,
    pub precision_profile: Option<crate::PrecisionProfile>,
}

/// A reusable search whose input handling, recovery and precision share one policy.
#[derive(Debug)]
pub struct SearchMatcher {
    pub(crate) program: SearchProgram,
}

impl SearchMatcher {
    /// Looks up the query analysis referenced by a detailed match origin.
    #[must_use]
    pub fn analysis(
        &self,
        query_atom_index: usize,
        analysis_index: u16,
    ) -> Option<&crate::Analysis> {
        self.program
            .standard()
            .plan()
            .atoms
            .get(query_atom_index)?
            .analyses
            .get(usize::from(analysis_index))
    }

    /// Searches the selected source regions and returns original UTF-8 ranges.
    #[must_use]
    pub fn search(&self, source: &str, options: SourceOptions<'_>) -> ScopedSearchResult {
        let mut matches = Vec::new();
        let progress = self.visit_matches(source, options, |hit| {
            matches.push(hit);
            true
        });
        ScopedSearchResult { matches, progress }
    }

    /// Searches just far enough to return the first match, when one exists.
    #[must_use]
    pub fn search_first(&self, source: &str, options: SourceOptions<'_>) -> ScopedSearchResult {
        self.search(
            source,
            SourceOptions {
                limit: Some(1),
                ..options
            },
        )
    }

    /// Visits physical matches in search order. Return false from the callback to stop.
    pub fn visit_matches(
        &self,
        source: &str,
        options: SourceOptions<'_>,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> SearchProgress {
        if options.limit == Some(0) {
            return SearchProgress {
                enumeration: SearchEnumeration::Limited,
                verification: self.program.initial_status(),
                precision_profile: self.program.precision_profile(),
            };
        }
        let view = options.scope.for_extension(options.extension);
        let diagnostics = SearchDiagnostics::default();
        let mut emitted = 0;
        let mut enumeration = SearchEnumeration::Complete;
        let (_, status) =
            self.program
                .visit_source_matches(source, view, &diagnostics, options.details, |hit| {
                    emitted += 1;
                    if !emit(hit) {
                        enumeration = SearchEnumeration::Stopped;
                        return false;
                    }
                    if options.limit == Some(emitted) {
                        enumeration = SearchEnumeration::Limited;
                        return false;
                    }
                    true
                });
        SearchProgress {
            enumeration,
            precision_profile: self.program.precision_profile(),
            verification: if diagnostics.structural_verification_incomplete() {
                status.max(SearchStatus::Partial)
            } else {
                status
            },
        }
    }
}

impl Matcher {
    /// Searches independent logical regions and returns physical UTF-8 coordinates.
    ///
    /// Explicit literal queries use the physical source. To apply contextual or recovery
    /// matchers to logical text, visit regions with [`InputFormat::visit`] and project
    /// evidence ranges with [`crate::LogicalRegion::source_ranges`].
    pub fn find_all_structured(
        &self,
        source: &str,
        format: InputFormat,
        max_matches: usize,
        diagnostics: &SearchDiagnostics,
    ) -> Result<Vec<ProjectedMatch>, MatchLimitExceeded> {
        self.inner
            .find_all_structured(source, format, max_matches, diagnostics)
    }
}
