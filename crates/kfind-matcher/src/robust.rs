//! Optional, query-conditioned recovery of nonstandard source text.

mod aspiration;
#[cfg(feature = "contextual-evidence")]
mod contextual;
#[cfg(feature = "contextual-evidence")]
pub(crate) use contextual::{PrecisionEvidence, PrecisionObservation, PrecisionObservations};
mod coordinates;
mod dubeolsik;
mod particles;
mod plan;
mod reuse;
mod spacing;
mod surface;
mod trace;

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use kfind_data::ComponentResource;
use kfind_morph::{CoarsePos, ConstraintResolver};
use kfind_query::{BoundaryPolicy, PhraseMatch, VerifiedSpan};

use self::coordinates::RecoveredWindow;
use self::plan::{RecoveryBranch, RobustPlan};
use self::reuse::VerificationReuse;
use self::spacing::WordBreak;
use self::trace::RecoveryTrace;
pub use self::trace::{RecoveryTraceEvent, RecoveryTraceStage};
use crate::boundary::{is_boundary_after, is_boundary_before};
use crate::window::AnalysisWindowRef;
use crate::{AnalysisWindowError, AnchorBuildError, DEFAULT_ANALYSIS_WINDOW_LIMITS, MorphMatcher};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RobustnessPolicy {
    #[default]
    Off,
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
    DubeolsikMissingKey,
    DubeolsikDuplicateKey,
    DubeolsikExtraKey,
    DubeolsikSubstituteKey,
    DubeolsikTransposeKeys,
    RegionalPoliteEnding,
    DubeolsikRepeatedEndingKeys,
    AspiratedPredicateEnding,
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
            Self::DubeolsikMissingKey => "dubeolsik.missing-key",
            Self::DubeolsikDuplicateKey => "dubeolsik.duplicate-key",
            Self::DubeolsikExtraKey => "dubeolsik.extra-key",
            Self::DubeolsikSubstituteKey => "dubeolsik.substitute-key",
            Self::DubeolsikTransposeKeys => "dubeolsik.transpose-keys",
            Self::RegionalPoliteEnding => "regional-morphology.polite-ending",
            Self::DubeolsikRepeatedEndingKeys => "dubeolsik.repeated-ending-keys",
            Self::AspiratedPredicateEnding => "phonetic-spelling.aspirated-predicate-ending",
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

pub use crate::SearchStatus as RecoverySearchStatus;

#[derive(Debug)]
pub struct RecoverySearchReport {
    pub status: RecoverySearchStatus,
    pub diagnostics: RecoveryDiagnostics,
}

pub(crate) struct RecoveryWorkspace {
    remaining: usize,
    minimum_remaining: usize,
    exhausted: bool,
}

impl RecoveryWorkspace {
    pub(crate) fn new(bytes: usize) -> Self {
        Self {
            remaining: bytes,
            minimum_remaining: bytes,
            exhausted: false,
        }
    }

    pub(crate) fn exhausted(&self) -> bool {
        self.exhausted
    }

    pub(crate) fn reserved_from(&self, total: usize) -> usize {
        total - self.minimum_remaining
    }

    fn reserve(&mut self, bytes: usize) -> bool {
        if let Some(remaining) = self.remaining.checked_sub(bytes) {
            self.remaining = remaining;
            self.minimum_remaining = self.minimum_remaining.min(remaining);
            true
        } else {
            self.exhausted = true;
            false
        }
    }

    // The old payload is replaced in this batch. At most one replacement
    // coexists with its predecessor in the verifier's local scratch space.
    fn replace(&mut self, previous: usize, next: usize) -> bool {
        if next > previous {
            self.reserve(next - previous)
        } else {
            self.remaining += previous - next;
            true
        }
    }
}

struct RetainedRecoveries<'a> {
    matches: BTreeMap<(usize, usize), RobustMatch>,
    workspace: Option<&'a mut RecoveryWorkspace>,
}

#[cfg(test)]
mod workspace_tests {
    use super::RecoveryWorkspace;

    #[test]
    fn replacing_evidence_reuses_capacity_and_preserves_peak() {
        let mut workspace = RecoveryWorkspace::new(100);
        assert!(workspace.reserve(80));
        assert!(workspace.replace(60, 72));
        assert!(workspace.replace(72, 12));
        assert_eq!(workspace.reserved_from(100), 92);
        assert!(workspace.reserve(60));
        assert!(!workspace.reserve(9));
        assert!(workspace.exhausted());
    }
}

impl RetainedRecoveries<'_> {
    fn exhausted(&self) -> bool {
        self.workspace
            .as_ref()
            .is_some_and(|workspace| workspace.exhausted())
    }
}

