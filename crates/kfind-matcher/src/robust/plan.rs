use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use kfind_morph::{CoarsePos, ContinuationState};
use kfind_query::{
    BoundaryPolicy, CandidateConsumption, CoreMapping, NormalizationMode, QueryPlan,
};
use unicode_normalization::UnicodeNormalization;

use super::RecoveryRule;
use super::surface::{SurfaceBranch, SurfaceEdit, hangul_components};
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
    BoundaryEdit,
    ParticleTail,
    Edit(ExactEdit),
    WholeTransposition(Box<str>),
    AspiratedEnding(char),
    Local(SurfaceBranch),
}

impl RecoveryBranch {
    pub(super) const fn may_return_inside_a_standard_token(&self) -> bool {
        matches!(self, Self::Edit(_))
    }
}

#[derive(Debug)]
pub(super) struct RobustPlan {
    pub(super) anchors: Option<AnchorEngine>,
    pub(super) branches: Vec<BTreeSet<RecoveryBranch>>,
    pub(super) limited: bool,
    pub(super) predicate_ending_variants: bool,
    pub(super) whole_transpositions: bool,
    pub(super) particle_keys: Vec<(usize, super::dubeolsik::Keys)>,
}

struct BranchRegistry {
    entries: BTreeMap<Box<str>, BTreeSet<RecoveryBranch>>,
    branch_count: usize,
    limit: usize,
    include_nfd: bool,
}

