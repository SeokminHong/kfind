use kfind_matcher::MorphMatcher;
use kfind_matcher::structured::{InputFormat, ProjectedMatch};
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

#[cfg(feature = "robust")]
use kfind_matcher::structured::AdvancedSearch;

use crate::{
    BoundaryPolicy, CompileMatcherError, CompileOptions, Engine, ExpandMode, InputScope,
    MatchLimitExceeded, Matcher, NormalizationMode, SearchDiagnostics, SearchStatus,
};

/// Selects the boundary and expansion behavior of a search.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SearchMode {
    #[default]
    Smart,
    Exact,
    Broad,
    Literal,
}

/// Selects the search behavior shared by one-shot and prepared queries.
#[derive(Clone, Copy, Debug, Default)]
pub struct SearchQueryOptions {
    pub mode: SearchMode,
    pub derived: bool,
    pub max_gap: Option<usize>,
    pub fuzzy: bool,
    pub precise: bool,
}

/// Invalid settings or query compilation failure in the scoped search API.
#[derive(Debug)]
#[non_exhaustive]
pub enum SearchCompileError {
    Query(CompileMatcherError),
    LiteralSearchOptions,
    SearchFeatureUnavailable(&'static str),
}

impl Display for SearchCompileError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Query(error) => Display::fmt(error, formatter),
            Self::LiteralSearchOptions => {
                formatter.write_str("literal search cannot use morphology options")
            }
            Self::SearchFeatureUnavailable(feature) => {
                write!(formatter, "{feature} search is unavailable in this build")
            }
        }
    }
}

impl Error for SearchCompileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Query(error) => Some(error),
            _ => None,
        }
    }
}

impl Engine {
    /// Prepares a search query for reuse.
    pub fn compile_search(
        &self,
        query: &str,
        options: SearchQueryOptions,
    ) -> Result<SearchMatcher, SearchCompileError> {
        let boundary = match options.mode {
            SearchMode::Smart => BoundaryPolicy::Smart,
            SearchMode::Exact => BoundaryPolicy::Token,
            SearchMode::Broad => BoundaryPolicy::Any,
            SearchMode::Literal => {
                if options.derived || options.max_gap.is_some() || options.fuzzy || options.precise
                {
                    return Err(SearchCompileError::LiteralSearchOptions);
                }
                return self
                    .compile_literal(query)
                    .map(|matcher| SearchMatcher::standard(matcher.inner))
                    .map_err(SearchCompileError::Query);
            }
        };
        let mut compile = CompileOptions {
            boundary,
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        };
        if options.derived {
            compile.expand = ExpandMode::Derivation;
        }
        if let Some(max_gap) = options.max_gap {
            compile.phrase.max_gap = max_gap;
        }
        let matcher = self
            .compile(query, &compile)
            .map_err(SearchCompileError::Query)?;
        if !options.fuzzy && !options.precise {
            return Ok(SearchMatcher::standard(matcher.inner));
        }
        self.with_advanced_search(matcher, options)
    }

    fn with_advanced_search(
        &self,
        matcher: Matcher,
        options: SearchQueryOptions,
    ) -> Result<SearchMatcher, SearchCompileError> {
        #[cfg(feature = "robust")]
        {
            if options.precise && !cfg!(feature = "contextual-evidence") {
                return Err(SearchCompileError::SearchFeatureUnavailable("precise"));
            }
            let advanced = AdvancedSearch::new(
                Arc::clone(&matcher.inner),
                self.component_resource.clone(),
                options.fuzzy,
                options.precise,
            );
            Ok(SearchMatcher {
                inner: matcher.inner,
                advanced: Some(advanced),
            })
        }
        #[cfg(not(feature = "robust"))]
        {
            drop(matcher);
            let feature = if options.precise { "precise" } else { "fuzzy" };
            Err(SearchCompileError::SearchFeatureUnavailable(feature))
        }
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
}

#[derive(Debug)]
#[non_exhaustive]
pub struct ScopedSearchResult {
    pub matches: Vec<ProjectedMatch>,
    pub limit_reached: bool,
    pub structural_verification_incomplete: bool,
    pub status: SearchStatus,
}

/// Completion of a match traversal and the verification performed during it.
#[derive(Debug)]
#[non_exhaustive]
pub struct SearchVisitResult {
    pub completed: bool,
    pub structural_verification_incomplete: bool,
    pub status: SearchStatus,
}

/// A reusable search whose input handling, recovery and precision share one policy.
#[derive(Debug)]
pub struct SearchMatcher {
    pub(crate) inner: Arc<MorphMatcher>,
    #[cfg(feature = "robust")]
    advanced: Option<AdvancedSearch>,
}

impl SearchMatcher {
    fn standard(inner: Arc<MorphMatcher>) -> Self {
        Self {
            inner,
            #[cfg(feature = "robust")]
            advanced: None,
        }
    }

    /// Searches the selected source regions and returns original UTF-8 ranges.
    #[must_use]
    pub fn search(&self, source: &str, options: SourceOptions<'_>) -> ScopedSearchResult {
        let mut matches = Vec::new();
        let limit = options.limit.unwrap_or(usize::MAX);
        let outcome = self.visit_matches(source, options.scope, options.extension, |hit| {
            if matches.len() == limit {
                return false;
            }
            matches.push(hit);
            true
        });
        ScopedSearchResult {
            matches,
            limit_reached: !outcome.completed,
            structural_verification_incomplete: outcome.structural_verification_incomplete,
            status: outcome.status,
        }
    }

    /// Visits physical matches in search order. Return false from the callback to stop.
    pub fn visit_matches(
        &self,
        source: &str,
        scope: InputScope,
        extension: &str,
        emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> SearchVisitResult {
        let view = scope.for_extension(extension);
        let diagnostics = SearchDiagnostics::default();
        #[cfg(feature = "robust")]
        if let Some(search) = &self.advanced {
            let (completed, status) = search.visit(source, view, &diagnostics, emit);
            return SearchVisitResult {
                completed,
                structural_verification_incomplete: diagnostics
                    .structural_verification_incomplete(),
                status,
            };
        }
        let completed = self
            .inner
            .visit_structured_matches(source, view, &diagnostics, emit);
        let structural_verification_incomplete = diagnostics.structural_verification_incomplete();
        SearchVisitResult {
            completed,
            structural_verification_incomplete,
            status: if structural_verification_incomplete {
                SearchStatus::Partial
            } else {
                SearchStatus::Complete
            },
        }
    }
}

impl Matcher {
    /// Runs a scoped search with the low-level morphology configuration.
    #[must_use]
    pub fn search(&self, source: &str, options: SourceOptions<'_>) -> ScopedSearchResult {
        SearchMatcher::standard(Arc::clone(&self.inner)).search(source, options)
    }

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