/// Competition checks to disable in a recovery evaluation.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RecoveryAblation {
    pub attested_source: bool,
    pub local_standard: bool,
}

#[derive(Debug)]
pub struct RobustMatcher {
    matcher: Arc<MorphMatcher>,
    recovery: RecoveryPlanState,
    component: Option<Arc<ComponentResource>>,
}

#[derive(Debug)]
enum RecoveryPlanState {
    Skipped,
    Unsupported,
    Ready(RobustPlan),
    Failed(AnchorBuildError),
}

impl RecoveryPlanState {
    fn limit_reached(&self) -> bool {
        match self {
            Self::Ready(plan) => plan.limited,
            Self::Failed(
                AnchorBuildError::TooManyAnchors { .. } | AnchorBuildError::MemoryLimit { .. },
            ) => true,
            _ => false,
        }
    }
}

impl RobustMatcher {
    pub(crate) fn has_recovery_anchor(&self, source: &[u8]) -> bool {
        if let RecoveryPlanState::Ready(plan) = &self.recovery
            && let Some(anchors) = &plan.anchors
        {
            return anchors.hits(source, 0).next().is_some();
        }
        false
    }

    pub fn new(
        matcher: impl Into<Arc<MorphMatcher>>,
        policy: RobustnessPolicy,
        component: Option<Arc<ComponentResource>>,
    ) -> Self {
        let matcher = matcher.into();
        let recovery = if policy == RobustnessPolicy::Exploratory {
            match RobustPlan::compile(matcher.plan()) {
                Ok(Some(plan)) => RecoveryPlanState::Ready(plan),
                Ok(None) => RecoveryPlanState::Unsupported,
                Err(error) => RecoveryPlanState::Failed(error),
            }
        } else {
            RecoveryPlanState::Skipped
        };
        Self {
            matcher,
            recovery,
            component,
        }
    }

    pub fn find_all(&self, input: &str) -> (Vec<RobustMatch>, RecoveryDiagnostics) {
        let (matches, report) = self.find_all_with_report(input);
        (matches, report.diagnostics)
    }

    /// Returns matches, recovery counters, and completion status for this input.
    pub fn find_all_with_report(&self, input: &str) -> (Vec<RobustMatch>, RecoverySearchReport) {
        let canonical = self.matcher.find_all_with_meta(input.as_bytes());
        self.find_with_canonical::<true, true>(input, canonical, &(), &|_| true)
    }

    pub(crate) fn find_all_with_structural_diagnostics(
        &self,
        input: &str,
        diagnostics: &crate::SearchDiagnostics,
        observe_status: &impl Fn(usize) -> bool,
    ) -> (Vec<RobustMatch>, RecoverySearchReport) {
        let mut canonical = Vec::new();
        self.matcher.visit_matches(
            input.as_bytes(),
            crate::morph::MatchMetadata::Provenance,
            diagnostics,
            |matched, _| {
                canonical.push(matched);
                true
            },
        );
        self.find_with_canonical::<true, true>(input, canonical, &(), observe_status)
    }

    /// Returns recovery availability before any source text is examined.
    #[must_use]
    pub fn initial_recovery_status(&self) -> RecoverySearchStatus {
        if self.recovery.limit_reached() {
            return RecoverySearchStatus::VerificationLimit;
        }
        match self.recovery {
            RecoveryPlanState::Unsupported => RecoverySearchStatus::Unsupported,
            RecoveryPlanState::Failed(_) => RecoverySearchStatus::Failed,
            _ => RecoverySearchStatus::Complete,
        }
    }

    /// Returns the underlying error when the recovery searcher could not initialize.
    #[must_use]
    pub fn recovery_plan_error(&self) -> Option<&AnchorBuildError> {
        match &self.recovery {
            RecoveryPlanState::Failed(error) => Some(error),
            _ => None,
        }
    }

    #[doc(hidden)]
    pub fn find_all_ablation(
        &self,
        input: &str,
        ablation: RecoveryAblation,
    ) -> (Vec<RobustMatch>, RecoveryDiagnostics) {
        let canonical = self.matcher.find_all_with_meta(input.as_bytes());
        let (matches, report) = match (ablation.attested_source, ablation.local_standard) {
            (false, false) => {
                self.find_with_canonical::<true, true>(input, canonical, &(), &|_| true)
            }
            (true, false) => {
                self.find_with_canonical::<false, true>(input, canonical, &(), &|_| true)
            }
            (false, true) => {
                self.find_with_canonical::<true, false>(input, canonical, &(), &|_| true)
            }
            (true, true) => {
                self.find_with_canonical::<false, false>(input, canonical, &(), &|_| true)
            }
        };
        (matches, report.diagnostics)
    }

