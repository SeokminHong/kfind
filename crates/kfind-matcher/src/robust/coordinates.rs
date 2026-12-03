use std::ops::Range;

use super::RecoveryRule;
use crate::window::AnalysisWindowRef;
use crate::{AnalysisWindowError, DEFAULT_ANALYSIS_WINDOW_LIMITS};

pub(super) struct RecoveredWindow<'a> {
    original: &'a AnalysisWindowRef<'a>,
    normalized_edit: Range<usize>,
    analysis_edit: Range<usize>,
    internal_boundary: Option<usize>,
    analysis: String,
}

#[derive(Debug)]
pub(super) enum RecoveryProjectionError {
    Window(AnalysisWindowError),
    InvalidMapping,
}

impl<'a> RecoveredWindow<'a> {
    pub(super) fn for_rule(
        original: &'a AnalysisWindowRef<'a>,
        edit: Range<usize>,
        replacement: &str,
        rule: RecoveryRule,
    ) -> Result<Self, RecoveryProjectionError> {
        let repaired = Self::new(original, edit, replacement)?;
        if rule == RecoveryRule::AspiratedPredicateEnding {
            let first = replacement
                .chars()
                .next()
                .ok_or(RecoveryProjectionError::InvalidMapping)?;
            let boundary = repaired.analysis_edit.start + first.len_utf8();
            repaired
                .with_internal_boundary(boundary)
                .ok_or(RecoveryProjectionError::InvalidMapping)
        } else {
            Ok(repaired)
        }
    }

    pub(super) fn new(
        original: &'a AnalysisWindowRef<'a>,
        normalized_edit: Range<usize>,
        replacement: &str,
    ) -> Result<Self, RecoveryProjectionError> {
        original
            .original_span(normalized_edit.clone())
            .ok_or(RecoveryProjectionError::InvalidMapping)?;
        let normalized = original.normalized();
        let mut analysis =
            String::with_capacity(normalized.len() - normalized_edit.len() + replacement.len());
        analysis.push_str(&normalized[..normalized_edit.start]);
        analysis.push_str(replacement);
        analysis.push_str(&normalized[normalized_edit.end..]);
        let actual = analysis.chars().count();
        let limit = DEFAULT_ANALYSIS_WINDOW_LIMITS.max_normalized_scalars;
        if actual > limit {
            return Err(RecoveryProjectionError::Window(
                AnalysisWindowError::NormalizedScalars { actual, limit },
            ));
        }
        // A composition across an edit boundary would invalidate the projection.
        if !unicode_normalization::is_nfc(&analysis) {
            return Err(RecoveryProjectionError::InvalidMapping);
        }
        let analysis_edit = normalized_edit.start..normalized_edit.start + replacement.len();
        Ok(Self {
            original,
            normalized_edit,
            analysis_edit,
            internal_boundary: None,
            analysis,
        })
    }

    fn with_internal_boundary(mut self, boundary: usize) -> Option<Self> {
        if self.normalized_edit.len() != self.analysis_edit.len()
            || !(self.analysis_edit.start < boundary && boundary < self.analysis_edit.end)
            || !self.analysis.is_char_boundary(boundary)
        {
            return None;
        }
        self.original.original_span(boundary..boundary)?;
        self.internal_boundary = Some(boundary);
        Some(self)
    }

    pub(super) fn analysis(&self) -> &str {
        &self.analysis
    }

    pub(super) fn source(&self) -> &str {
        self.original.normalized()
    }

    pub(super) fn analysis_edit(&self) -> Range<usize> {
        self.analysis_edit.clone()
    }

    pub(super) fn raw_edit(&self) -> Range<usize> {
        self.original
            .original_span(self.normalized_edit.clone())
            .expect("the edit endpoints were checked when constructing the window")
    }

    pub(super) fn raw_window(&self) -> Range<usize> {
        self.original.raw_span()
    }

    pub(super) fn removes_compatibility_consonant(&self) -> bool {
        if !self.analysis_edit.is_empty() {
            return false;
        }
        let mut removed = self.original.normalized()[self.normalized_edit.clone()].chars();
        matches!(removed.next(), Some('ㄱ'..='ㅎ')) && removed.next().is_none()
    }

    pub(super) fn ends_at_raw_token_boundary(&self) -> bool {
        crate::boundary::is_boundary_after(
            self.original.normalized().as_bytes(),
            self.normalized_edit.end,
        )
    }

    pub(super) fn raw_span(&self, range: Range<usize>) -> Option<Range<usize>> {
        self.analysis.get(range.clone())?;
        if range.is_empty() {
            let start = self.normalized_boundary(range.start, false)?;
            let end = self.normalized_boundary(range.end, true)?;
            return (start == end)
                .then(|| self.original.original_span(start..end))
                .flatten();
        }
        let start = self.normalized_boundary(range.start, true)?;
        let end = self.normalized_boundary(range.end, false)?;
        self.original.original_span(start..end)
    }

    fn normalized_boundary(&self, offset: usize, right_affinity: bool) -> Option<usize> {
        if self.internal_boundary == Some(offset) {
            return Some(offset);
        }
        if offset < self.analysis_edit.start {
            return Some(offset);
        }
        if offset > self.analysis_edit.end {
            return Some(self.normalized_edit.end + (offset - self.analysis_edit.end));
        }
        if offset == self.analysis_edit.end
            && (offset != self.analysis_edit.start || right_affinity)
        {
            return Some(self.normalized_edit.end);
        }
        (offset == self.analysis_edit.start).then_some(self.normalized_edit.start)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use unicode_normalization::UnicodeNormalization;

    use super::*;

    proptest! {
        #[test]
        fn projects_unicode_across_a_single_edit(
            left in "[가-힣]{1,4}",
            right in "[가-힣]{1,4}",
            nfd in any::<bool>(),
            (original, replacement) in prop_oneof![
                Just(("", " ")),
                Just((" ", "")),
                Just(("?", "")),
                Just(("값", "갑")),
                Just(("한글", "글한")),
                Just(("가가", "가")),
            ],
        ) {
            let raw = format!("{left}{original}{right}");
            let encode = |text: &str| if nfd {
                text.nfd().collect::<String>()
            } else {
                text.to_owned()
            };
            let raw_text = format!("🙂 {}", encode(&raw));
            let base = "🙂 ".len();
            let window = AnalysisWindowRef::extract(
                raw_text.as_bytes(),
                base..raw_text.len(),
                DEFAULT_ANALYSIS_WINDOW_LIMITS,
            ).unwrap();
            let recovered = RecoveredWindow::new(
                &window,
                left.len()..left.len() + original.len(),
                replacement,
            ).unwrap();
            let analysis = format!("{left}{replacement}{right}");
            let raw_left_end = base + encode(&left).len();
            let raw_right_start = raw_left_end + encode(original).len();
            prop_assert_eq!(recovered.analysis(), analysis.as_str());
            prop_assert_eq!(recovered.raw_edit(), raw_left_end..raw_right_start);
            prop_assert_eq!(recovered.raw_span(0..left.len()), Some(base..raw_left_end));
            prop_assert_eq!(
                recovered.raw_span(left.len() + replacement.len()..analysis.len()),
                Some(raw_right_start..raw_text.len())
            );
            prop_assert_eq!(
                recovered.raw_span(0..analysis.len()),
                Some(base..raw_text.len())
            );
            if !replacement.is_empty() {
                prop_assert_eq!(
                    recovered.raw_span(recovered.analysis_edit()),
                    Some(raw_left_end..raw_right_start)
                );
            }
        }
    }
}
