//! Optional, query-conditioned recovery of nonstandard source text.

#[cfg(feature = "contextual-evidence")]
mod contextual;
mod coordinates;
mod particles;
mod plan;
mod spacing;
mod surface;

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use kfind_data::ComponentResource;
use kfind_query::{PhraseMatch, VerifiedSpan};

use self::coordinates::RecoveredWindow;
use self::plan::{RecoveryBranch, RobustPlan};
use self::spacing::WordBreak;
use crate::boundary::{is_boundary_after, is_boundary_before};
use crate::{AnalysisWindow, DEFAULT_ANALYSIS_WINDOW_LIMITS, MorphMatcher};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RobustnessPolicy {
    #[default]
    Off,
    Conservative,
    Exploratory,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RecoveryRule {
    InsertWordSpace,
    RemoveInternalSpace,
    NegativeCopulaConditional,
    PredicateEndingHarmony,
    RepairParticleAllomorph,
    OeAdnominalVowelConfusion,
    CollapseRepeatedSyllable,
    CollapseLengthenedVowel,
    TransposeAdjacentSyllables,
    RemoveIntrusivePunctuation,
    ReplaceJamo,
    InsertJamo,
    RemoveJamo,
}

impl RecoveryRule {
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::InsertWordSpace => "spacing-merge.insert-word-space",
            Self::RemoveInternalSpace => "spacing-split.remove-internal-space",
            Self::NegativeCopulaConditional => "nonstandard-morphology.negative-copula-conditional",
            Self::PredicateEndingHarmony => "nonstandard-morphology.predicate-ending-harmony",
            Self::RepairParticleAllomorph => "nonstandard-morphology.particle-allomorph",
            Self::OeAdnominalVowelConfusion => "orthographic-confusion.oe-adnominal-vowel",
            Self::CollapseRepeatedSyllable => "repetition.collapse-repeated-syllable",
            Self::CollapseLengthenedVowel => "repetition.collapse-lengthened-vowel",
            Self::TransposeAdjacentSyllables => "hangul-typo.transpose-adjacent-syllables",
            Self::RemoveIntrusivePunctuation => "punctuation-intrusion.remove-internal-separator",
            Self::ReplaceJamo => "hangul-typo.replace-jamo",
            Self::InsertJamo => "hangul-typo.insert-jamo",
            Self::RemoveJamo => "hangul-typo.remove-jamo",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecoveryEvidence {
    pub rule: RecoveryRule,
    pub supporting_rules: Vec<RecoveryRule>,
    pub edit_cost: u8,
    pub raw_window: Range<usize>,
    pub raw_edit: Range<usize>,
    pub analysis_edit: Range<usize>,
    pub analysis_input: String,
    pub analysis_match: PhraseMatch,
    pub verification: RecoveryVerification,
    pub contextual_incomplete: bool,
    pub raw_contextual_range: Option<Range<usize>>,
    #[cfg(feature = "contextual-evidence")]
    pub raw_construction: Option<crate::ContextualConstructionEvidence>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecoveryVerification {
    Morphology,
    SyntaxPrecision,
    FramePrecision,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RobustMatch {
    pub matched: PhraseMatch,
    pub recovery: Option<RecoveryEvidence>,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct RecoveryDiagnostics {
    pub anchor_hits: usize,
    pub verification_attempts: usize,
    pub window_rejections: usize,
    pub competing_surface_windows: usize,
    pub plan_limit_reached: bool,
    pub spacing_context_unavailable: bool,
    pub contextual_window_rejections: usize,
}

#[derive(Debug)]
pub struct RobustMatcher {
    matcher: MorphMatcher,
    recovery: Option<RobustPlan>,
    component: Option<Arc<ComponentResource>>,
}

impl RobustMatcher {
    pub fn new(
        matcher: MorphMatcher,
        policy: RobustnessPolicy,
        component: Option<Arc<ComponentResource>>,
    ) -> Self {
        let recovery = RobustPlan::compile(matcher.plan(), policy).ok();
        Self {
            matcher,
            recovery,
            component,
        }
    }

    pub fn find_all(&self, input: &str) -> (Vec<RobustMatch>, RecoveryDiagnostics) {
        let canonical = self.matcher.find_all_with_meta(input.as_bytes());
        self.find_with_canonical(input, canonical)
    }

    #[must_use]
    pub fn plan(&self) -> &kfind_query::QueryPlan {
        self.matcher.plan()
    }

    /// Measures the unchanged canonical verifier for comparison with recovery diagnostics.
    pub fn canonical_work(&self, input: &str) -> crate::VerificationCounters {
        self.matcher.verification_counters(input.as_bytes())
    }

    fn find_with_canonical(
        &self,
        input: &str,
        canonical: Vec<PhraseMatch>,
    ) -> (Vec<RobustMatch>, RecoveryDiagnostics) {
        let matcher = &self.matcher;
        let mut diagnostics = RecoveryDiagnostics {
            plan_limit_reached: self.recovery.as_ref().is_none_or(|plan| plan.limited),
            ..RecoveryDiagnostics::default()
        };
        let mut recovered = BTreeMap::new();
        if let Some(plan) = &self.recovery
            && let Some(anchors) = &plan.anchors
        {
            for hit in anchors.hits(input.as_bytes(), 0) {
                diagnostics.anchor_hits += 1;
                let branches = &plan.branches[hit.anchor_index];
                let whole_standard = standard_token_contains(&canonical, input, &hit.span);
                if whole_standard
                    && !branches
                        .iter()
                        .any(RecoveryBranch::may_return_inside_a_standard_token)
                {
                    continue;
                }
                let Ok(window) = AnalysisWindow::extract(
                    input.as_bytes(),
                    hit.span.clone(),
                    DEFAULT_ANALYSIS_WINDOW_LIMITS,
                ) else {
                    diagnostics.window_rejections += 1;
                    continue;
                };
                let Some(anchor) = window.normalized_span(hit.span.clone()) else {
                    continue;
                };
                let mut competing_surface = None;
                let mut standard_local_surface = None;
                let mut has_source_competitor = || {
                    *competing_surface.get_or_insert_with(|| {
                        self.component.as_deref().is_some_and(|resource| {
                            matcher.has_attested_competing_surface(resource, window.normalized())
                        })
                    })
                };
                let mut verify = |edit, replacement, rule, word_break: Option<WordBreak>| {
                    let Some(repair) = RecoveredWindow::new(&window, edit, replacement) else {
                        diagnostics.window_rejections += 1;
                        return;
                    };
                    diagnostics.verification_attempts += 1;
                    verify_repair(
                        matcher,
                        &canonical,
                        &hit.span,
                        &repair,
                        rule,
                        word_break,
                        &mut recovered,
                    );
                };
                for branch in branches {
                    if whole_standard && !branch.may_return_inside_a_standard_token() {
                        continue;
                    }
                    match branch {
                        RecoveryBranch::InsertSpace => {
                            if overlaps_standard(&canonical, &hit.span) {
                                continue;
                            }
                            let Some(component) = self.component.as_deref() else {
                                diagnostics.spacing_context_unavailable = true;
                                continue;
                            };
                            let text = window.normalized();
                            let cuts_after = text[anchor.end..]
                                .char_indices()
                                .map(|(offset, _)| anchor.end + offset);
                            for cut in std::iter::once(anchor.start).chain(cuts_after) {
                                if let Some(word_break) =
                                    WordBreak::new(component, text, cut, cut == anchor.start)
                                {
                                    if has_source_competitor() {
                                        break;
                                    }
                                    verify(
                                        cut..cut,
                                        " ",
                                        RecoveryRule::InsertWordSpace,
                                        Some(word_break),
                                    );
                                }
                            }
                        }
                        RecoveryBranch::Edit(edit) => {
                            let start = anchor.start + edit.offset;
                            if edit.rule == RecoveryRule::RemoveInternalSpace
                                && self.component.as_deref().is_some_and(|resource| {
                                    let text = window.normalized();
                                    spacing::has_separate_marked_nominal(
                                        matcher,
                                        resource,
                                        &text[..start],
                                        &text[start + edit.observed_bytes..],
                                    )
                                })
                            {
                                continue;
                            }
                            verify(
                                start..start + edit.observed_bytes,
                                &edit.replacement,
                                edit.rule,
                                None,
                            );
                        }
                        RecoveryBranch::ParticleAllomorph => {
                            if has_same_standard_span(&canonical, &window.raw_span()) {
                                continue;
                            }
                            particles::repair_initial_particle(
                                matcher,
                                window.normalized(),
                                &anchor,
                                |edit, replacement| {
                                    if !has_source_competitor() {
                                        verify(
                                            edit,
                                            replacement,
                                            RecoveryRule::RepairParticleAllomorph,
                                            None,
                                        );
                                    }
                                },
                            );
                        }
                        RecoveryBranch::Local(branch) => {
                            branch.repairs(
                                window.normalized(),
                                &anchor,
                                |edit, replacement, rule| {
                                    if !has_source_competitor()
                                        && !*standard_local_surface.get_or_insert_with(|| {
                                            let raw = window.normalized();
                                            matcher.find_span_at(raw.as_bytes(), 0)
                                                == Some(0..raw.len())
                                        })
                                    {
                                        verify(edit, replacement, rule, None);
                                    }
                                },
                            );
                        }
                    }
                }
                diagnostics.competing_surface_windows += usize::from(
                    competing_surface == Some(true) || standard_local_surface == Some(true),
                );
            }
        }

        let mut matches: Vec<_> = canonical
            .into_iter()
            .map(|matched| RobustMatch {
                matched,
                recovery: None,
            })
            .chain(recovered.into_values())
            .collect();
        matches.sort_unstable_by_key(|result| (result.matched.span.start, result.matched.span.end));
        (matches, diagnostics)
    }
}

fn verify_repair(
    matcher: &MorphMatcher,
    canonical: &[PhraseMatch],
    anchor: &Range<usize>,
    repair: &RecoveredWindow<'_>,
    rule: RecoveryRule,
    word_break: Option<WordBreak>,
    recovered: &mut BTreeMap<(usize, usize), RobustMatch>,
) {
    let edit = repair.analysis_edit();
    for analysis_match in matcher.find_all_with_meta(repair.analysis().as_bytes()) {
        let span = &analysis_match.span;
        let uses_edit = match rule {
            RecoveryRule::InsertWordSpace => word_break
                .is_some_and(|boundary| boundary.supports(matcher.plan(), &analysis_match, &edit)),
            RecoveryRule::RemoveInternalSpace | RecoveryRule::RemoveIntrusivePunctuation => {
                span.start < edit.start && edit.end < span.end
            }
            RecoveryRule::NegativeCopulaConditional
            | RecoveryRule::PredicateEndingHarmony
            | RecoveryRule::OeAdnominalVowelConfusion => {
                span.start <= edit.start && edit.end <= span.end
            }
            _ => span.start == 0 && span.end == repair.analysis().len(),
        };
        if !uses_edit {
            continue;
        }
        let Some(matched) = project_match(repair, &analysis_match) else {
            continue;
        };
        let span = &matched.span;
        if span.start > anchor.start
            || span.end < anchor.end
            || has_same_standard_span(canonical, span)
        {
            continue;
        }
        let result = recovered.entry((span.start, span.end));
        let evidence = || RecoveryEvidence {
            rule,
            supporting_rules: vec![rule],
            edit_cost: 1,
            raw_window: repair.raw_window(),
            raw_edit: repair.raw_edit(),
            analysis_edit: edit.clone(),
            analysis_input: repair.analysis().to_owned(),
            analysis_match: analysis_match.clone(),
            verification: RecoveryVerification::Morphology,
            contextual_incomplete: false,
            raw_contextual_range: None,
            #[cfg(feature = "contextual-evidence")]
            raw_construction: None,
        };
        match result {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(RobustMatch {
                    matched,
                    recovery: Some(evidence()),
                });
            }
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                let previous = entry.get_mut();
                let current = previous
                    .recovery
                    .as_mut()
                    .expect("recovery map stores repaired candidates");
                if current.raw_window == repair.raw_window()
                    && current.raw_edit == repair.raw_edit()
                    && current.analysis_edit == edit
                    && current.analysis_input == repair.analysis()
                    && current.analysis_match == analysis_match
                {
                    if let Err(index) = current.supporting_rules.binary_search(&rule) {
                        current.supporting_rules.insert(index, rule);
                    }
                    current.rule = current.rule.min(rule);
                } else if (rule, repair.raw_edit().start, repair.analysis())
                    < (
                        current.rule,
                        current.raw_edit.start,
                        current.analysis_input.as_str(),
                    )
                {
                    *previous = RobustMatch {
                        matched,
                        recovery: Some(evidence()),
                    };
                }
            }
        }
    }
}

fn overlaps_standard(canonical: &[PhraseMatch], span: &Range<usize>) -> bool {
    let first = canonical.partition_point(|standard| standard.span.end <= span.start);
    canonical
        .get(first)
        .is_some_and(|standard| standard.span.start < span.end)
}

fn has_same_standard_span(canonical: &[PhraseMatch], span: &Range<usize>) -> bool {
    let first = canonical.partition_point(|standard| standard.span.start < span.start);
    canonical
        .get(first)
        .is_some_and(|standard| standard.span == *span)
}

fn standard_token_contains(canonical: &[PhraseMatch], input: &str, anchor: &Range<usize>) -> bool {
    let first = canonical.partition_point(|matched| matched.span.end <= anchor.start);
    canonical.get(first).is_some_and(|matched| {
        matched.span.start <= anchor.start
            && matched.span.end >= anchor.end
            && is_boundary_before(input.as_bytes(), matched.span.start)
            && is_boundary_after(input.as_bytes(), matched.span.end)
    })
}

fn project_match(repair: &RecoveredWindow<'_>, matched: &PhraseMatch) -> Option<PhraseMatch> {
    let span = repair.raw_span(matched.span.clone())?;
    if span.is_empty() {
        return None;
    }
    let atoms = matched
        .atoms
        .iter()
        .map(|atom| {
            Some(VerifiedSpan {
                core: repair.raw_span(atom.core.clone())?,
                token: repair.raw_span(atom.token.clone())?,
                origins: atom.origins.clone(),
            })
        })
        .collect::<Option<_>>()?;
    Some(PhraseMatch { span, atoms })
}