    #[doc(hidden)]
    pub fn find_all_traced(
        &self,
        input: &str,
    ) -> (
        Vec<RobustMatch>,
        RecoveryDiagnostics,
        Vec<RecoveryTraceEvent>,
    ) {
        let canonical = self.matcher.find_all_with_meta(input.as_bytes());
        let trace = std::cell::RefCell::default();
        let (matches, report) =
            self.find_with_canonical::<true, true>(input, canonical, &trace, &|_| true);
        (matches, report.diagnostics, trace.into_inner())
    }

    #[must_use]
    pub fn plan(&self) -> &kfind_query::QueryPlan {
        self.matcher.plan()
    }

    pub(crate) fn standard(&self) -> &MorphMatcher {
        &self.matcher
    }

    /// Measures the unchanged canonical verifier for comparison with recovery diagnostics.
    pub fn canonical_work(&self, input: &str) -> crate::VerificationCounters {
        self.matcher.verification_counters(input.as_bytes())
    }

    pub(crate) fn search_atom_candidates(
        &self,
        input: &str,
        candidates: Vec<PhraseMatch>,
        observe_status: &impl Fn(usize) -> bool,
        workspace: &mut RecoveryWorkspace,
    ) -> (Vec<RobustMatch>, RecoverySearchReport) {
        self.find_with_recovery_workspace::<true, true>(
            input,
            candidates,
            &(),
            observe_status,
            Some(workspace),
        )
    }

    fn find_with_canonical<const CHECK_SOURCE: bool, const CHECK_LOCAL: bool>(
        &self,
        input: &str,
        canonical: Vec<PhraseMatch>,
        trace: &impl RecoveryTrace,
        observe_status: &impl Fn(usize) -> bool,
    ) -> (Vec<RobustMatch>, RecoverySearchReport) {
        self.find_with_recovery_workspace::<CHECK_SOURCE, CHECK_LOCAL>(
            input,
            canonical,
            trace,
            observe_status,
            None,
        )
    }

