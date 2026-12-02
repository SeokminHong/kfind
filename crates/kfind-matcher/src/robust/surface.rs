use std::ops::Range;
use std::sync::Arc;

use unicode_normalization::char::decompose_canonical;

use super::RecoveryRule;
use super::plan::is_hangul_syllable;

const NFC_HANGUL_SYLLABLE_BYTES: usize = '가'.len_utf8();

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum SurfaceEdit {
    Syllable,
    AdjacentSyllables,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct SurfaceBranch {
    canonical: Arc<str>,
    edit_offset: usize,
    edit_end: usize,
    edit: SurfaceEdit,
}

impl SurfaceBranch {
    pub(super) fn new(canonical: Arc<str>, edit: SurfaceEdit, range: Range<usize>) -> Self {
        Self {
            canonical,
            edit,
            edit_offset: range.start,
            edit_end: range.end,
        }
    }

    pub(super) fn seed(&self) -> &str {
        let left = &self.canonical[..self.edit_offset];
        let right = &self.canonical[self.edit_end..];
        if right.len() > left.len() {
            right
        } else {
            left
        }
    }

    pub(super) fn repairs<'a>(
        &'a self,
        text: &str,
        anchor: &Range<usize>,
        mut emit: impl FnMut(Range<usize>, &'a str, RecoveryRule),
    ) {
        let replacement = &self.canonical[self.edit_offset..self.edit_end];
        let mut candidate = |observed_len, kind: fn(&str, &str) -> Option<RecoveryRule>| {
            if let Some(edit) = self.observed_range(text, anchor, observed_len)
                && let Some(rule) = kind(&text[edit.clone()], replacement)
            {
                emit(edit, replacement, rule);
            }
        };
        match self.edit {
            SurfaceEdit::Syllable => {
                candidate(NFC_HANGUL_SYLLABLE_BYTES, |raw, expected| {
                    let observed = raw.chars().next().filter(|&c| is_hangul_syllable(c))?;
                    jamo_difference(observed, expected.chars().next()?)
                });
                candidate(NFC_HANGUL_SYLLABLE_BYTES * 2, |raw, expected| {
                    (raw.strip_prefix(expected) == Some(expected))
                        .then_some(RecoveryRule::CollapseRepeatedSyllable)
                });
            }
            SurfaceEdit::AdjacentSyllables => {
                candidate(NFC_HANGUL_SYLLABLE_BYTES * 2, |raw, expected| {
                    let (first, second) = expected.split_at(NFC_HANGUL_SYLLABLE_BYTES);
                    (first != second && raw.strip_prefix(second) == Some(first))
                        .then_some(RecoveryRule::TransposeAdjacentSyllables)
                });
            }
        }
    }

    fn observed_range(
        &self,
        text: &str,
        anchor: &Range<usize>,
        observed_len: usize,
    ) -> Option<Range<usize>> {
        let left = &self.canonical[..self.edit_offset];
        let right = &self.canonical[self.edit_end..];
        let start = if right.len() > left.len() {
            anchor.start.checked_sub(observed_len + left.len())?
        } else {
            anchor.start
        };
        let edit_start = start + left.len();
        let edit_end = edit_start + observed_len;
        let observed = text.get(start..edit_end + right.len())?;
        text.get(edit_start..edit_end)?;
        (observed.starts_with(left) && observed.ends_with(right)).then_some(edit_start..edit_end)
    }
}

fn jamo_difference(observed: char, canonical: char) -> Option<RecoveryRule> {
    let split = |syllable| {
        let mut jamo = ['\0'; 3];
        let mut count = 0;
        decompose_canonical(syllable, |part| {
            jamo[count] = part;
            count += 1;
        });
        (jamo, count)
    };
    let (raw, raw_count) = split(observed);
    let (expected, expected_count) = split(canonical);
    if raw.iter().zip(expected).filter(|(a, b)| **a != *b).count() != 1 {
        return None;
    }
    Some(match raw_count.cmp(&expected_count) {
        std::cmp::Ordering::Equal => RecoveryRule::ReplaceJamo,
        std::cmp::Ordering::Less => RecoveryRule::InsertJamo,
        std::cmp::Ordering::Greater => RecoveryRule::RemoveJamo,
    })
}
