use kfind_matcher::structured::{InputFormat, ProjectedMatch};

use crate::{InputScope, MatchLimitExceeded, Matcher, SearchDiagnostics};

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
