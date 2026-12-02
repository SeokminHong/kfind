use std::collections::BTreeMap;

use kfind_morph::CoarsePos;
use kfind_query::{BoundaryPolicy, NormalizationMode, QueryPlan};
use unicode_normalization::UnicodeNormalization;

use super::RobustnessPolicy;
use crate::{AnchorBuildError, AnchorBuildLimits, AnchorEngine};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum SpacingBranch {
    Insert,
    Remove { left_bytes: usize },
}

#[derive(Debug)]
pub(super) struct RobustPlan {
    pub(super) anchors: Option<AnchorEngine>,
    pub(super) branches: Vec<Vec<SpacingBranch>>,
}

impl RobustPlan {
    pub(super) fn compile(
        plan: &QueryPlan,
        policy: RobustnessPolicy,
    ) -> Result<Self, AnchorBuildError> {
        let mut entries = BTreeMap::<Box<str>, Vec<SpacingBranch>>::new();
        if policy == RobustnessPolicy::Exploratory
            && plan.graph.is_none()
            && plan.normalization != NormalizationMode::None
            && let [atom] = plan.atoms.as_slice()
            && atom.boundary == BoundaryPolicy::Smart
            && !atom
                .analyses
                .iter()
                .all(|analysis| analysis.coarse_pos == CoarsePos::Literal)
        {
            for program in &atom.programs {
                let Ok(anchor) = std::str::from_utf8(&program.anchor) else {
                    continue;
                };
                if !anchor.chars().all(is_hangul_syllable) || anchor.is_empty() {
                    continue;
                }
                add_anchor(&mut entries, anchor, SpacingBranch::Insert);
                for (cut, _) in anchor.char_indices().skip(1) {
                    let observed = format!("{} {}", &anchor[..cut], &anchor[cut..]);
                    add_anchor(
                        &mut entries,
                        &observed,
                        SpacingBranch::Remove { left_bytes: cut },
                    );
                }
            }
        }
        let (keys, mut branches): (Vec<_>, Vec<_>) = entries.into_iter().unzip();
        for entries in &mut branches {
            entries.sort_unstable();
            entries.dedup();
        }
        let anchors = if keys.is_empty() {
            None
        } else {
            let bytes: Vec<_> = keys.iter().map(|key| key.as_bytes()).collect();
            Some(AnchorEngine::from_unique_anchors(
                &bytes,
                AnchorBuildLimits {
                    max_anchors: plan.limits.max_programs,
                    max_memory_bytes: plan.limits.max_matcher_bytes,
                },
            )?)
        };
        Ok(Self { anchors, branches })
    }
}

fn add_anchor(
    entries: &mut BTreeMap<Box<str>, Vec<SpacingBranch>>,
    nfc: &str,
    branch: SpacingBranch,
) {
    entries.entry(nfc.into()).or_default().push(branch);
    let nfd = nfc.nfd().collect::<String>();
    if nfc != nfd {
        entries.entry(nfd.into()).or_default().push(branch);
    }
}

pub(super) fn is_hangul_syllable(character: char) -> bool {
    matches!(character, '가'..='힣')
}
