use std::collections::HashMap;
use std::ops::Range;

use kfind_query::PhraseMatch;

use super::coordinates::RecoveredWindow;
use crate::MorphMatcher;

#[derive(Default)]
pub(super) struct VerificationReuse {
    source: String,
    source_range: Option<Range<usize>>,
    results: Option<HashMap<String, Vec<PhraseMatch>>>,
    current: Vec<PhraseMatch>,
}

impl VerificationReuse {
    pub(super) fn matches(
        &mut self,
        matcher: &MorphMatcher,
        repair: &RecoveredWindow<'_>,
    ) -> (&[PhraseMatch], bool) {
        let raw = repair.raw_window();
        if self.source_range.as_ref() != Some(&raw) {
            if self.source == repair.source() {
                if self.results.is_none() {
                    self.results = Some(HashMap::new());
                    self.current = Vec::new();
                }
            } else {
                self.results = None;
                self.source.clear();
                self.source.push_str(repair.source());
            }
            self.source_range = Some(raw);
        }

        let analysis = repair.analysis();
        let Some(results) = &mut self.results else {
            self.current = matcher.find_all_with_meta(analysis.as_bytes());
            return (&self.current, false);
        };
        let reused = results.contains_key(analysis);
        if !reused {
            results.insert(
                analysis.to_owned(),
                matcher.find_all_with_meta(analysis.as_bytes()),
            );
        }
        (&results[analysis], reused)
    }
}
