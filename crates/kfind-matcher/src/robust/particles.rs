use std::ops::Range;

use super::RecoveryRule;
use super::plan::is_hangul_syllable;
use super::surface::hangul_components;
use crate::MorphMatcher;

pub(super) fn repair_particle<'a>(
    matcher: &'a MorphMatcher,
    token: &'a str,
    anchor: &Range<usize>,
    mut emit: impl FnMut(Range<usize>, &'a str, RecoveryRule),
) {
    if anchor.start != 0 || anchor.end == token.len() {
        return;
    }
    let (stem, suffix) = token.split_at(anchor.end);
    let verifier = matcher.particle_verifier();
    let parsed = verifier.verify_prefix(stem, suffix);
    if parsed.consumed_bytes == suffix.len() {
        return;
    }
    let (prefix, rest) = suffix.split_at(parsed.consumed_bytes);
    // Verify that the copy before the break is a complete grammatical unit.
    if let Some((start, repeated)) = prefix.char_indices().next_back()
        && rest.starts_with(repeated)
        && let Some((_, earlier)) = parsed.rule_path.split_last()
        && verifier
            .verify_exact(stem, &prefix[..start])
            .is_some_and(|before| before.rule_path == earlier)
    {
        let end = anchor.end + parsed.consumed_bytes + repeated.len_utf8();
        emit(
            anchor.end + start..end,
            &prefix[start..],
            RecoveryRule::CollapseRepeatedSyllable,
        );
    }
    let Some(last) = stem.chars().next_back() else {
        return;
    };
    let allomorphs = &matcher.plan().particle_allomorphs;
    for observed in allomorphs
        .iter()
        .filter(|item| suffix.starts_with(item.surface.as_ref()) && !item.condition.accepts(last))
    {
        let raw_end = anchor.end + observed.surface.len();
        for expected in allomorphs.iter().filter(|item| {
            item.rule_id == observed.rule_id
                && item.surface != observed.surface
                && item.condition.accepts(last)
        }) {
            emit(
                anchor.end..raw_end,
                &expected.surface,
                RecoveryRule::RepairParticleAllomorph,
            );
        }
    }
    let mut observed = suffix.chars();
    if let Some(raw) = observed.next().filter(|&value| is_hangul_syllable(value))
        && observed.next().is_none()
        && let [onset, vowel, '\0'] = hangul_components(raw)
    {
        for item in allomorphs
            .iter()
            .filter(|item| item.condition.accepts(last))
        {
            let mut surface = item.surface.chars();
            if let Some(expected) = surface.next().filter(|&value| is_hangul_syllable(value))
                && surface.next().is_none()
                && let [expected_onset, expected_vowel, coda] = hangul_components(expected)
                && (expected_onset, expected_vowel) == (onset, vowel)
                && coda != '\0'
            {
                emit(
                    anchor.end..token.len(),
                    &item.surface,
                    RecoveryRule::InsertJamo,
                );
            }
        }
    }
}
