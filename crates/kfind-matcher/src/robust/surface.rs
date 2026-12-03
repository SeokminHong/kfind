use std::ops::Range;
use std::sync::Arc;

use kfind_data::ComponentResource;
use kfind_morph::{ConstraintResolver, verify_copula_surface_after_nominal};
use unicode_normalization::char::decompose_canonical;

use super::RecoveryRule;
use super::dubeolsik::Keys;
use super::plan::is_hangul_syllable;

const NFC_HANGUL_SYLLABLE_BYTES: usize = '가'.len_utf8();

pub(super) fn has_standard_source_form(resolver: &ConstraintResolver, text: &str) -> bool {
    resolver.has_attested_predicate_ending_path(text)
        || resolver.has_nominal_with_optional_particles(text)
        || resolver.has_explicit_copula_after_nominal(text)
        || resolver.has_reduced_copula_after_nominal(text)
}

pub(super) fn trailing_compatibility_jamo(text: &str) -> Option<Range<usize>> {
    let mut tail = text.char_indices().rev();
    let (start, last) = tail.next()?;
    (matches!(last, 'ㄱ'..='ㅎ') && tail.next().is_some_and(|(_, c)| is_hangul_syllable(c)))
        .then_some(start..text.len())
}

pub(super) fn has_nominal_copula_boundary(
    resource: &ComponentResource,
    text: &str,
    boundary: usize,
) -> bool {
    let (nominal, suffix) = text.split_at(boundary);
    let Some(last) = nominal.chars().next_back() else {
        return false;
    };
    let mut attested = false;
    resource.common_prefix_positions(nominal.as_bytes(), |length, positions| {
        if length == nominal.len() {
            attested = matches!(positions, [position] if position.is_nominal_tag());
        }
    });
    attested && verify_copula_surface_after_nominal(last, suffix)
}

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
    keys: Keys,
}

