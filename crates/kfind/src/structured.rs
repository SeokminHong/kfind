use kfind_matcher::structured::{InputFormat, ProjectedMatch};

use crate::{MatchLimitExceeded, Matcher, SearchDiagnostics};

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
