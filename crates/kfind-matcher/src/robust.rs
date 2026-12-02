//! Optional, query-conditioned recovery of nonstandard source text.

mod coordinates;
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
    CollapseRepeatedSyllable,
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
            Self::CollapseRepeatedSyllable => "repetition.collapse-repeated-syllable",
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
        let matcher = &self.matcher;
        let canonical = matcher.find_all_with_meta(input.as_bytes());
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
                for branch in &plan.branches[hit.anchor_index] {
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
                            verify(
                                start..start + edit.observed_bytes,
                                &edit.replacement,
                                edit.rule,
                                None,
                            );
                        }
                        RecoveryBranch::Local(branch) => {
                            branch.repairs(
                                window.normalized(),
                                &anchor,
                                |edit, replacement, rule| {
                                    let competing = competing_surface.get_or_insert_with(|| {
                                        self.component.as_deref().is_some_and(|resource| {
                                            spacing::has_whole_positions(
                                                resource,
                                                window.normalized(),
                                                |positions| {
                                                    positions.iter().any(|pos| {
                                                        pos.is_nominal_tag() || pos.is_predicate()
                                                    })
                                                },
                                            )
                                        })
                                    });
                                    if !*competing {
                                        verify(edit, replacement, rule, None);
                                    }
                                },
                            );
                        }
                    }
                }
                diagnostics.competing_surface_windows +=
                    usize::from(competing_surface == Some(true));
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
            RecoveryRule::NegativeCopulaConditional => {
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