    fn find_with_recovery_workspace<const CHECK_SOURCE: bool, const CHECK_LOCAL: bool>(
        &self,
        input: &str,
        canonical: Vec<PhraseMatch>,
        trace: &impl RecoveryTrace,
        observe_status: &impl Fn(usize) -> bool,
        workspace: Option<&mut RecoveryWorkspace>,
    ) -> (Vec<RobustMatch>, RecoverySearchReport) {
        let matcher = &self.matcher;
        let mut status = self.initial_recovery_status();
        let mut diagnostics = RecoveryDiagnostics {
            plan_limit_reached: self.recovery.limit_reached(),
            ..RecoveryDiagnostics::default()
        };
        let mut recovered = RetainedRecoveries {
            matches: BTreeMap::new(),
            workspace,
        };
        let mut trailing_jamo_window_start = None;
        let mut predicate_variant_window_start = None;
        if let RecoveryPlanState::Ready(plan) = &self.recovery
            && let Some(anchors) = &plan.anchors
        {
            let standard = StandardSpans::new(&canonical);
            let source_resolver = if CHECK_SOURCE
                && (!plan.particle_keys.is_empty()
                    || plan.predicate_ending_variants
                    || plan.whole_transpositions)
            {
                self.component
                    .as_ref()
                    .cloned()
                    .map(ConstraintResolver::new)
            } else {
                None
            };
            let mut verification_reuse = VerificationReuse::default();
            for hit in anchors.hits(input.as_bytes(), 0) {
                if recovered.exhausted() {
                    break;
                }
                diagnostics.anchor_hits += 1;
                let site = RecoverySite {
                    anchor: &hit.span,
                    input,
                    trace,
                    component: self.component.as_deref(),
                };
                site.record_anchor(RecoveryTraceStage::Anchor);
                let branches = &plan.branches[hit.anchor_index];
                let whole_standard = standard.token_contains(input, &hit.span);
                if whole_standard
                    && !branches
                        .iter()
                        .any(RecoveryBranch::may_return_inside_a_standard_token)
                {
                    site.record_anchor(RecoveryTraceStage::StandardCoverage);
                    continue;
                }
                let window = match AnalysisWindowRef::extract(
                    input.as_bytes(),
                    hit.span.clone(),
                    DEFAULT_ANALYSIS_WINDOW_LIMITS,
                ) {
                    Ok(window) => window,
                    Err(error) => {
                        diagnostics.window_rejections += 1;
                        let reason = match error {
                            AnalysisWindowError::RawBytes { .. }
                            | AnalysisWindowError::NormalizedScalars { .. } => {
                                RecoverySearchStatus::VerificationLimit
                            }
                            _ => RecoverySearchStatus::Partial,
                        };
                        if observe_status(hit.span.start) {
                            status = status.max(reason);
                        }
                        site.record_anchor(RecoveryTraceStage::WindowLimit);
                        continue;
                    }
                };
                let Some(anchor) = window.normalized_span(hit.span.clone()) else {
                    site.record_anchor(RecoveryTraceStage::AnchorProjection);
                    continue;
                };
                let mut competing_surface = None;
                let mut standard_local_surface = None;
                let mut copula_repetition_competitor = false;
                let mut has_source_competitor = || {
                    *competing_surface.get_or_insert_with(|| {
                        CHECK_SOURCE
                            && self.component.as_deref().is_some_and(|resource| {
                                matcher
                                    .has_attested_competing_surface(resource, window.normalized())
                            })
                    })
                };
                let mut verify = |edit: Range<usize>,
                                  replacement: &str,
                                  rule,
                                  word_break: Option<WordBreak>,
                                  target| {
                    let Ok(repair) =
                        RecoveredWindow::for_rule(&window, edit.clone(), replacement, rule)
                    else {
                        diagnostics.window_rejections += 1;
                        site.record_window(RecoveryTraceStage::EditedWindow, rule, &window, edit);
                        return;
                    };
                    diagnostics.verification_attempts += 1;
                    let (matches, reused) = verification_reuse.matches(matcher, &repair);
                    if reused {
                        site.record_window(
                            RecoveryTraceStage::ReusedVerification,
                            rule,
                            &window,
                            edit,
                        );
                    }
                    verify_repair::<CHECK_SOURCE>(
                        matcher,
                        &standard,
                        &site,
                        (&repair, matches, target),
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
                        RecoveryBranch::BoundaryEdit => {
                            let text = window.normalized();
                            if plan.predicate_ending_variants
                                && anchor.start == 0
                                && predicate_variant_window_start != Some(hit.span.start)
                            {
                                predicate_variant_window_start = Some(hit.span.start);
                                let regional_ending = text
                                    .strip_suffix('유')
                                    .filter(|host| anchor.end <= host.len())
                                    .map(|host| {
                                        (
                                            host.len()..text.len(),
                                            "요",
                                            RecoveryRule::RegionalPoliteEnding,
                                        )
                                    });
                                let repeated_keys = dubeolsik::repeated_prefix_ranges(
                                    text, anchor.end,
                                )
                                .map(|edit| (edit, "", RecoveryRule::DubeolsikRepeatedEndingKeys));
                                for (edit, replacement, rule) in
                                    regional_ending.into_iter().chain(repeated_keys)
                                {
                                    if has_source_competitor() {
                                        site.record_window(
                                            RecoveryTraceStage::AttestedSourceCompetition,
                                            rule,
                                            &window,
                                            edit,
                                        );
                                    } else {
                                        verify(
                                            edit,
                                            replacement,
                                            rule,
                                            None,
                                            EditTarget::PredicateEnding,
                                        );
                                    }
                                }
                                if self.component.is_some() {
                                    let mut source_ending = None;
                                    dubeolsik::extra_ending_keys(
                                        text,
                                        anchor.end,
                                        |edit, replacement, rule| {
                                            if has_source_competitor()
                                                || *source_ending.get_or_insert_with(|| {
                                                    source_resolver.as_ref().is_some_and(
                                                        |resolver| {
                                                            surface::has_standard_source_form(
                                                                resolver, text,
                                                            )
                                                        },
                                                    )
                                                })
                                            {
                                                site.record_window(
                                                    RecoveryTraceStage::AttestedSourceCompetition,
                                                    rule,
                                                    &window,
                                                    edit,
                                                );
                                                false
                                            } else {
                                                verify(
                                                    edit,
                                                    replacement,
                                                    rule,
                                                    None,
                                                    EditTarget::PredicateEnding,
                                                );
                                                true
                                            }
                                        },
                                    );
                                }
                            }
                            if anchor.start == 0
                                && trailing_jamo_window_start != Some(hit.span.start)
                                && let Some(edit) = surface::trailing_compatibility_jamo(text)
                            {
                                trailing_jamo_window_start = Some(hit.span.start);
                                verify(edit, "", RecoveryRule::RemoveJamo, None, EditTarget::Match);
                            }
                            if standard.overlaps(&hit.span) {
                                site.record_anchor(RecoveryTraceStage::StandardOverlap);
                                continue;
                            }
                            let Some(component) = self.component.as_deref() else {
                                diagnostics.spacing_context_unavailable = true;
                                if observe_status(hit.span.start) {
                                    status = status.max(RecoverySearchStatus::MissingResource);
                                }
                                site.record_anchor(RecoveryTraceStage::MissingComponent);
                                continue;
                            };
                            let cuts_after = text[anchor.end..]
                                .char_indices()
                                .map(|(offset, _)| anchor.end + offset);
                            for cut in std::iter::once(anchor.start).chain(cuts_after) {
                                if let Some(word_break) =
                                    WordBreak::new(component, text, cut, cut == anchor.start)
                                {
                                    if has_source_competitor() {
                                        site.record_window(
                                            RecoveryTraceStage::AttestedSourceCompetition,
                                            RecoveryRule::InsertWordSpace,
                                            &window,
                                            cut..cut,
                                        );
                                        break;
                                    }
                                    verify(
                                        cut..cut,
                                        " ",
                                        RecoveryRule::InsertWordSpace,
                                        Some(word_break),
                                        EditTarget::Match,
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
                                site.record_window(
                                    RecoveryTraceStage::SeparateMarkedNominal,
                                    edit.rule,
                                    &window,
                                    start..start + edit.observed_bytes,
                                );
                                continue;
                            }
                            verify(
                                start..start + edit.observed_bytes,
                                &edit.replacement,
                                edit.rule,
                                None,
                                EditTarget::Match,
                            );
                        }
                        RecoveryBranch::WholeTransposition(replacement) => {
                            if anchor.start != 0 {
                                continue;
                            }
                            if self.component.is_none() {
                                if observe_status(hit.span.start) {
                                    status = status.max(RecoverySearchStatus::MissingResource);
                                }
                                continue;
                            }
                            let text = window.normalized();
                            let rule = RecoveryRule::DubeolsikTransposeKeys;
                            if has_source_competitor()
                                || source_resolver.as_ref().is_some_and(|resolver| {
                                    surface::has_standard_source_form(resolver, text)
                                })
                            {
                                site.record_window(
                                    RecoveryTraceStage::AttestedSourceCompetition,
                                    rule,
                                    &window,
                                    anchor.clone(),
                                );
                            } else {
                                verify(anchor.clone(), replacement, rule, None, EditTarget::Match);
                            }
                        }
                        RecoveryBranch::AspiratedEnding(standard_final) => {
                            if anchor.start != 0 {
                                continue;
                            }
                            let text = window.normalized();
                            let Some(observed_ending) = text[anchor.end..].chars().next() else {
                                continue;
                            };
                            let Some(standard_ending) =
                                aspiration::standard_ending(observed_ending)
                            else {
                                continue;
                            };
                            if self.component.is_none() {
                                if observe_status(hit.span.start) {
                                    status = status.max(RecoverySearchStatus::MissingResource);
                                }
                                continue;
                            }
                            let edit = anchor.end - standard_final.len_utf8()
                                ..anchor.end + observed_ending.len_utf8();
                            let rule = RecoveryRule::AspiratedPredicateEnding;
                            if has_source_competitor()
                                || source_resolver.as_ref().is_some_and(|resolver| {
                                    resolver.has_attested_predicate_ending_path(text)
                                        || resolver
                                            .has_attested_nominal_with_verified_particles(text)
                                        || resolver.has_explicit_copula_after_nominal(text)
                                        || resolver.has_reduced_copula_after_nominal(text)
                                })
                            {
                                site.record_window(
                                    RecoveryTraceStage::AttestedSourceCompetition,
                                    rule,
                                    &window,
                                    edit,
                                );
                                continue;
                            }
                            let mut replacement = String::new();
                            replacement.push(*standard_final);
                            replacement.push(standard_ending);
                            verify(
                                edit,
                                &replacement,
                                rule,
                                None,
                                EditTarget::AspiratedEnding {
                                    stem_end: anchor.end,
                                },
                            );
                        }
                        RecoveryBranch::ParticleTail => {
                            if standard.contains_span(&window.raw_span()) {
                                continue;
                            }
                            particles::repair_particle(
                                matcher,
                                window.normalized(),
                                &anchor,
                                &plan.particle_keys,
                                source_resolver.as_ref(),
                                |edit, replacement, rule| {
                                    if has_source_competitor() {
                                        site.record_window(
                                            RecoveryTraceStage::AttestedSourceCompetition,
                                            rule,
                                            &window,
                                            edit,
                                        );
                                    } else {
                                        verify(edit, replacement, rule, None, EditTarget::Match);
                                    }
                                },
                            );
                        }
                        RecoveryBranch::Local(branch) => {
                            branch.repairs(
                                window.normalized(),
                                &anchor,
                                |edit, replacement, rule| {
                                    let source_competitor = has_source_competitor();
                                    let copula_boundary = !source_competitor
                                        && CHECK_SOURCE
                                        && rule == RecoveryRule::CollapseRepeatedSyllable
                                        && self.component.as_deref().is_some_and(|resource| {
                                            surface::has_nominal_copula_boundary(
                                                resource,
                                                window.normalized(),
                                                edit.start + replacement.len(),
                                            )
                                        });
                                    copula_repetition_competitor |= copula_boundary;
                                    if source_competitor || copula_boundary {
                                        site.record_window(
                                            RecoveryTraceStage::AttestedSourceCompetition,
                                            rule,
                                            &window,
                                            edit,
                                        );
                                    } else if *standard_local_surface.get_or_insert_with(|| {
                                        let raw = window.normalized();
                                        CHECK_LOCAL
                                            && matcher.find_span_at(raw.as_bytes(), 0)
                                                == Some(0..raw.len())
                                    }) {
                                        site.record_window(
                                            RecoveryTraceStage::LocalStandardCompetition,
                                            rule,
                                            &window,
                                            edit,
                                        );
                                    } else {
                                        verify(edit, replacement, rule, None, EditTarget::Match);
                                    }
                                },
                            );
                        }
                    }
                }
                diagnostics.competing_surface_windows += usize::from(
                    competing_surface == Some(true)
                        || standard_local_surface == Some(true)
                        || copula_repetition_competitor,
                );
            }
        }

        if recovered.exhausted() {
            return (
                Vec::new(),
                RecoverySearchReport {
                    status,
                    diagnostics,
                },
            );
        }
        let mut matches: Vec<_> = canonical
            .into_iter()
            .map(|matched| RobustMatch {
                matched,
                recovery: None,
            })
            .chain(recovered.matches.into_values())
            .collect();
        matches.sort_unstable_by_key(|result| (result.matched.span.start, result.matched.span.end));
        (
            matches,
            RecoverySearchReport {
                status,
                diagnostics,
            },
        )
    }
}

struct RecoverySite<'a, T> {
    anchor: &'a Range<usize>,
    input: &'a str,
    trace: &'a T,
    component: Option<&'a ComponentResource>,
}

impl<T: RecoveryTrace> RecoverySite<'_, T> {
    fn supports_nominal_copula_edit<const CHECK_SOURCE: bool>(
        &self,
        matcher: &MorphMatcher,
        repair: &RecoveredWindow<'_>,
        matched: &PhraseMatch,
        edit: &Range<usize>,
    ) -> bool {
        let Some(resource) = self.component else {
            return false;
        };
        let span = &matched.span;
        // A syllable-to-syllable edit preserves the byte boundary before the copula.
        span.start == 0
            && edit.end <= span.end
            && repair.source().get(span.end..) == repair.analysis().get(span.end..)
            && matched.atoms.iter().any(|atom| {
                atom.core == *span
                    && atom.origins.iter().any(|origin| {
                        let analysis =
                            &matcher.plan().atoms[0].analyses[usize::from(origin.analysis_index)];
                        matches!(
                            analysis.coarse_pos,
                            CoarsePos::Noun | CoarsePos::Pronoun | CoarsePos::Numeral
                        )
                    })
            })
            && surface::has_nominal_copula_boundary(resource, repair.analysis(), span.end)
            && (!CHECK_SOURCE
                || !surface::has_nominal_copula_boundary(resource, repair.source(), span.end))
    }

