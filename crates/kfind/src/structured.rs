use kfind_matcher::structured::{InputFormat, ProjectedMatch};

use crate::{
    BoundaryPolicy, CompileMatcherError, CompileOptions, Engine, ExpandMode, InputScope,
    MatchLimitExceeded, Matcher, NormalizationMode, SearchDiagnostics,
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
}

impl Engine {
    /// Prepares a search query for reuse.
    pub fn compile_search(
        &self,
        query: &str,
        options: SearchQueryOptions,
    ) -> Result<Matcher, CompileMatcherError> {
        let boundary = match options.mode {
            SearchMode::Smart => BoundaryPolicy::Smart,
            SearchMode::Exact => BoundaryPolicy::Token,
            SearchMode::Broad => BoundaryPolicy::Any,
            SearchMode::Literal => {
                if options.derived || options.max_gap.is_some() {
                    return Err(CompileMatcherError::LiteralSearchOptions);
                }
                return self.compile_literal(query);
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
        self.compile(query, &compile)
    }

    /// Compiles and runs a one-shot search against a source.
    pub fn search(
        &self,
        source: &str,
        query: &str,
        query_options: SearchQueryOptions,
        source_options: SourceOptions<'_>,
    ) -> Result<ScopedSearchResult, CompileMatcherError> {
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
}

impl Matcher {
    /// Searches the selected source regions and returns original UTF-8 ranges.
    #[must_use]
    pub fn search(&self, source: &str, options: SourceOptions<'_>) -> ScopedSearchResult {
        let view = options.scope.for_extension(options.extension);
        let diagnostics = SearchDiagnostics::default();
        let mut matches = Vec::new();
        let limit = options.limit.unwrap_or(usize::MAX);
        let complete = self
            .inner
            .visit_structured_matches(source, view, &diagnostics, |hit| {
                if matches.len() == limit {
                    return false;
                }
                matches.push(hit);
                true
            });
        ScopedSearchResult {
            matches,
            limit_reached: !complete,
            structural_verification_incomplete: diagnostics.structural_verification_incomplete(),
        }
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
