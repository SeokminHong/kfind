use std::ops::Range;

use kfind_morph::hangul::{JONG_BIEUP, JONG_NIEUN, JONG_RIEUL, replace_final};
use kfind_morph::{
    ConstraintResolver, decompose_syllable, drop_final, verify_copula_surface_after_nominal,
};
use kfind_query::is_coda_initial_ending;

use super::RecoveryRule;
use super::dubeolsik::Keys;
use super::plan::is_hangul_syllable;
use super::surface::hangul_components;
use crate::MorphMatcher;

pub(super) fn repair_particle<'a>(
    matcher: &'a MorphMatcher,
    token: &'a str,
    anchor: &Range<usize>,
    particle_keys: &[(usize, Keys)],
    resolver: Option<&ConstraintResolver>,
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

    if let Some(observed) = Keys::from_surface(rest) {
        let previous = prefix.chars().next_back().unwrap_or(last);
        let mut competing = None;
        for (index, expected) in particle_keys {
            let particle = &allomorphs[*index];
            if particle.condition.accepts(previous)
                && let Some(rule) = expected.edit_from(&observed)
            {
                if *competing.get_or_insert_with(|| {
                    verify_copula_surface_after_nominal(last, suffix)
                        || (matches!(rest, "다" | "고")
                            && decompose_syllable(previous).is_some_and(|last| last.jongseong == 0))
                        || resolver.is_some_and(|resolver| {
                            resolver.has_attested_predicate_ending_path(token)
                                || resolver.has_exact_lost_span_copula_ending_path(token)
                                || has_fused_nominal_copula(resolver, stem, suffix)
                                || (resolver.has_exact_nominal_surface(stem)
                                    && resolver.has_nominal_derivation_tail(suffix))
                        })
                }) {
                    break;
                }
                emit(
                    anchor.end + parsed.consumed_bytes..token.len(),
                    &particle.surface,
                    rule,
                );
            }
        }
    }
}

fn has_fused_nominal_copula(resolver: &ConstraintResolver, surface: &str, tail: &str) -> bool {
    let Some((start, character)) = surface.char_indices().next_back() else {
        return false;
    };
    let Some(syllable) = decompose_syllable(character) else {
        return false;
    };
    let coda = match syllable.jongseong {
        JONG_NIEUN => 'ㄴ',
        JONG_RIEUL => 'ㄹ',
        JONG_BIEUP => 'ㅂ',
        _ => return false,
    };
    if !is_coda_initial_ending(coda, tail) {
        return false;
    }
    let host_end = drop_final(character).expect("a fused ending has a modern coda");
    let copula = replace_final('이', syllable.jongseong).expect("a modern copula syllable");
    verify_copula_surface_after_nominal(host_end, &format!("{copula}{tail}"))
        && resolver.has_exact_nominal_surface(&format!("{}{host_end}", &surface[..start]))
}