    fn record_anchor(&self, stage: RecoveryTraceStage) {
        self.trace
            .record(|| RecoveryTraceEvent::new(self.anchor, stage));
    }

    fn record_window(
        &self,
        stage: RecoveryTraceStage,
        rule: RecoveryRule,
        window: &AnalysisWindowRef<'_>,
        edit: Range<usize>,
    ) {
        self.trace.record(|| RecoveryTraceEvent {
            rule: Some(rule),
            raw_window: Some(window.raw_span()),
            raw_edit: window.original_span(edit),
            ..RecoveryTraceEvent::new(self.anchor, stage)
        });
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum EditTarget {
    Match,
    PredicateEnding,
    AspiratedEnding { stem_end: usize },
}

fn verify_repair<const CHECK_SOURCE: bool>(
    matcher: &MorphMatcher,
    standard: &StandardSpans<'_>,
    site: &RecoverySite<'_, impl RecoveryTrace>,
    verification: (&RecoveredWindow<'_>, &[PhraseMatch], EditTarget),
    rule: RecoveryRule,
    word_break: Option<WordBreak>,
    recovered: &mut RetainedRecoveries<'_>,
) {
    if recovered.exhausted() {
        return;
    }
    let (repair, analysis_matches, target) = verification;
    let edit = repair.analysis_edit();
    let record = |stage, candidate: Option<&Range<usize>>| {
        site.trace.record(|| RecoveryTraceEvent {
            rule: Some(rule),
            raw_window: Some(repair.raw_window()),
            raw_edit: Some(repair.raw_edit()),
            raw_candidate: candidate.cloned(),
            analysis_input: Some(repair.analysis().to_owned()),
            ..RecoveryTraceEvent::new(site.anchor, stage)
        });
    };
    if analysis_matches.is_empty() {
        record(RecoveryTraceStage::QueryMatch, None);
    }
    for analysis_match in analysis_matches {
        let span = &analysis_match.span;
        let uses_edit = match (target, rule) {
            (EditTarget::AspiratedEnding { stem_end }, _) => {
                let [atom] = analysis_match.atoms.as_slice() else {
                    continue;
                };
                span.start == 0
                    && span.end == repair.analysis().len()
                    && atom.core.end == stem_end
                    && atom.origins.iter().any(|origin| {
                        matches!(
                            matcher.plan().atoms[0].analyses[usize::from(origin.analysis_index)]
                                .coarse_pos,
                            CoarsePos::Verb | CoarsePos::Adjective
                        )
                    })
            }
            (EditTarget::PredicateEnding, _) => {
                span.start == 0
                    && span.end == repair.analysis().len()
                    && analysis_match.atoms.iter().any(|atom| {
                        atom.core.end <= edit.start
                            && atom.origins.iter().any(|origin| {
                                let analysis = &matcher.plan().atoms[0].analyses
                                    [usize::from(origin.analysis_index)];
                                matches!(
                                    analysis.coarse_pos,
                                    CoarsePos::Verb | CoarsePos::Adjective
                                )
                            })
                    })
            }
            (_, RecoveryRule::InsertWordSpace) => word_break
                .is_some_and(|boundary| boundary.supports(matcher.plan(), analysis_match, &edit)),
            (_, RecoveryRule::RemoveInternalSpace | RecoveryRule::RemoveIntrusivePunctuation) => {
                span.start < edit.start && edit.end < span.end
            }
            (
                _,
                RecoveryRule::NegativeCopulaConditional
                | RecoveryRule::PredicateEndingHarmony
                | RecoveryRule::OeAdnominalVowelConfusion,
            ) => span.start <= edit.start && edit.end <= span.end,
            (
                _,
                RecoveryRule::ReplaceJamo
                | RecoveryRule::InsertJamo
                | RecoveryRule::RemoveJamo
                | RecoveryRule::DubeolsikMissingKey
                | RecoveryRule::DubeolsikDuplicateKey
                | RecoveryRule::DubeolsikExtraKey
                | RecoveryRule::DubeolsikSubstituteKey
                | RecoveryRule::DubeolsikTransposeKeys,
            ) if span.end < repair.analysis().len() => site
                .supports_nominal_copula_edit::<CHECK_SOURCE>(
                    matcher,
                    repair,
                    analysis_match,
                    &edit,
                ),
            _ => span.start == 0 && span.end == repair.analysis().len(),
        };
        if !uses_edit {
            record(RecoveryTraceStage::EditSupport, None);
            continue;
        }
        let Some(matched) = project_match(repair, analysis_match, rule) else {
            record(RecoveryTraceStage::SourceProjection, None);
            continue;
        };
        let span = &matched.span;
        if span.start > site.anchor.start || span.end < site.anchor.end {
            record(RecoveryTraceStage::AnchorCoverage, Some(span));
            continue;
        }
        if matcher.plan().atoms[0].boundary == BoundaryPolicy::Token
            && (!is_boundary_before(site.input.as_bytes(), span.start)
                || !is_boundary_after(site.input.as_bytes(), span.end))
        {
            record(RecoveryTraceStage::WordBoundary, Some(span));
            continue;
        }
        if standard.contains_span(span) {
            record(RecoveryTraceStage::StandardSpan, Some(span));
            continue;
        }
        record(RecoveryTraceStage::Verified, Some(span));
        let RetainedRecoveries { matches, workspace } = recovered;
        let result = matches.entry((span.start, span.end));
        let payload = || {
            repair.analysis().len()
                + retained_phrase_bytes(&matched)
                + retained_phrase_bytes(analysis_match)
                + size_of::<RecoveryRule>()
        };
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
                if workspace.as_deref_mut().is_some_and(|space| {
                    !space.reserve(4 * size_of::<((usize, usize), RobustMatch)>() + payload())
                }) {
                    return;
                }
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
                    && current.analysis_match == *analysis_match
                {
                    if let Err(index) = current.supporting_rules.binary_search(&rule) {
                        let capacity = current.supporting_rules.capacity();
                        if current.supporting_rules.len() == capacity
                            && workspace.as_deref_mut().is_some_and(|space| {
                                !space.reserve(capacity.max(4) * size_of::<RecoveryRule>())
                            })
                        {
                            return;
                        }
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
                    if workspace.as_deref_mut().is_some_and(|space| {
                        !space.replace(
                            retained_phrase_bytes(&previous.matched) + recovery_payload(current),
                            payload(),
                        )
                    }) {
                        return;
                    }
                    *previous = RobustMatch {
                        matched,
                        recovery: Some(evidence()),
                    };
                }
            }
        }
    }
}

fn recovery_payload(evidence: &RecoveryEvidence) -> usize {
    evidence.analysis_input.capacity()
        + retained_phrase_bytes(&evidence.analysis_match)
        + evidence.supporting_rules.capacity() * size_of::<RecoveryRule>()
}

pub(crate) fn retained_phrase_bytes(matched: &PhraseMatch) -> usize {
    matched.atoms.capacity() * size_of::<VerifiedSpan>()
        + matched
            .atoms
            .iter()
            .map(|span| retained_origin_bytes(&span.origins))
            .sum::<usize>()
}

pub(crate) fn retained_origin_bytes(origins: &Vec<kfind_query::Origin>) -> usize {
    origins.capacity() * size_of::<kfind_query::Origin>()
        + origins
            .iter()
            .map(|origin| {
                origin.rule_path.capacity() * size_of::<kfind_morph::RuleId>()
                    + origin
                        .rule_path
                        .iter()
                        .map(kfind_morph::RuleId::owned_capacity)
                        .sum::<usize>()
            })
            .sum::<usize>()
}

struct StandardSpans<'a> {
    matches: &'a [PhraseMatch],
    furthest_ends: Vec<usize>,
}

impl<'a> StandardSpans<'a> {
    fn new(matches: &'a [PhraseMatch]) -> Self {
        let mut furthest_ends = Vec::new();
        if !matches.is_sorted_by_key(|hit| hit.span.end) {
            let mut end = 0;
            furthest_ends.extend(matches.iter().map(|hit| {
                end = end.max(hit.span.end);
                end
            }));
        }
        Self {
            matches,
            furthest_ends,
        }
    }

