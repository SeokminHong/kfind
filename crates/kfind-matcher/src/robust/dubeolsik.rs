use kfind_morph::hangul::decompose_syllable;
use std::ops::Range;

use super::RecoveryRule;
use super::surface::final_cluster;

// KS X 5002 letters in the order of the modern Unicode Hangul components.
const ONSETS: &[u8; 19] = b"rRseEfaqQtTdwWczxvg";
const VOWELS: [&[u8]; 21] = [
    b"k", b"o", b"i", b"O", b"j", b"p", b"u", b"P", b"h", b"hk", b"ho", b"hl", b"y", b"n", b"nj",
    b"np", b"nl", b"b", b"m", b"ml", b"l",
];
const FINALS: &[u8; 28] = b"\0rR\0s\0\0ef\0\0\0\0\0\0\0aq\0tTdwczxvg";

// A local window can cover three syllables after a boundary moves. Each can
// contain one onset key, two vowel keys and two final keys.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Keys {
    bytes: [u8; 15],
    len: usize,
}

impl Keys {
    pub(super) fn from_surface(surface: &str) -> Option<Self> {
        let mut keys = Self {
            bytes: [0; 15],
            len: 0,
        };
        for char in surface.chars() {
            let syllable = decompose_syllable(char)?;
            keys.extend(&[ONSETS[usize::from(syllable.choseong)]])?;
            keys.extend(VOWELS[usize::from(syllable.jungseong)])?;
            let final_index = usize::from(syllable.jongseong);
            if final_index == 0 {
                continue;
            }
            if let Some([left, right]) =
                char::from_u32(0x11A7 + u32::from(syllable.jongseong)).and_then(final_cluster)
            {
                let key = |coda| {
                    let index = usize::try_from(u32::from(coda).checked_sub(0x11A7)?).ok()?;
                    FINALS.get(index).copied()
                };
                keys.extend(&[key(left)?, key(right)?])?;
            } else {
                keys.extend(&[FINALS[final_index]])?;
            }
        }
        Some(keys)
    }

    fn extend(&mut self, keys: &[u8]) -> Option<()> {
        let end = self.len + keys.len();
        self.bytes.get_mut(self.len..end)?.copy_from_slice(keys);
        self.len = end;
        Some(())
    }

    pub(super) fn can_edit_from_syllables(&self, observed_count: usize) -> bool {
        // Each complete modern syllable uses two to five physical keys.
        observed_count * 2 <= self.len + 1 && self.len <= observed_count * 5 + 1
    }

    pub(super) fn edit_from(&self, observed: &Self) -> Option<RecoveryRule> {
        let raw = &observed.bytes[..observed.len];
        let expected = &self.bytes[..self.len];
        if raw.len().abs_diff(expected.len()) > 1 {
            return None;
        }
        let prefix = raw.iter().zip(expected).take_while(|(a, b)| a == b).count();
        match (raw.len(), expected.len()) {
            (raw_len, expected_len) if raw_len > expected_len => {
                let (key, rest) = raw[prefix..].split_first()?;
                if rest != &expected[prefix..] {
                    return None;
                }
                let nearby_left = &raw[prefix.saturating_sub(2)..prefix];
                let nearby_right = &rest[..rest.len().min(2)];
                let duplicate = nearby_left.contains(key) || nearby_right.contains(key);
                Some(if duplicate {
                    RecoveryRule::DubeolsikDuplicateKey
                } else {
                    RecoveryRule::DubeolsikExtraKey
                })
            }
            (raw_len, expected_len) if raw_len < expected_len => (expected.get(prefix + 1..)?
                == &raw[prefix..])
                .then_some(RecoveryRule::DubeolsikMissingKey),
            _ => {
                let (&first, right) = raw[prefix..].split_first()?;
                let (&other, other_right) = expected[prefix..].split_first()?;
                if right == other_right && neighbor(first, other) {
                    return Some(RecoveryRule::DubeolsikSubstituteKey);
                }
                (right.first() == Some(&other)
                    && other_right.first() == Some(&first)
                    && right[1..] == other_right[1..])
                    .then_some(RecoveryRule::DubeolsikTransposeKeys)
            }
        }
    }
}

