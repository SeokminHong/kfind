use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use kfind_morph::{CoarsePos, ContinuationState};
use kfind_query::{BoundaryPolicy, CandidateConsumption, NormalizationMode, QueryPlan};
use unicode_normalization::UnicodeNormalization;

use super::surface::{SurfaceBranch, SurfaceEdit};
use super::{RecoveryRule, RobustnessPolicy};
use crate::{AnchorBuildError, AnchorBuildLimits, AnchorEngine};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct ExactEdit {
    pub(super) rule: RecoveryRule,
    pub(super) offset: usize,
    pub(super) observed_bytes: usize,
    pub(super) replacement: Box<str>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum RecoveryBranch {
    InsertSpace,
    Edit(ExactEdit),
    Local(SurfaceBranch),
}

#[derive(Debug)]
pub(super) struct RobustPlan {
    pub(super) anchors: Option<AnchorEngine>,
    pub(super) branches: Vec<BTreeSet<RecoveryBranch>>,
    pub(super) limited: bool,
}

struct BranchRegistry {
    entries: BTreeMap<Box<str>, BTreeSet<RecoveryBranch>>,
    branch_count: usize,
    limit: usize,
}

impl RobustPlan {
    pub(super) fn compile(
        plan: &QueryPlan,
        policy: RobustnessPolicy,
    ) -> Result<Self, AnchorBuildError> {
        let mut registry = BranchRegistry {
            entries: BTreeMap::new(),
            branch_count: 0,
            limit: plan.limits.max_programs,
        };
        let mut limited = false;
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
            let mut seen = BTreeSet::new();
            for program in &atom.programs {
                let Ok(anchor) = std::str::from_utf8(&program.anchor) else {
                    continue;
                };
                if !anchor.chars().all(is_hangul_syllable) || anchor.is_empty() {
                    continue;
                }
                if matches!(
                    program.consumption,
                    CandidateConsumption::PredicateContinuation {
                        continuation: ContinuationState::CopulaRa,
                        ..
                    }
                ) && let Some(stem) = anchor.strip_suffix('라')
                {
                    let canonical = format!("{anchor}면");
                    if !registry.add_edit(
                        &canonical,
                        stem.len()..anchor.len(),
                        "다",
                        RecoveryRule::NegativeCopulaConditional,
                    ) {
                        limited = true;
                        break;
                    }
                }
                if seen.insert(anchor)
                    && (!registry.add_surface(anchor, RecoveryBranch::InsertSpace)
                        || !registry.surface_edits(anchor))
                {
                    limited = true;
                    break;
                }
            }
        }
        let (keys, branches): (Vec<_>, Vec<_>) = registry.entries.into_iter().unzip();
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
        Ok(Self {
            anchors,
            branches,
            limited,
        })
    }
}

impl BranchRegistry {
    fn surface_edits(&mut self, anchor: &str) -> bool {
        let mut syllables = anchor.char_indices().peekable();
        let scalar_count = anchor.chars().count();
        let canonical: Arc<str> = Arc::from(anchor);
        while let Some((offset, syllable)) = syllables.next() {
            let end = offset + syllable.len_utf8();
            if offset > 0 {
                if !self.add_edit(
                    anchor,
                    offset..offset,
                    " ",
                    RecoveryRule::RemoveInternalSpace,
                ) {
                    return false;
                }
                for punctuation in ["~", "·"] {
                    if !self.add_edit(
                        anchor,
                        offset..offset,
                        punctuation,
                        RecoveryRule::RemoveIntrusivePunctuation,
                    ) {
                        return false;
                    }
                }
            }
            if scalar_count >= 2 && !self.add_local(&canonical, SurfaceEdit::Syllable, offset..end)
            {
                return false;
            }
            if scalar_count >= 3
                && let Some((next, adjacent)) = syllables.peek()
                && syllable != *adjacent
                && !self.add_local(
                    &canonical,
                    SurfaceEdit::AdjacentSyllables,
                    offset..next + adjacent.len_utf8(),
                )
            {
                return false;
            }
        }
        true
    }

    fn add_local(&mut self, canonical: &Arc<str>, edit: SurfaceEdit, range: Range<usize>) -> bool {
        let branch = SurfaceBranch::new(Arc::clone(canonical), edit, range);
        self.add_surface(branch.seed(), RecoveryBranch::Local(branch.clone()))
    }

    fn add_edit(
        &mut self,
        canonical: &str,
        edit: Range<usize>,
        observed: &str,
        rule: RecoveryRule,
    ) -> bool {
        let surface = format!(
            "{}{observed}{}",
            &canonical[..edit.start],
            &canonical[edit.end..]
        );
        self.add_surface(
            &surface,
            RecoveryBranch::Edit(ExactEdit {
                rule,
                offset: edit.start,
                observed_bytes: observed.len(),
                replacement: canonical[edit].into(),
            }),
        )
    }

    fn add_surface(&mut self, nfc: &str, branch: RecoveryBranch) -> bool {
        let nfd = nfc.nfd().collect::<String>();
        let is_new = |key: &str| {
            self.entries
                .get(key)
                .is_none_or(|known| !known.contains(&branch))
        };
        let added = usize::from(is_new(nfc)) + usize::from(nfd != nfc && is_new(&nfd));
        if added > self.limit - self.branch_count {
            return false;
        }
        self.branch_count += added;
        if nfc != nfd {
            self.entries
                .entry(nfd.into_boxed_str())
                .or_default()
                .insert(branch.clone());
        }
        self.entries.entry(nfc.into()).or_default().insert(branch);
        true
    }
}

pub(super) fn is_hangul_syllable(character: char) -> bool {
    matches!(character, '가'..='힣')
}