    fn first_crossing(&self, start: usize) -> usize {
        if self.furthest_ends.is_empty() {
            self.matches.partition_point(|hit| hit.span.end <= start)
        } else {
            self.furthest_ends.partition_point(|&end| end <= start)
        }
    }

    fn overlaps(&self, span: &Range<usize>) -> bool {
        self.matches
            .get(self.first_crossing(span.start))
            .is_some_and(|hit| hit.span.start < span.end)
    }

    fn contains_span(&self, span: &Range<usize>) -> bool {
        let first = self
            .matches
            .partition_point(|hit| hit.span.start < span.start);
        self.matches[first..]
            .iter()
            .take_while(|hit| hit.span.start == span.start)
            .any(|hit| hit.span == *span)
    }

    fn token_contains(&self, input: &str, anchor: &Range<usize>) -> bool {
        let first = self.first_crossing(anchor.start);
        self.matches[first..]
            .iter()
            .take_while(|hit| hit.span.start <= anchor.start)
            .any(|hit| {
                hit.span.end >= anchor.end
                    && is_boundary_before(input.as_bytes(), hit.span.start)
                    && is_boundary_after(input.as_bytes(), hit.span.end)
            })
    }
}

fn project_match(
    repair: &RecoveredWindow<'_>,
    matched: &PhraseMatch,
    rule: RecoveryRule,
) -> Option<PhraseMatch> {
    let attach_trailing_jamo =
        rule == RecoveryRule::RemoveJamo && repair.removes_compatibility_consonant();
    if attach_trailing_jamo && matched.span.end != repair.analysis_edit().start {
        return None;
    }
    let attach_trailing_keys = matches!(
        rule,
        RecoveryRule::DubeolsikDuplicateKey
            | RecoveryRule::DubeolsikExtraKey
            | RecoveryRule::DubeolsikRepeatedEndingKeys
    ) && repair.analysis_edit() == (matched.span.end..matched.span.end)
        && repair.ends_at_raw_token_boundary();
    let project_token = |range: Range<usize>| {
        let mut raw = repair.raw_span(range.clone())?;
        if (attach_trailing_jamo || attach_trailing_keys) && range.end == matched.span.end {
            raw.end = repair.raw_edit().end;
        }
        Some(raw)
    };
    let span = project_token(matched.span.clone())?;
    if span.is_empty() {
        return None;
    }
    let atoms = matched
        .atoms
        .iter()
        .map(|atom| {
            Some(VerifiedSpan {
                core: repair.raw_span(atom.core.clone())?,
                token: project_token(atom.token.clone())?,
                origins: atom.origins.clone(),
            })
        })
        .collect::<Option<_>>()?;
    Some(PhraseMatch { span, atoms })
}
