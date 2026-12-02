use std::ops::Range;

use kfind_data::{ComponentPos, ComponentResource};
use kfind_morph::FinePos;
use kfind_query::{Lexicons, PhraseMatch, QueryPlan};

use super::plan::is_hangul_syllable;

#[derive(Clone, Copy)]
pub(super) enum WordBreak {
    BeforeNominal {
        adnominal_left: bool,
        count_left: bool,
    },
    AfterAdnominal,
    BeforeCountedNoun,
}

pub(super) fn has_separate_marked_nominal(
    matcher: &crate::MorphMatcher,
    resource: &ComponentResource,
    left: &str,
    right: &str,
) -> bool {
    has_whole_positions(resource, left, |positions| {
        positions.first().is_some_and(|pos| pos.is_nominal_tag())
            && positions.iter().skip(1).any(|pos| pos.is_particle())
    }) && matcher.has_attested_competing_surface(resource, right)
}

impl WordBreak {
    pub(super) fn new(
        resource: &ComponentResource,
        text: &str,
        cut: usize,
        before_anchor: bool,
    ) -> Option<Self> {
        let (left, right) = text.split_at(cut);
        if left.is_empty()
            || right.is_empty()
            || !left.chars().all(is_hangul_syllable)
            || !right.chars().all(is_hangul_syllable)
        {
            return None;
        }
        let candidate = if before_anchor {
            let adnominal_left = has_whole_positions(resource, left, |positions| {
                positions.last() == Some(&ComponentPos::ETM)
                    && positions.iter().any(|position| position.is_predicate())
            });
            let count_left = is_modifier(resource, left);
            if !(adnominal_left || count_left) {
                return None;
            }
            Self::BeforeNominal {
                adnominal_left,
                count_left,
            }
        } else {
            let counted = has_whole_positions(resource, right, |positions| {
                matches!(
                    positions.first(),
                    Some(&ComponentPos::NNB | &ComponentPos::NNBC)
                )
            });
            if counted && is_modifier(resource, left) {
                Self::BeforeCountedNoun
            } else if has_whole_positions(resource, right, |positions| {
                positions
                    .first()
                    .is_some_and(|position| position.is_nominal_tag())
                    && positions
                        .iter()
                        .skip(1)
                        .all(|position| position.is_particle())
            }) {
                Self::AfterAdnominal
            } else {
                return None;
            }
        };
        // A complete lexical noun is competing evidence against splitting a compound.
        (!has_whole_positions(resource, text, |positions| {
            matches!(positions, [ComponentPos::NNG | ComponentPos::NNP])
        }))
        .then_some(candidate)
    }

    pub(super) fn supports(
        self,
        plan: &QueryPlan,
        matched: &PhraseMatch,
        edit: &Range<usize>,
    ) -> bool {
        let atom = &plan.atoms[0];
        let origins = matched.atoms.iter().flat_map(|part| &part.origins);
        match self {
            Self::BeforeNominal {
                adnominal_left,
                count_left,
            } => {
                matched.span.start == edit.end
                    && origins.into_iter().any(|origin| {
                        let pos = atom.analyses[usize::from(origin.analysis_index)].fine_pos;
                        (adnominal_left && matches!(pos, FinePos::CommonNoun | FinePos::ProperNoun))
                            || ((adnominal_left || count_left) && pos == FinePos::DependentNoun)
                    })
            }
            Self::AfterAdnominal => {
                matched.span.end == edit.start
                    && origins.into_iter().any(|origin| {
                        origin
                            .rule_path
                            .last()
                            .is_some_and(|rule| Lexicons::is_adnominal_ending_rule(rule.as_str()))
                    })
            }
            Self::BeforeCountedNoun => {
                matched.span.end == edit.start
                    && origins.into_iter().any(|origin| {
                        matches!(
                            atom.analyses[usize::from(origin.analysis_index)].fine_pos,
                            FinePos::Determiner | FinePos::Numeral
                        )
                    })
            }
        }
    }
}

fn is_modifier(resource: &ComponentResource, text: &str) -> bool {
    has_whole_positions(resource, text, |positions| {
        matches!(positions, [ComponentPos::MM | ComponentPos::NR])
    })
}

fn has_whole_positions(
    resource: &ComponentResource,
    text: &str,
    accepts: impl Fn(&[ComponentPos]) -> bool,
) -> bool {
    let mut found = false;
    resource.common_prefix_positions(text.as_bytes(), |length, positions| {
        found |= length == text.len() && accepts(positions);
    });
    found
}