impl RobustPlan {
    pub(super) fn compile(plan: &QueryPlan) -> Result<Option<Self>, AnchorBuildError> {
        let [atom] = plan.atoms.as_slice() else {
            return Ok(None);
        };
        if plan.graph.is_some()
            || plan.normalization == NormalizationMode::None
            || atom.boundary != BoundaryPolicy::Smart
            || atom
                .analyses
                .iter()
                .all(|analysis| analysis.coarse_pos == CoarsePos::Literal)
        {
            return Ok(None);
        }
        let mut registry = BranchRegistry {
            entries: BTreeMap::new(),
            branch_count: 0,
            limit: plan.limits.max_programs,
            include_nfd: plan.normalization == NormalizationMode::Canonical,
        };
        let mut limited = false;
        let predicate_ending_variants = atom
            .analyses
            .iter()
            .any(|analysis| matches!(analysis.coarse_pos, CoarsePos::Verb | CoarsePos::Adjective));
        {
            let mut surfaces = BTreeSet::new();
            let mut nominal_surfaces = BTreeSet::new();
            let mut aspirated_stems = BTreeSet::new();
            for program in &atom.programs {
                let Ok(anchor) = std::str::from_utf8(&program.anchor) else {
                    continue;
                };
                if !anchor.chars().all(is_hangul_syllable) || anchor.is_empty() {
                    continue;
                }
                let stem = match program.core_mapping {
                    CoreMapping::WholeAnchor => anchor,
                    CoreMapping::PrefixBytes(end) => &anchor[..end],
                };
                if predicate_ending_variants
                    && super::aspiration::has_aspirating_final(stem)
                    && program.origins.iter().any(|origin| {
                        matches!(
                            atom.analyses[usize::from(origin.analysis_index)].coarse_pos,
                            CoarsePos::Verb | CoarsePos::Adjective
                        )
                    })
                {
                    aspirated_stems.insert(stem);
                }
                if matches!(
                    program.consumption,
                    CandidateConsumption::NominalParticleChain { .. }
                ) {
                    nominal_surfaces.insert(anchor);
                    if !registry.add_surface(anchor, RecoveryBranch::ParticleTail) {
                        limited = true;
                        break;
                    }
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
                if program.origins.iter().any(|origin| {
                    origin
                        .rule_path
                        .last()
                        .is_some_and(|rule| rule.as_str() == "ending.future-adnominal")
                }) && let Some((offset, ending)) = anchor.char_indices().next_back()
                    && let [onset, 'ᅬ', 'ᆯ'] = hangul_components(ending)
                {
                    let observed = [onset, 'ᅫ', 'ᆯ'].into_iter().nfc().collect::<String>();
                    if !registry.add_edit(
                        anchor,
                        offset..anchor.len(),
                        &observed,
                        RecoveryRule::OeAdnominalVowelConfusion,
                    ) {
                        limited = true;
                        break;
                    }
                }
                if matches!(
                    program.consumption,
                    CandidateConsumption::PredicateContinuation {
                        continuation: ContinuationState::AOrEo | ContinuationState::Past,
                        ..
                    }
                ) && let CoreMapping::PrefixBytes(core_end) = program.core_mapping
                    && let Some(observed) = match anchor.get(core_end..) {
                        Some("아") => Some("어"),
                        Some("어") => Some("아"),
                        Some("았") => Some("었"),
                        Some("었") => Some("았"),
                        _ => None,
                    }
                    && !registry.add_edit(
                        anchor,
                        core_end..anchor.len(),
                        observed,
                        RecoveryRule::PredicateEndingHarmony,
                    )
                {
                    limited = true;
                    break;
                }
                surfaces.insert(anchor);
            }
            if !limited {
                for &anchor in &surfaces {
                    if !registry.add_surface(anchor, RecoveryBranch::BoundaryEdit)
                        || !registry.surface_edits(anchor, &surfaces)
                    {
                        limited = true;
                        break;
                    }
                }
            }
            if !limited {
                for surface in nominal_surfaces {
                    if !super::dubeolsik::transpositions_without_a_shared_edge(
                        surface,
                        |observed| {
                            registry.add_surface(
                                observed,
                                RecoveryBranch::WholeTransposition(surface.into()),
                            )
                        },
                    ) {
                        limited = true;
                        break;
                    }
                }
            }
            if !limited {
                for stem in aspirated_stems {
                    if let Some(observed) = super::aspiration::observed_stem(stem)
                        && let Some(last) = stem.chars().next_back()
                        && !registry.add_surface(&observed, RecoveryBranch::AspiratedEnding(last))
                    {
                        limited = true;
                        break;
                    }
                }
            }
        }
        let (keys, branches): (Vec<_>, Vec<_>) = registry.entries.into_iter().unzip();
        let whole_transpositions = branches
            .iter()
            .flatten()
            .any(|branch| matches!(branch, RecoveryBranch::WholeTransposition(_)));
        if keys.is_empty() && !limited {
            return Ok(None);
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
        let particle_keys = if branches
            .iter()
            .any(|routes| routes.contains(&RecoveryBranch::ParticleTail))
        {
            plan.particle_allomorphs
                .iter()
                .enumerate()
                .filter_map(|(index, particle)| {
                    super::dubeolsik::Keys::from_surface(&particle.surface)
                        .map(|keys| (index, keys))
                })
                .collect()
        } else {
            Vec::new()
        };
        Ok(Some(Self {
            anchors,
            branches,
            limited,
            predicate_ending_variants,
            whole_transpositions,
            particle_keys,
        }))
    }
}

impl BranchRegistry {
    fn surface_edits(&mut self, anchor: &str, surfaces: &BTreeSet<&str>) -> bool {
        let mut syllables = anchor.char_indices().peekable();
        let scalar_count = anchor.chars().count();
        let canonical: Arc<str> = Arc::from(anchor);
        // A retained prefix containing the whole edit can verify the same repaired tail.
        let shortest_prefix = |required_end| {
            !anchor
                .char_indices()
                .map(|(offset, _)| offset)
                .filter(|&offset| offset >= required_end)
                .any(|offset| surfaces.contains(&anchor[..offset]))
        };
        while let Some((offset, syllable)) = syllables.next() {
            let end = offset + syllable.len_utf8();
            if offset > 0 && shortest_prefix(end) {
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
            if scalar_count >= 2
                && shortest_prefix(end.max('가'.len_utf8() * 2))
                && !self.add_local(&canonical, SurfaceEdit::Syllable, offset..end)
            {
                return false;
            }
            if scalar_count >= 3
                && let Some((next, adjacent)) = syllables.peek()
                && shortest_prefix((next + adjacent.len_utf8()).max('가'.len_utf8() * 3))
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
        let nfd = self.include_nfd.then(|| nfc.nfd().collect::<String>());
        let nfd = nfd.filter(|key| key != nfc);
        let is_new = |key: &str| {
            self.entries
                .get(key)
                .is_none_or(|known| !known.contains(&branch))
        };
        let added = usize::from(is_new(nfc)) + usize::from(nfd.as_deref().is_some_and(is_new));
        if added > self.limit - self.branch_count {
            return false;
        }
        self.branch_count += added;
        if let Some(nfd) = nfd {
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