impl SurfaceBranch {
    pub(super) fn new(canonical: Arc<str>, edit: SurfaceEdit, range: Range<usize>) -> Self {
        let keys = Keys::from_surface(&canonical[range.clone()])
            .expect("a local branch covers one or two modern syllables");
        Self {
            canonical,
            edit,
            edit_offset: range.start,
            edit_end: range.end,
            keys,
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
        let left_syllable = &replacement[..NFC_HANGUL_SYLLABLE_BYTES];
        let right_syllable = &replacement[replacement.len() - NFC_HANGUL_SYLLABLE_BYTES..];
        for count in 1..=3 {
            let keyboard = (self.edit == SurfaceEdit::AdjacentSyllables || count == 2)
                && self.keys.can_edit_from_syllables(count);
            if !keyboard && self.edit == SurfaceEdit::AdjacentSyllables && count != 2 {
                continue;
            }
            let Some(edit) = self.observed_range(text, anchor, NFC_HANGUL_SYLLABLE_BYTES * count)
            else {
                continue;
            };
            let raw = &text[edit.clone()];
            let existing = match (self.edit, count) {
                (SurfaceEdit::Syllable, 1) => raw
                    .chars()
                    .next()
                    .filter(|&c| is_hangul_syllable(c))
                    .zip(replacement.chars().next())
                    .and_then(|(observed, expected)| jamo_difference(observed, expected)),
                (SurfaceEdit::Syllable, 2)
                    if raw.strip_prefix(replacement) == Some(replacement) =>
                {
                    Some(RecoveryRule::CollapseRepeatedSyllable)
                }
                (SurfaceEdit::Syllable, _) => is_lengthened_vowel(raw, replacement)
                    .then_some(RecoveryRule::CollapseLengthenedVowel),
                (SurfaceEdit::AdjacentSyllables, 2) => (left_syllable != right_syllable
                    && raw.strip_prefix(right_syllable) == Some(left_syllable))
                .then_some(RecoveryRule::TransposeAdjacentSyllables),
                _ => None,
            };
            if let Some(rule) = existing {
                emit(edit, replacement, rule);
            } else if keyboard
                // Unchanged edges already belong to a more precise local branch.
                && !raw.starts_with(left_syllable)
                && !raw.ends_with(right_syllable)
                && let Some(observed) = Keys::from_surface(raw)
                && let Some(rule) = self.keys.edit_from(&observed)
            {
                emit(edit, replacement, rule);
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
    let raw = hangul_components(observed);
    let expected = hangul_components(canonical);
    if raw.iter().zip(expected).filter(|(a, b)| **a != *b).count() != 1 {
        return None;
    }
    let (raw, expected) = (raw[2], expected[2]);
    if raw == expected {
        return Some(RecoveryRule::ReplaceJamo);
    }
    match (final_cluster(raw), final_cluster(expected)) {
        (Some([left, right]), Some([other_left, other_right]))
            if left == other_left || right == other_right =>
        {
            Some(RecoveryRule::ReplaceJamo)
        }
        (None, Some(cluster)) if cluster.contains(&raw) => Some(RecoveryRule::InsertJamo),
        (Some(cluster), None) if cluster.contains(&expected) => Some(RecoveryRule::RemoveJamo),
        (None, None) => Some(match (raw, expected) {
            ('\0', _) => RecoveryRule::InsertJamo,
            (_, '\0') => RecoveryRule::RemoveJamo,
            _ => RecoveryRule::ReplaceJamo,
        }),
        _ => None,
    }
}

pub(super) fn final_cluster(coda: char) -> Option<[char; 2]> {
    // The modern consonant clusters in the Unicode Hangul Jamo chart.
    Some(match coda {
        'ᆪ' => ['ᆨ', 'ᆺ'],
        'ᆬ' => ['ᆫ', 'ᆽ'],
        'ᆭ' => ['ᆫ', 'ᇂ'],
        'ᆰ' => ['ᆯ', 'ᆨ'],
        'ᆱ' => ['ᆯ', 'ᆷ'],
        'ᆲ' => ['ᆯ', 'ᆸ'],
        'ᆳ' => ['ᆯ', 'ᆺ'],
        'ᆴ' => ['ᆯ', 'ᇀ'],
        'ᆵ' => ['ᆯ', 'ᇁ'],
        'ᆶ' => ['ᆯ', 'ᇂ'],
        'ᆹ' => ['ᆸ', 'ᆺ'],
        _ => return None,
    })
}

pub(super) fn hangul_components(syllable: char) -> [char; 3] {
    let mut components = ['\0'; 3];
    let mut count = 0;
    decompose_canonical(syllable, |part| {
        components[count] = part;
        count += 1;
    });
    components
}

fn is_lengthened_vowel(raw: &str, expected: &str) -> bool {
    let Some(syllable) = expected.chars().next() else {
        return false;
    };
    let [onset, nucleus, coda] = hangul_components(syllable);
    if coda == '\0' || !raw.chars().all(is_hangul_syllable) {
        return false;
    }
    let mut syllables = raw.chars().map(hangul_components);
    syllables.next() == Some([onset, nucleus, '\0'])
        && syllables.next_back() == Some(['ᄋ', nucleus, coda])
        && syllables.all(|part| part == ['ᄋ', nucleus, '\0'])
}

#[cfg(test)]
mod tests {
    use super::{RecoveryRule, jamo_difference};

    #[test]
    fn counts_edits_to_the_members_of_a_final_cluster() {
        for (observed, expected, rule) in [
            ('잇', '있', Some(RecoveryRule::ReplaceJamo)),
            ('일', '읽', Some(RecoveryRule::InsertJamo)),
            ('익', '읽', Some(RecoveryRule::InsertJamo)),
            ('밟', '밥', Some(RecoveryRule::RemoveJamo)),
            ('안', '앉', Some(RecoveryRule::InsertJamo)),
            ('앉', '않', Some(RecoveryRule::ReplaceJamo)),
            ('얽', '얼', Some(RecoveryRule::RemoveJamo)),
            ('앓', '핥', None),
            ('읽', '있', None),
            ('잇', '읽', None),
            ('이', '읽', None),
        ] {
            assert_eq!(jamo_difference(observed, expected), rule);
        }
    }
}
