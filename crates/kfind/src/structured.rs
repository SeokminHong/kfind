use kfind_matcher::structured::{InputFormat, ProjectedMatch};
use std::error::Error;
use std::fmt::{self, Display, Formatter};
#[cfg(feature = "robust")]
use std::ops::ControlFlow;
#[cfg(feature = "robust")]
use std::sync::Arc;

#[cfg(feature = "robust")]
use crate::{RobustMatcher, RobustnessPolicy, RoutedMatch};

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
    ) -> Result<Matcher, SearchCompileError> {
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
            return Ok(matcher);
        }
        self.with_advanced_search(matcher, options)
    }

    fn with_advanced_search(
        &self,
        matcher: Matcher,
        options: SearchQueryOptions,
    ) -> Result<Matcher, SearchCompileError> {
        #[cfg(feature = "robust")]
        {
            if options.precise && !cfg!(feature = "contextual-evidence") {
                return Err(SearchCompileError::SearchFeatureUnavailable("precise"));
            }
            let policy = if options.fuzzy {
                RobustnessPolicy::Exploratory
            } else {
                RobustnessPolicy::Off
            };
            let advanced = AdvancedSearch {
                matcher: RobustMatcher::new(
                    Arc::clone(&matcher.inner),
                    policy,
                    self.component_resource.clone(),
                ),
                #[cfg(feature = "contextual-evidence")]
                precise: options.precise,
            };
            Ok(Matcher {
                advanced: Some(advanced),
                ..matcher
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

#[cfg(feature = "robust")]
#[derive(Debug)]
pub(super) struct AdvancedSearch {
    matcher: RobustMatcher,
    #[cfg(feature = "contextual-evidence")]
    precise: bool,
}

impl Matcher {
    /// Searches the selected source regions and returns original UTF-8 ranges.
    #[must_use]
    pub fn search(&self, source: &str, options: SourceOptions<'_>) -> ScopedSearchResult {
        let view = options.scope.for_extension(options.extension);
        let diagnostics = SearchDiagnostics::default();
        let mut matches = Vec::new();
        let limit = options.limit.unwrap_or(usize::MAX);
        #[cfg(feature = "robust")]
        if let Some(advanced) = &self.advanced {
            return advanced.search(source, view, limit, &diagnostics);
        }
        let complete = self
            .inner
            .visit_structured_matches(source, view, &diagnostics, |hit| {
                if matches.len() == limit {
                    return false;
                }
                matches.push(hit);
                true
            });
        let structural_verification_incomplete = diagnostics.structural_verification_incomplete();
        ScopedSearchResult {
            matches,
            limit_reached: !complete,
            structural_verification_incomplete,
            status: if structural_verification_incomplete {
                SearchStatus::Partial
            } else {
                SearchStatus::Complete
            },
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

#[cfg(feature = "robust")]
impl AdvancedSearch {
    fn search(
        &self,
        source: &str,
        view: kfind_matcher::structured::InputView,
        limit: usize,
        diagnostics: &SearchDiagnostics,
    ) -> ScopedSearchResult {
        let mut matches = Vec::new();
        let mut status = self.matcher.initial_recovery_status();
        let complete = view.visit(source, self.matcher.plan().explicit_literal, |region| {
            #[cfg(feature = "contextual-evidence")]
            let evaluated = if self.precise {
                self.matcher
                    .find_all_precision_with_report(region.text(), None)
            } else {
                Ok(self
                    .matcher
                    .find_all_with_structural_diagnostics(region.text(), diagnostics))
            };
            #[cfg(not(feature = "contextual-evidence"))]
            let evaluated = Ok::<_, ()>(
                self.matcher
                    .find_all_with_structural_diagnostics(region.text(), diagnostics),
            );

            let Ok((hits, report)) = evaluated else {
                status = status.max(SearchStatus::Unsupported);
                return ControlFlow::Continue(());
            };
            status = status.max(report.status);
            for hit in hits {
                if matches.len() == limit {
                    return ControlFlow::Break(());
                }
                let mut physical = region.project_match(RoutedMatch {
                    query_atom_indices: (0..hit.matched.atoms.len()).collect(),
                    matched: hit.matched,
                });
                physical.recovered = hit.recovery.is_some();
                matches.push(physical);
            }
            ControlFlow::Continue(())
        });
        let structural_verification_incomplete = diagnostics.structural_verification_incomplete();
        if structural_verification_incomplete {
            status = status.max(SearchStatus::Partial);
        }
        ScopedSearchResult {
            matches,
            limit_reached: complete.is_break(),
            structural_verification_incomplete,
            status,
        }
    }
}