pub(super) fn repeated_prefix_ranges(
    text: &str,
    after: usize,
) -> impl Iterator<Item = Range<usize>> {
    let mut syllables = text[after..].char_indices().peekable();
    std::iter::from_fn(move || {
        while let Some((offset, first)) = syllables.next() {
            let &(next, second) = syllables.peek()?;
            let (Some(first), Some(second)) =
                (decompose_syllable(first), decompose_syllable(second))
            else {
                continue;
            };
            if first.choseong != second.choseong
                || first.jungseong != second.jungseong
                || first.jongseong == 0
                || second.jongseong != 0
            {
                continue;
            }
            let start = after + offset;
            let end = after + next;
            let mut following = text[end..].char_indices();
            let next_end = following
                .nth(2)
                .map_or(text.len(), |(end_offset, _)| end + end_offset);
            if let Some(repeated) = Keys::from_surface(&text[start..end])
                && let Some(canonical) = Keys::from_surface(&text[end..next_end])
                && canonical.bytes[..canonical.len].starts_with(&repeated.bytes[..repeated.len])
            {
                return Some(start..end);
            }
        }
        None
    })
}

fn neighbor(first: u8, second: u8) -> bool {
    // Key centers measured in quarter-key units from the Q key center.
    let position = |key: u8| {
        [b"qwertyuiop".as_slice(), b"asdfghjkl", b"zxcvbnm"]
            .into_iter()
            .zip([0, 1, 3])
            .enumerate()
            .find_map(|(row, (keys, offset))| {
                let column = keys.iter().position(|&k| k == key.to_ascii_lowercase())?;
                Some((row, column * 4 + offset))
            })
    };
    position(first).zip(position(second)).is_some_and(
        |((row, column), (other_row, other_column))| {
            row.abs_diff(other_row) <= 1 && column.abs_diff(other_column) <= 4
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{Keys, RecoveryRule};

    #[test]
    fn encodes_compound_components_and_shift_keys() {
        for (text, expected) in [
            ("안내소", "dkssoth"),
            ("아낸소", "dksosth"),
            ("아내소", "dksoth"),
            ("안낸소", "dkssosth"),
            ("읽", "dlfr"),
            ("있", "dlT"),
            ("잇", "dlt"),
            ("왜", "dho"),
            ("뻬", "Qp"),
            ("쐐", "Tho"),
            ("예", "dP"),
        ] {
            let keys = Keys::from_surface(text).unwrap();
            assert_eq!(&keys.bytes[..keys.len], expected.as_bytes(), "{text}");
        }
    }

    #[test]
    fn distinguishes_one_physical_key_edit_from_unrelated_changes() {
        use RecoveryRule::{
            DubeolsikDuplicateKey, DubeolsikExtraKey, DubeolsikMissingKey, DubeolsikSubstituteKey,
            DubeolsikTransposeKeys,
        };
        for (corrected, observed, expected) in [
            ("안내", "아낸", Some(DubeolsikTransposeKeys)),
            ("안내", "아내", Some(DubeolsikMissingKey)),
            ("안내", "안낸", Some(DubeolsikDuplicateKey)),
            ("관", "고한", Some(DubeolsikExtraKey)),
            ("있", "잇", Some(DubeolsikSubstituteKey)),
            ("가", "다", Some(DubeolsikSubstituteKey)),
            ("있", "읽", None),
            ("잇", "읽", None),
            ("읽", "있", None),
            ("가", "차", None),
            ("안내", "안내", None),
        ] {
            let corrected = Keys::from_surface(corrected).unwrap();
            let observed = Keys::from_surface(observed).unwrap();
            assert_eq!(
                corrected.edit_from(&observed),
                expected,
                "{:?}",
                &observed.bytes[..observed.len]
            );
        }
    }
}
