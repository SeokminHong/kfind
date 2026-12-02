use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::ops::Range;

use kfind_query::PhraseMatch;

use super::coordinates::RecoveredWindow;
use crate::MorphMatcher;

#[derive(Default)]
pub(super) struct VerificationReuse {
    source: String,
    source_range: Option<Range<usize>>,
    repeated_source: Option<HashMap<String, Vec<PhraseMatch>>>,
    across_sources: Option<AcrossSources>,
    current: Vec<PhraseMatch>,
}

struct AcrossSources {
    hasher: RandomState,
    slots: Vec<Option<VerifiedAnalysis>>,
}

struct VerifiedAnalysis {
    text: String,
    matches: Vec<PhraseMatch>,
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
                if self.repeated_source.is_none() {
                    self.repeated_source = Some(HashMap::new());
                    self.current = Vec::new();
                }
            } else {
                self.repeated_source = None;
                if self.source_range.is_some() && self.across_sources.is_none() {
                    self.across_sources = Some(AcrossSources::new());
                    self.current = Vec::new();
                }
                self.source.clear();
                self.source.push_str(repair.source());
            }
            self.source_range = Some(raw);
        }

        let analysis = repair.analysis();
        if let Some(results) = &mut self.repeated_source {
            let reused = results.contains_key(analysis);
            if !reused {
                results.insert(
                    analysis.to_owned(),
                    matcher.find_all_with_meta(analysis.as_bytes()),
                );
            }
            return (&results[analysis], reused);
        }

        if let Some(cache) = &mut self.across_sources {
            return cache.matches(matcher, analysis);
        }
        self.current = matcher.find_all_with_meta(analysis.as_bytes());
        (&self.current, false)
    }
}

impl AcrossSources {
    fn new() -> Self {
        const CAPACITY: usize = 64;
        let slots = std::iter::repeat_with(|| None).take(CAPACITY).collect();
        Self {
            hasher: RandomState::new(),
            slots,
        }
    }

    fn matches(&mut self, matcher: &MorphMatcher, analysis: &str) -> (&[PhraseMatch], bool) {
        // Verification uses only the corrected text. Projection and edit evidence
        // still use the original window for each attempt.
        let index = usize::from(self.hasher.hash_one(analysis).to_le_bytes()[0]) % self.slots.len();
        let slot = &mut self.slots[index];
        let reused = slot.as_ref().is_some_and(|cached| cached.text == analysis);
        if !reused {
            *slot = Some(VerifiedAnalysis {
                text: analysis.to_owned(),
                matches: matcher.find_all_with_meta(analysis.as_bytes()),
            });
        }
        (
            &slot.as_ref().expect("verification fills the slot").matches,
            reused,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kfind_query::{CompileOptions, ExpandMode, LexiconQueryAnalyzer, Lexicons, compile_query};

    use super::*;
    use crate::DEFAULT_ANALYSIS_WINDOW_LIMITS;
    use crate::window::AnalysisWindowRef;

    #[test]
    fn different_windows_share_verification_and_keep_original_coordinates() {
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let options = CompileOptions {
            expand: ExpandMode::Literal,
            ..CompileOptions::default()
        };
        let plan = compile_query("것", &options, &analyzer).unwrap();
        let matcher = MorphMatcher::new(Arc::new(plan)).unwrap();
        let text = "것X 것Y 것Z";
        let mut reuse = VerificationReuse::default();

        for (source, expected_reuse) in [(0..4, false), (5..9, false), (10..14, true)] {
            let window = AnalysisWindowRef::extract(
                text.as_bytes(),
                source.clone(),
                DEFAULT_ANALYSIS_WINDOW_LIMITS,
            )
            .unwrap();
            let repair = RecoveredWindow::new(&window, "것".len()..source.len(), "").unwrap();
            let (matches, reused) = reuse.matches(&matcher, &repair);
            let [matched] = matches else {
                panic!("the corrected input must have one literal match");
            };
            assert_eq!(reused, expected_reuse);
            assert_eq!(
                repair.raw_span(matched.span.clone()),
                Some(source.start..source.start + "것".len())
            );
        }
    }
}
