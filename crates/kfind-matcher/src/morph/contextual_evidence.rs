use std::borrow::Borrow;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::ops::Range;

use kfind_data::{DataFinePos, FrameMarker, PredicateFrames};
use kfind_morph::{
    AdnominalRival, ConstraintUnavailable, DEFAULT_LATTICE_NODE_LIMIT, FinePos,
    LocalPrecisionDemand, LocalRelativeCandidate, LocalSyntax, LocalSyntaxEvidence,
    LocalSyntaxPath, LocalSyntaxRole, PredicatePos, SyntaxRelation, is_syntax_line_break,
};
use kfind_query::{Analysis, Lexicons, Origin, PhraseMatch, VerifiedSpan};

use super::MorphMatcher;
use crate::window::AnalysisWindowRef;
use crate::{
    AnalysisWindowError, AnalysisWindowLimits, DEFAULT_ANALYSIS_WINDOW_LIMITS, is_token_character,
};

mod adnominal;
mod clause;
mod compound;
mod partial;
mod selection;

pub use clause::ContextualClauseArgument;
pub use compound::{ContextualCompoundPredicate, ContextualPredicateEnding};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PredicateIdentity {
    pub lemma: Box<str>,
    pub pos: DataFinePos,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameSupport {
    ResourceUnavailable,
    IdentityUnresolved,
    NoRecordedPattern,
    NoObservedCase,
    Partial,
    ObservedCasesSupported,
    ObservedCasesUnrecorded,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContextualAlternative {
    pub role: LocalSyntaxRole,
    pub predicate: Option<PredicateIdentity>,
    pub supports_query_origin: Option<bool>,
    pub observed_subjects: Vec<Range<usize>>,
    pub observed_objects: Vec<Range<usize>>,
    pub relative_clauses: Vec<ContextualRelativeClause>,
    pub compound_predicates: Vec<ContextualCompoundPredicate>,
    pub clause_arguments: Vec<ContextualClauseArgument>,
    pub frame_support: FrameSupport,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContextualRelativeClause {
    pub span: Range<usize>,
    pub head: Range<usize>,
    pub extent_uncertain: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum ContextualUnavailable {
    ComponentResource,
    Window(AnalysisWindowError),
    LocalStructure(ConstraintUnavailable),
}

#[cfg(feature = "robust")]
impl ContextualUnavailable {
    pub(crate) fn search_status(self) -> crate::SearchStatus {
        use crate::SearchStatus;
        match self {
            Self::ComponentResource => SearchStatus::MissingResource,
            Self::Window(
                AnalysisWindowError::RawBytes { .. }
                | AnalysisWindowError::NormalizedScalars { .. },
            )
            | Self::LocalStructure(ConstraintUnavailable::NodeLimit { .. }) => {
                SearchStatus::VerificationLimit
            }
            _ => SearchStatus::Partial,
        }
    }
}

#[derive(Debug)]
pub struct ContextualMatch {
    pub matched: PhraseMatch,
    pub alternatives: Result<Vec<ContextualAlternative>, ContextualUnavailable>,
    pub disposition: ContextualDisposition,
    /// Source byte range of the analysis when the sentence was clipped.
    pub partial_span: Option<Range<usize>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContextualConstructionRequirement {
    AdnominalHead,
    NominalizedClause,
    ObservedObjectAttribution,
}

impl ContextualConstructionRequirement {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AdnominalHead => "adnominal-head",
            Self::NominalizedClause => "nominalized-clause",
            Self::ObservedObjectAttribution => "observed-object-attribution",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContextualConstructionSupport {
    AdnominalHead,
    DeterminerHead,
    LexicalAdverb,
    NominativePredicate,
    AccusativePredicate,
    FrameAccusativePredicate,
}

impl ContextualConstructionSupport {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AdnominalHead => "adnominal-head",
            Self::DeterminerHead => "determiner-head",
            Self::LexicalAdverb => "lexical-adverb",
            Self::NominativePredicate => "nominative-predicate",
            Self::AccusativePredicate => "accusative-predicate",
            Self::FrameAccusativePredicate => "frame-accusative-predicate",
        }
    }
}

/// Source coordinates and the local structure used by a precision decision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContextualConstructionEvidence {
    pub requirement: ContextualConstructionRequirement,
    pub support: ContextualConstructionSupport,
    pub anchor: Range<usize>,
    pub analyzed: Range<usize>,
}

#[derive(Debug)]
pub struct ContextualConstructionMatch {
    pub hit: ContextualMatch,
    pub construction: Option<ContextualConstructionEvidence>,
}

#[derive(Debug)]
pub struct ContextualSummary {
    pub matched: PhraseMatch,
    pub disposition: ContextualDisposition,
    pub unavailable: Option<ContextualUnavailable>,
    /// Source byte range of the analysis when the sentence was clipped.
    pub partial_span: Option<Range<usize>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContextualDisposition {
    Retain,
    CompetingFrameBetterSupported,
    CompetingArgumentAttribution,
    CompetingNominalAttribution,
    CompetingStructure,
}

#[derive(Debug)]
pub struct ContextualQueryError;

impl std::fmt::Display for ContextualQueryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("contextual evidence requires a single query atom")
    }
}

impl std::error::Error for ContextualQueryError {}

struct ContextualSentence<'a, 'b> {
    window: AnalysisWindowRef<'a>,
    syntax: LocalSyntax<'b>,
    relative: OnceCell<Vec<LocalRelativeCandidate>>,
    repeated_decisions: Option<Vec<CachedDecision>>,
    partial: bool,
    right_boundary_observed: bool,
}

struct CachedDecision {
    target: Range<usize>,
    origins: Vec<Origin>,
    disposition: ContextualDisposition,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ContextualOutput {
    Evidence,
    #[cfg(feature = "robust")]
    Projection,
    Summary,
    Matches,
}

impl ContextualOutput {
    fn includes_construction(self) -> bool {
        match self {
            Self::Evidence => true,
            #[cfg(feature = "robust")]
            Self::Projection => true,
            Self::Summary | Self::Matches => false,
        }
    }
}

impl MorphMatcher {
    /// Annotates the actual Smart returns with local analysis of their source.
    pub fn find_all_with_contextual_evidence(
        &self,
        text: &str,
        resolver: Option<&kfind_morph::ConstraintResolver>,
        frames: Option<&PredicateFrames>,
    ) -> Result<Vec<ContextualMatch>, ContextualQueryError> {
        self.contextual_details(
            text,
            resolver,
            frames,
            ContextualOutput::Evidence,
            |hit, _| hit,
        )
    }

    #[cfg(feature = "robust")]
    pub(crate) fn contextual_candidate_verifier<'a>(
        &'a self,
        text: &'a str,
        resolver: Option<&'a kfind_morph::ConstraintResolver>,
        frames: Option<&'a PredicateFrames>,
    ) -> Result<impl FnMut(&VerifiedSpan) -> (bool, crate::SearchStatus) + 'a, ContextualQueryError>
    {
        let mut verify =
            self.contextual_verifier(text, resolver, frames, ContextualOutput::Matches)?;
        Ok(move |candidate: &VerifiedSpan| {
            let decision = verify(candidate, true);
            let status = observation_status(&decision);
            (
                !decision.is_ok_and(|observation| observation.1 != ContextualDisposition::Retain),
                status,
            )
        })
    }

    #[cfg(feature = "robust")]
    pub(crate) fn contextual_candidate_observer<'a>(
        &'a self,
        text: &'a str,
        resolver: Option<&'a kfind_morph::ConstraintResolver>,
        frames: Option<&'a PredicateFrames>,
    ) -> Result<
        impl FnMut(&VerifiedSpan) -> crate::robust::PrecisionObservation + 'a,
        ContextualQueryError,
    > {
        let mut observe =
            self.contextual_verifier(text, resolver, frames, ContextualOutput::Projection)?;
        Ok(move |candidate: &VerifiedSpan| {
            let observation = observe(candidate, true);
            let status = observation_status(&observation);
            crate::robust::PrecisionObservation::project(
                unpack_observation(observation).alternatives,
                status,
                Some,
            )
        })
    }

    /// Returns detailed evidence together with the witness of a structural decision.
    pub fn find_all_with_contextual_construction(
        &self,
        text: &str,
        resolver: Option<&kfind_morph::ConstraintResolver>,
        frames: Option<&PredicateFrames>,
    ) -> Result<Vec<ContextualConstructionMatch>, ContextualQueryError> {
        self.contextual_details(
            text,
            resolver,
            frames,
            ContextualOutput::Evidence,
            |hit, construction| ContextualConstructionMatch { hit, construction },
        )
    }

    #[cfg(feature = "robust")]
    pub(crate) fn contextual_recovery(
        &self,
        text: &str,
        resolver: Option<&kfind_morph::ConstraintResolver>,
        frames: Option<&PredicateFrames>,
    ) -> Result<Vec<ContextualConstructionMatch>, ContextualQueryError> {
        self.contextual_details(
            text,
            resolver,
            frames,
            ContextualOutput::Projection,
            |hit, construction| ContextualConstructionMatch { hit, construction },
        )
    }

    fn contextual_details<T>(
        &self,
        text: &str,
        resolver: Option<&kfind_morph::ConstraintResolver>,
        frames: Option<&PredicateFrames>,
        output: ContextualOutput,
        mut project: impl FnMut(ContextualMatch, Option<ContextualConstructionEvidence>) -> T,
    ) -> Result<Vec<T>, ContextualQueryError> {
        self.contextual_search(
            text,
            resolver,
            frames,
            output,
            || self.find_all_with_meta(text.as_bytes()),
            |matched, observation| {
                let DetailedObservation {
                    alternatives,
                    disposition,
                    partial_span,
                    construction,
                } = unpack_observation(observation);
                Some(project(
                    ContextualMatch {
                        matched,
                        alternatives,
                        disposition,
                        partial_span,
                    },
                    construction,
                ))
            },
        )
    }

    pub fn find_all_with_contextual_summary(
        &self,
        text: &str,
        resolver: Option<&kfind_morph::ConstraintResolver>,
        frames: Option<&PredicateFrames>,
    ) -> Result<Vec<ContextualSummary>, ContextualQueryError> {
        self.contextual_search(
            text,
            resolver,
            frames,
            ContextualOutput::Summary,
            || self.find_all_with_meta(text.as_bytes()),
            |matched, observation| {
                let DetailedObservation {
                    alternatives,
                    disposition,
                    partial_span,
                    ..
                } = unpack_observation(observation);
                Some(ContextualSummary {
                    matched,
                    disposition,
                    unavailable: alternatives.err(),
                    partial_span,
                })
            },
        )
    }

    pub fn find_all_with_contextual_precision(
        &self,
        text: &str,
        resolver: Option<&kfind_morph::ConstraintResolver>,
        frames: &PredicateFrames,
    ) -> Result<Vec<PhraseMatch>, ContextualQueryError> {
        self.contextual_precision(text, resolver, Some(frames))
    }

    pub fn find_all_with_syntax_precision(
        &self,
        text: &str,
        resolver: Option<&kfind_morph::ConstraintResolver>,
    ) -> Result<Vec<PhraseMatch>, ContextualQueryError> {
        self.contextual_precision(text, resolver, None)
    }

    fn contextual_precision(
        &self,
        text: &str,
        resolver: Option<&kfind_morph::ConstraintResolver>,
        frames: Option<&PredicateFrames>,
    ) -> Result<Vec<PhraseMatch>, ContextualQueryError> {
        self.contextual_search(
            text,
            resolver,
            frames,
            ContextualOutput::Matches,
            || self.find_all_with_meta(text.as_bytes()),
            |matched, observation| {
                let disposition =
                    observation.map_or(ContextualDisposition::Retain, |value| value.1);
                (disposition == ContextualDisposition::Retain).then_some(matched)
            },
        )
    }

    #[cfg(feature = "robust")]
    pub(crate) fn contextual_precision_with_status(
        &self,
        text: &str,
        resolver: Option<&kfind_morph::ConstraintResolver>,
        frames: Option<&PredicateFrames>,
        candidates: Option<Vec<PhraseMatch>>,
        details: Option<&mut crate::robust::PrecisionObservations>,
        observe_status: &impl Fn(usize) -> bool,
    ) -> Result<(Vec<PhraseMatch>, crate::robust::RecoverySearchStatus), ContextualQueryError> {
        use crate::robust::RecoverySearchStatus;
        let mut status = RecoverySearchStatus::Complete;
        let matches: Vec<_> = self.contextual_search(
            text,
            resolver,
            frames,
            ContextualOutput::Matches,
            || candidates.unwrap_or_else(|| self.find_all_with_meta(text.as_bytes())),
            |matched, observation| {
                if observe_status(matched.span.start) {
                    status = status.max(observation_status(&observation));
                }
                let disposition =
                    observation.map_or(ContextualDisposition::Retain, |value| value.1);
                (disposition == ContextualDisposition::Retain).then_some(matched)
            },
        )?;
        if let Some(details) = details {
            *details = self.contextual_search(
                text,
                resolver,
                frames,
                ContextualOutput::Projection,
                || &matches,
                |matched: &PhraseMatch, observation| {
                    let observed = observation_status(&observation);
                    let evidence = unpack_observation(observation);
                    Some((
                        (matched.span.start, matched.span.end),
                        crate::robust::PrecisionObservation::project(
                            evidence.alternatives,
                            observed,
                            Some,
                        ),
                    ))
                },
            )?;
        }
        Ok((matches, status))
    }

    #[cfg(feature = "robust")]
    pub(crate) fn visit_contextual_precision(
        &self,
        text: &str,
        resolver: Option<&kfind_morph::ConstraintResolver>,
        frames: Option<&PredicateFrames>,
        details: bool,
        observe_status: impl Fn(&VerifiedSpan) -> bool,
        mut emit: impl FnMut(PhraseMatch, Option<crate::robust::PrecisionObservation>) -> bool,
    ) -> Result<(bool, crate::SearchStatus), ContextualQueryError> {
        let mut verify =
            self.contextual_verifier(text, resolver, frames, ContextualOutput::Matches)?;
        let mut observe = details
            .then(|| self.contextual_verifier(text, resolver, frames, ContextualOutput::Projection))
            .transpose()?;
        let mut complete = true;
        let mut status = crate::SearchStatus::Complete;
        self.visit_matches(
            text.as_bytes(),
            super::MatchMetadata::Provenance,
            &crate::SearchDiagnostics::default(),
            |matched, _| {
                let atom = &matched.atoms[0];
                let full_token = matched.span == atom.token;
                let decision = verify(atom, full_token);
                if observe_status(atom) {
                    status = status.max(observation_status(&decision));
                }
                if complete
                    && !decision
                        .is_ok_and(|observation| observation.1 != ContextualDisposition::Retain)
                {
                    let evidence = observe.as_mut().map(|observe| {
                        let observation = observe(atom, full_token);
                        let status = observation_status(&observation);
                        crate::robust::PrecisionObservation::project(
                            unpack_observation(observation).alternatives,
                            status,
                            Some,
                        )
                    });
                    complete = emit(matched, evidence);
                }
                // The verification status covers the region, even if the
                // consumer has stopped taking results from it.
                true
            },
        );
        Ok((complete, status))
    }

    fn contextual_search<
        M: Borrow<PhraseMatch>,
        I: IntoIterator<Item = M>,
        T: FromIterator<U>,
        U,
    >(
        &self,
        text: &str,
        resolver: Option<&kfind_morph::ConstraintResolver>,
        frames: Option<&PredicateFrames>,
        output: ContextualOutput,
        candidates: impl FnOnce() -> I,
        mut project: impl FnMut(M, Observation) -> Option<U>,
    ) -> Result<T, ContextualQueryError> {
        let mut verify = self.contextual_verifier(text, resolver, frames, output)?;
        Ok(candidates()
            .into_iter()
            .filter_map(|candidate| {
                let matched = candidate.borrow();
                let atom = &matched.atoms[0];
                let observation = verify(atom, matched.span == atom.token);
                project(candidate, observation)
            })
            .collect())
    }

    fn contextual_verifier<'a>(
        &'a self,
        text: &'a str,
        resolver: Option<&'a kfind_morph::ConstraintResolver>,
        frames: Option<&'a PredicateFrames>,
        output: ContextualOutput,
    ) -> Result<impl FnMut(&VerifiedSpan, bool) -> Observation + 'a, ContextualQueryError> {
        if self.plan.atoms.len() != 1 || self.plan.graph.is_some() {
            return Err(ContextualQueryError);
        }
        let mut cached: Option<(Range<usize>, Result<ContextualSentence<'_, '_>, _>)> = None;
        let mut structural_exclusions = HashMap::new();
        let query_analyses = &self.plan.atoms[0].analyses;
        let full_observation = output.includes_construction();
        let matches_only = output == ContextualOutput::Matches;
        let is_predicate =
            |analysis: &Analysis| matches!(analysis.fine_pos, FinePos::Verb | FinePos::Adjective);
        let check_predicate_origin = matches_only && !query_analyses.iter().all(is_predicate);
        Ok(move |matched: &VerifiedSpan, full_token| {
            let origins = &matched.origins;
            let demand = LocalPrecisionDemand {
                nominalization: !origins.is_empty()
                    && origins.iter().all(Origin::ends_with_nominalizer),
                adnominal_head: (full_token
                    && !origins.is_empty()
                    && origins.iter().all(|origin| {
                        origin
                            .rule_path
                            .last()
                            .is_some_and(|rule| Lexicons::is_adnominal_ending_rule(rule.as_str()))
                    }))
                .then(|| {
                    if origins.iter().all(|origin| {
                        origin
                            .rule_path
                            .last()
                            .is_some_and(|rule| rule.as_str() == "ending.future-adnominal")
                    }) {
                        AdnominalRival::NominalOrAdverb
                    } else {
                        AdnominalRival::Nominal
                    }
                }),
                object_frame: frames.is_some(),
            };
            if matches_only
                && !demand.nominalization
                && demand.adnominal_head.is_none()
                && (frames.is_none()
                    || check_predicate_origin
                        && !origins.iter().any(|origin| {
                            query_analyses
                                .get(usize::from(origin.analysis_index))
                                .is_some_and(is_predicate)
                        }))
            {
                return Ok((Vec::new(), ContextualDisposition::Retain, None, None));
            }
            resolver
                .ok_or(ContextualUnavailable::ComponentResource)
                .and_then(|resolver| {
                    let target = matched.core.clone();
                    let sentence = match &mut cached {
                        Some((span, observation))
                            if span.start <= target.start
                                && target.end <= span.end
                                && observation.as_ref().is_ok_and(|analysis| !analysis.partial) =>
                        {
                            observation
                        }
                        cache => {
                            let limits = DEFAULT_ANALYSIS_WINDOW_LIMITS;
                            let span = sentence_span(text, target.clone(), limits);
                            // Only complete sentences with the same text and origins can reuse an exclusion.
                            if matches_only
                                && (demand.nominalization || demand.adnominal_head.is_some())
                                && !structural_exclusions.is_empty()
                                && let Ok(span) = &span
                                && let Some((cached_origins, disposition)) = structural_exclusions
                                    .get(&(
                                        &text[span.clone()],
                                        target.start - span.start..target.end - span.start,
                                    ))
                                && cached_origins == origins
                            {
                                return Ok((Vec::new(), *disposition, None, None));
                            }
                            let (span, observation) = match (&span, cache.take()) {
                                (Ok(span), Some((previous, Ok(mut sentence))))
                                    if !sentence.partial
                                        && text[previous.clone()] == text[span.clone()] =>
                                {
                                    sentence.window.relocate_identical_span(span.clone());
                                    if !full_observation {
                                        sentence.repeated_decisions.get_or_insert_with(Vec::new);
                                    }
                                    (span.clone(), Ok(sentence))
                                }
                                _ => {
                                    let (window, partial) = match span
                                        .and_then(|span| normalize_window(text, span, limits))
                                    {
                                        Ok(window) => (window, false),
                                        Err(
                                            AnalysisWindowError::RawBytes { .. }
                                            | AnalysisWindowError::NormalizedScalars { .. },
                                        ) if !matches_only
                                            || demand.adnominal_head.is_some()
                                                && partial::can_reach_right_boundary(
                                                    text, &target, limits,
                                                ) =>
                                        {
                                            (
                                                partial::window(text, target.clone(), limits)
                                                    .map_err(ContextualUnavailable::Window)?,
                                                true,
                                            )
                                        }
                                        Err(error) => {
                                            return Err(ContextualUnavailable::Window(error));
                                        }
                                    };
                                    let span = window.raw_span();
                                    let right_boundary_observed = !partial
                                        || text[span.end..]
                                            .chars()
                                            .next()
                                            .is_none_or(hard_sentence_break);
                                    if matches_only && !right_boundary_observed {
                                        return Ok((
                                            Vec::new(),
                                            ContextualDisposition::Retain,
                                            None,
                                            None,
                                        ));
                                    }
                                    let syntax = if matches_only {
                                        let core = window.normalized_span(target).ok_or(
                                            ContextualUnavailable::Window(
                                                AnalysisWindowError::InvalidTarget,
                                            ),
                                        )?;
                                        let Some(syntax) = resolver
                                            .local_syntax_for_precision(
                                                window.normalized(),
                                                core,
                                                if partial {
                                                    LocalPrecisionDemand {
                                                        adnominal_head: demand.adnominal_head,
                                                        ..LocalPrecisionDemand::default()
                                                    }
                                                } else {
                                                    demand
                                                },
                                                DEFAULT_LATTICE_NODE_LIMIT,
                                                is_token_character,
                                            )
                                            .map_err(ContextualUnavailable::LocalStructure)?
                                        else {
                                            return Ok((
                                                Vec::new(),
                                                ContextualDisposition::Retain,
                                                None,
                                                None,
                                            ));
                                        };
                                        Ok(syntax)
                                    } else {
                                        resolver
                                            .local_syntax(
                                                window.normalized(),
                                                0..window.normalized().len(),
                                                DEFAULT_LATTICE_NODE_LIMIT,
                                                is_token_character,
                                            )
                                            .map_err(ContextualUnavailable::LocalStructure)
                                    };
                                    let observation = syntax.map(|syntax| ContextualSentence {
                                        window,
                                        syntax,
                                        relative: OnceCell::new(),
                                        repeated_decisions: None,
                                        partial,
                                        right_boundary_observed,
                                    });
                                    (span, observation)
                                }
                            };
                            &mut cache.insert((span, observation)).1
                        }
                    }
                    .as_mut()
                    .map_err(|error| *error)?;
                    if sentence.syntax.is_case_projection()
                        && (demand.nominalization
                            || demand.adnominal_head.is_some()
                                && sentence.right_boundary_observed
                                && sentence
                                    .window
                                    .normalized_span(matched.token.clone())
                                    .is_some_and(|token| {
                                        sentence.syntax.can_test_adnominal_head(token.end)
                                    }))
                        && let Some(syntax) = resolver
                            .complete_case_projection(
                                sentence.window.normalized(),
                                DEFAULT_LATTICE_NODE_LIMIT,
                                &sentence.syntax,
                            )
                            .map_err(ContextualUnavailable::LocalStructure)?
                    {
                        sentence.syntax = syntax;
                    }
                    let normalized = sentence
                        .window
                        .normalized_span(matched.core.clone())
                        .ok_or(ContextualUnavailable::Window(
                            AnalysisWindowError::InvalidTarget,
                        ))?;
                    let previous = sentence.repeated_decisions.as_ref().and_then(|cache| {
                        cache
                            .iter()
                            .position(|decision| decision.target == normalized)
                    });
                    if let Some(decision) = previous
                        .and_then(|index| sentence.repeated_decisions.as_ref()?.get(index))
                        .filter(|decision| decision.origins == matched.origins)
                    {
                        return Ok((Vec::new(), decision.disposition, None, None));
                    }
                    let (mut alternatives, mut disposition, mut construction) =
                        collect_alternatives(
                            sentence,
                            matched,
                            &normalized,
                            query_analyses,
                            frames,
                            output,
                            demand,
                        );
                    if matches_only
                        && disposition != ContextualDisposition::Retain
                        && let Some(syntax) = resolver
                            .complete_case_projection(
                                sentence.window.normalized(),
                                DEFAULT_LATTICE_NODE_LIMIT,
                                &sentence.syntax,
                            )
                            .map_err(ContextualUnavailable::LocalStructure)?
                    {
                        sentence.syntax = syntax;
                        (alternatives, disposition, construction) = collect_alternatives(
                            sentence,
                            matched,
                            &normalized,
                            query_analyses,
                            frames,
                            output,
                            demand,
                        );
                    }
                    if let Some(cache) = &mut sentence.repeated_decisions {
                        let decision = CachedDecision {
                            target: normalized,
                            origins: matched.origins.clone(),
                            disposition,
                        };
                        if let Some(index) = previous {
                            cache[index] = decision;
                        } else {
                            cache.push(decision);
                        }
                    }
                    if matches_only
                        && !sentence.partial
                        && matches!(
                            disposition,
                            ContextualDisposition::CompetingNominalAttribution
                                | ContextualDisposition::CompetingStructure
                        )
                    {
                        let span = sentence.window.raw_span();
                        let core = &matched.core;
                        let key = (
                            &text[span.clone()],
                            core.start - span.start..core.end - span.start,
                        );
                        structural_exclusions.insert(key, (matched.origins.clone(), disposition));
                    }
                    let partial_span = sentence.partial.then(|| sentence.window.raw_span());
                    Ok((alternatives, disposition, partial_span, construction))
                })
        })
    }
}

type Observation = Result<
    (
        Vec<ContextualAlternative>,
        ContextualDisposition,
        Option<Range<usize>>,
        Option<ContextualConstructionEvidence>,
    ),
    ContextualUnavailable,
>;

#[cfg(feature = "robust")]
fn observation_status(observation: &Observation) -> crate::SearchStatus {
    match observation {
        Err(reason) => reason.search_status(),
        Ok((_, _, Some(_), _)) => crate::SearchStatus::Partial,
        _ => crate::SearchStatus::Complete,
    }
}

struct DetailedObservation {
    alternatives: Result<Vec<ContextualAlternative>, ContextualUnavailable>,
    disposition: ContextualDisposition,
    partial_span: Option<Range<usize>>,
    construction: Option<ContextualConstructionEvidence>,
}

fn unpack_observation(observation: Observation) -> DetailedObservation {
    match observation {
        Ok((alternatives, disposition, partial_span, construction)) => DetailedObservation {
            alternatives: Ok(alternatives),
            disposition,
            partial_span,
            construction,
        },
        Err(error) => DetailedObservation {
            alternatives: Err(error),
            disposition: ContextualDisposition::Retain,
            partial_span: None,
            construction: None,
        },
    }
}

fn normalize_window(
    text: &str,
    span: Range<usize>,
    limits: AnalysisWindowLimits,
) -> Result<AnalysisWindowRef<'_>, AnalysisWindowError> {
    let window = AnalysisWindowRef::from_raw(
        span.clone(),
        &text[span.clone()],
        limits.max_normalized_scalars,
    )?;
    if window.normalized().len() > limits.max_raw_bytes {
        return Err(AnalysisWindowError::RawBytes {
            minimum: span.len(),
            limit: limits.max_raw_bytes,
        });
    }
    Ok(window)
}

fn hard_sentence_break(ch: char) -> bool {
    is_syntax_line_break(ch) || matches!(ch, '.' | '!' | '?' | '。' | '！' | '？')
}

fn sentence_span(
    text: &str,
    target: Range<usize>,
    limits: AnalysisWindowLimits,
) -> Result<Range<usize>, AnalysisWindowError> {
    let left = &text[..target.start];
    let right = &text[target.end..];
    let mut start = target.start;
    let mut end = target.end;
    let mut maximum = limits.max_raw_bytes;
    let mut check_extent = |start: usize, end: usize| {
        if end - start <= maximum {
            return Ok(());
        }
        if maximum == limits.max_raw_bytes {
            let examined = &text[start..end];
            let mut previous = None;
            if examined.chars().any(|current| {
                let lead = previous.replace(current);
                matches!(lead, Some('\u{1100}'..='\u{1112}'))
                    && matches!(current, '\u{1161}'..='\u{1175}')
            }) {
                maximum = limits.raw_sentence_bytes();
            }
        }
        if end - start > maximum {
            return Err(AnalysisWindowError::RawBytes {
                minimum: end - start,
                limit: limits.max_raw_bytes,
            });
        }
        Ok(())
    };
    check_extent(start, end)?;
    for (at, ch) in left.char_indices().rev() {
        if hard_sentence_break(ch)
            && (is_syntax_line_break(ch)
                || !clause::starts_direct_quotation_tail(&left[at + ch.len_utf8()..]))
        {
            break;
        }
        start = at;
        check_extent(start, end)?;
    }
    for ch in right.chars() {
        if hard_sentence_break(ch) {
            break;
        }
        end += ch.len_utf8();
        check_extent(start, end)?;
    }
    Ok(start..end)
}

fn collect_alternatives(
    sentence: &ContextualSentence<'_, '_>,
    matched: &VerifiedSpan,
    normalized: &Range<usize>,
    query_analyses: &[Analysis],
    frames: Option<&PredicateFrames>,
    output: ContextualOutput,
    demand: LocalPrecisionDemand,
) -> (
    Vec<ContextualAlternative>,
    ContextualDisposition,
    Option<ContextualConstructionEvidence>,
) {
    let ContextualSentence {
        window,
        syntax,
        relative,
        ..
    } = sentence;
    let full_observation = output.includes_construction();
    let full_evidence = output == ContextualOutput::Evidence;
    let structural = selection::structural_preference(sentence, matched, normalized, demand);
    let construction = if full_observation {
        structural.as_ref().and_then(|proof| {
            Some(ContextualConstructionEvidence {
                requirement: proof.requirement,
                support: proof.support,
                anchor: window.original_span(syntax.paths[proof.anchor].token.clone())?,
                analyzed: window.raw_span(),
            })
        })
    } else {
        None
    };
    let structural = structural.map(|proof| proof.disposition);
    let covers_target = |path: &LocalSyntaxPath<'_>| {
        path.token.start <= normalized.start && normalized.end <= path.token.end
    };
    if !full_observation
        && (frames.is_none()
            || structural.is_some()
            || sentence.partial
            || !syntax.relations.iter().any(|edge| {
                edge.relation == SyntaxRelation::AccusativePredicate
                    && edge.evidence == LocalSyntaxEvidence::MorphologySupported
                    && syntax.paths[edge.right].role == LocalSyntaxRole::Final
                    && covers_target(&syntax.paths[edge.right])
            }))
    {
        return (
            Vec::new(),
            structural.unwrap_or(ContextualDisposition::Retain),
            None,
        );
    }
    let mut alternatives = Vec::new();
    let mut nonfinal_path_at_target = false;
    let clause_markers = OnceCell::new();
    let origin_analyses = || {
        matched
            .origins
            .iter()
            .filter_map(|origin| query_analyses.get(usize::from(origin.analysis_index)))
    };
    let supports_query_origin = |predicate: &PredicateIdentity| {
        origin_analyses().any(|analysis| {
            analysis.lemma == predicate.lemma
                && matches!(
                    (analysis.fine_pos, predicate.pos),
                    (FinePos::Verb, DataFinePos::Vv)
                        | (FinePos::Adjective, DataFinePos::Va)
                        | (
                            FinePos::AuxiliaryVerb | FinePos::AuxiliaryAdjective,
                            DataFinePos::Vx
                        )
                )
        })
    };
    for (index, path) in syntax.paths.iter().enumerate() {
        if !covers_target(path) {
            continue;
        }
        if !full_observation && path.role != LocalSyntaxRole::Final {
            nonfinal_path_at_target = true;
            continue;
        }
        let predicate = path
            .aligned_auxiliary_stem(window.normalized())
            .and_then(|stem| {
                origin_analyses().find(|analysis| {
                    matches!(
                        analysis.fine_pos,
                        FinePos::AuxiliaryVerb | FinePos::AuxiliaryAdjective
                    ) && analysis.lemma.strip_suffix('다') == Some(stem)
                })
            })
            .map(|analysis| PredicateIdentity {
                lemma: analysis.lemma.clone(),
                pos: DataFinePos::Vx,
            })
            .or_else(|| predicate_identity(path, window.normalized(), frames));
        let mut observed_subjects = Vec::new();
        let mut observed_objects = Vec::new();
        let mut subject_edges = Vec::new();
        let mut object_edges = Vec::new();
        for edge in syntax.relations.iter().filter(|edge| {
            edge.right == index && edge.evidence == LocalSyntaxEvidence::MorphologySupported
        }) {
            let slots = match edge.relation {
                SyntaxRelation::NominativePredicate => {
                    subject_edges.push(edge);
                    &mut observed_subjects
                }
                SyntaxRelation::AccusativePredicate => {
                    object_edges.push(edge);
                    &mut observed_objects
                }
                _ => continue,
            };
            if let Some(span) = window.original_span(syntax.paths[edge.left].token.clone())
                && !slots.contains(&span)
            {
                slots.push(span);
            }
        }
        let compatible = subject_edges.is_empty()
            || object_edges.is_empty()
            || subject_edges.iter().any(|subject| {
                object_edges
                    .iter()
                    .any(|object| syntax.relations_compatible(&[subject, object]))
            });
        let has_subject = !observed_subjects.is_empty();
        let has_object = !observed_objects.is_empty();
        let supports_frame = |predicate: Option<&PredicateIdentity>| {
            if compatible {
                frame_support(frames, predicate, has_subject, has_object)
            } else {
                FrameSupport::Partial
            }
        };
        let compound_predicates = if full_evidence && path.role == LocalSyntaxRole::Connective {
            compound::observations(sentence, index)
        } else {
            Vec::new()
        };
        let markers = if full_evidence
            && matches!(
                path.role,
                LocalSyntaxRole::Final | LocalSyntaxRole::Connective | LocalSyntaxRole::Adnominal
            ) {
            Some(
                clause_markers
                    .get_or_init(|| clause::preceding_markers(sentence, path.token.start)),
            )
        } else {
            None
        };
        let clause_arguments = |predicate: Option<&PredicateIdentity>| {
            markers.map_or_else(Vec::new, |markers| {
                clause::arguments(markers, predicate, frames)
            })
        };
        let alternative = ContextualAlternative {
            role: path.role,
            frame_support: supports_frame(predicate.as_ref()),
            supports_query_origin: predicate.as_ref().map(supports_query_origin),
            clause_arguments: clause_arguments(predicate.as_ref()),
            predicate,
            compound_predicates,
            observed_subjects,
            observed_objects,
            relative_clauses: if full_evidence
                && matches!(
                    path.role,
                    LocalSyntaxRole::Adnominal | LocalSyntaxRole::Auxiliary
                ) {
                let mut clauses = relative
                    .get_or_init(|| syntax.relative_constituents())
                    .iter()
                    .filter(|candidate| candidate.clause.predicate == index)
                    .filter_map(|candidate| {
                        Some(ContextualRelativeClause {
                            span: window.original_span(candidate.clause.span.clone())?,
                            head: window
                                .original_span(syntax.paths[candidate.clause.head].token.clone())?,
                            extent_uncertain: sentence.partial || candidate.extent_uncertain,
                        })
                    })
                    .collect::<Vec<_>>();
                clauses.sort_unstable_by_key(|clause| {
                    (
                        clause.span.start,
                        clause.span.end,
                        clause.head.start,
                        clause.head.end,
                        clause.extent_uncertain,
                    )
                });
                clauses.dedup();
                clauses
            } else {
                Vec::new()
            },
        };
        let first = alternatives.len();
        let mut add_identity = |predicate: PredicateIdentity| {
            if alternative.predicate.as_ref() == Some(&predicate) {
                return;
            }
            let supported = ContextualAlternative {
                frame_support: supports_frame(Some(&predicate)),
                supports_query_origin: Some(supports_query_origin(&predicate)),
                clause_arguments: clause_arguments(Some(&predicate)),
                predicate: Some(predicate),
                ..alternative.clone()
            };
            if !alternatives.contains(&supported) {
                alternatives.push(supported);
            }
        };
        if full_observation && let Some(frames) = frames {
            for (stem, pos) in path.fused_adnominal_stems(window.normalized()) {
                let Some(pos) = frame_predicate_pos(pos) else {
                    continue;
                };
                let lemma = format!("{stem}다").into_boxed_str();
                if !frames.lookup(&lemma, pos).is_empty() {
                    add_identity(PredicateIdentity { lemma, pos });
                }
            }
        }
        if let Some((unaligned, predicate_pos, origins)) =
            path.past_vowel_analysis(window.normalized())
            && let Some(pos) = frame_predicate_pos(predicate_pos)
        {
            let regular = frames.zip(unaligned).and_then(|(frames, surface)| {
                let lemma = format!("{surface}다").into_boxed_str();
                if frames.lookup(&lemma, pos).is_empty() {
                    return None;
                }
                let entry = kfind_morph::PredicateEntry::new(
                    lemma.as_ref(),
                    predicate_pos,
                    kfind_morph::LexicalAlternation::Regular,
                );
                kfind_morph::has_vowel_connective_surface(&entry, &surface).then_some(lemma)
            });
            for lemma in origins
                .iter()
                .filter(|origin| origin.pos == predicate_pos)
                .map(|origin| origin.lemma.clone())
                .chain(regular)
            {
                add_identity(PredicateIdentity { lemma, pos });
            }
        }
        if !alternatives.contains(&alternative) {
            alternatives.insert(first, alternative);
        }
    }
    let frame_decision = if structural.is_some() || sentence.partial {
        None
    } else if let Some(object) =
        selection::object_attribution_supports_rival(sentence, normalized, &alternatives, frames)
    {
        Some((ContextualDisposition::CompetingArgumentAttribution, object))
    } else if frames.is_some()
        && !nonfinal_path_at_target
        && syntax.unresolved_tokens.is_empty()
        && !syntax.paths.iter().any(|path| {
            !path.token.contains(&normalized.start)
                && !path.is_nominal_modifier()
                && matches!(
                    path.role,
                    LocalSyntaxRole::Final
                        | LocalSyntaxRole::Connective
                        | LocalSyntaxRole::Adnominal
                        | LocalSyntaxRole::Auxiliary
                        | LocalSyntaxRole::UnresolvedPredicate
                )
        })
    {
        frame_preference(&alternatives)
            .map(|object| (ContextualDisposition::CompetingFrameBetterSupported, object))
    } else {
        None
    };
    let (disposition, construction) = if let Some((disposition, object)) = frame_decision {
        (
            disposition,
            full_observation.then(|| ContextualConstructionEvidence {
                requirement: ContextualConstructionRequirement::ObservedObjectAttribution,
                support: ContextualConstructionSupport::FrameAccusativePredicate,
                anchor: object.clone(),
                analyzed: window.raw_span(),
            }),
        )
    } else {
        (
            structural.unwrap_or(ContextualDisposition::Retain),
            construction,
        )
    };
    (alternatives, disposition, construction)
}

fn frame_preference(alternatives: &[ContextualAlternative]) -> Option<&Range<usize>> {
    let anchor = alternatives.first()?;
    let [object] = anchor.observed_objects.as_slice() else {
        return None;
    };
    if anchor.role != LocalSyntaxRole::Final
        || alternatives.iter().any(|alternative| {
            alternative.role != anchor.role
                || alternative.observed_subjects != anchor.observed_subjects
                || alternative.observed_objects != anchor.observed_objects
                || alternative.supports_query_origin.is_none()
        })
    {
        return None;
    }
    let mut query_seen = false;
    let mut supported_rival = false;
    for alternative in alternatives {
        match (alternative.supports_query_origin, alternative.frame_support) {
            (Some(true), FrameSupport::ObservedCasesUnrecorded) => query_seen = true,
            (Some(true), _) => return None,
            (Some(false), FrameSupport::ObservedCasesSupported) => supported_rival = true,
            _ => {}
        }
    }
    (query_seen && supported_rival).then_some(object)
}
fn predicate_identity(
    path: &LocalSyntaxPath<'_>,
    text: &str,
    frames: Option<&PredicateFrames>,
) -> Option<PredicateIdentity> {
    let (lemma, pos, derived) = if let Some(generated) = path.generated_connective {
        (generated.lemma.clone(), generated.pos, false)
    } else if let Some((stem, pos)) = path.aligned_predicate_stem(text) {
        (format!("{stem}다").into_boxed_str(), pos, false)
    } else {
        let (root, pos) = path.ha_derivation_root(text)?;
        (format!("{root}하다").into_boxed_str(), pos, true)
    };
    let pos = frame_predicate_pos(pos)?;
    if derived && frames.is_none_or(|frames| frames.lookup(&lemma, pos).is_empty()) {
        return None;
    }
    Some(PredicateIdentity { lemma, pos })
}

fn frame_predicate_pos(pos: PredicatePos) -> Option<DataFinePos> {
    match pos {
        PredicatePos::Verb => Some(DataFinePos::Vv),
        PredicatePos::Adjective => Some(DataFinePos::Va),
        _ => None,
    }
}

fn frame_support(
    frames: Option<&PredicateFrames>,
    predicate: Option<&PredicateIdentity>,
    subject: bool,
    object: bool,
) -> FrameSupport {
    let Some(frames) = frames else {
        return FrameSupport::ResourceUnavailable;
    };
    let Some(predicate) = predicate else {
        return FrameSupport::IdentityUnresolved;
    };
    let mut has_pattern = false;
    let mut partial = false;
    for sense in frames.lookup(&predicate.lemma, predicate.pos) {
        for pattern in &sense.patterns {
            has_pattern = true;
            let mut subjects = pattern.slots.iter().enumerate().filter(|(_, slot)| {
                slot.markers.iter().any(|marker| {
                    matches!(marker, FrameMarker::Particle(p) if matches!(p.as_ref(), "이" | "가" | "께서"))
                })
            });
            let mut objects = pattern.slots.iter().enumerate().filter(|(_, slot)| {
                slot.markers.iter().any(|marker| {
                    matches!(marker, FrameMarker::Particle(p) if matches!(p.as_ref(), "을" | "를"))
                })
            });
            let supported = match (subject, object) {
                (true, true) => match (subjects.next(), objects.next()) {
                    (Some((a, _)), Some((b, _))) => {
                        a != b || subjects.next().is_some() || objects.next().is_some()
                    }
                    _ => false,
                },
                (true, false) => subjects.next().is_some(),
                (false, true) => objects.next().is_some(),
                (false, false) => false,
            };
            if supported {
                if pattern.unresolved.is_empty() {
                    return FrameSupport::ObservedCasesSupported;
                }
                partial = true;
            }
        }
    }
    match (has_pattern, subject || object, partial) {
        (false, _, _) => FrameSupport::NoRecordedPattern,
        (true, false, _) => FrameSupport::NoObservedCase,
        (true, true, true) => FrameSupport::Partial,
        (true, true, false) => FrameSupport::ObservedCasesUnrecorded,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_normalization::UnicodeNormalization;

    #[test]
    fn decomposed_modern_hangul_uses_the_same_normalized_sentence_budget() {
        let limits = DEFAULT_ANALYSIS_WINDOW_LIMITS;
        let prefix = "깊숙한 ".repeat(11);
        let text = format!("{prefix}먹었다.");
        let nfd: String = text.nfd().collect();
        let nfd_prefix_bytes: usize = prefix.nfd().map(char::len_utf8).sum();
        let nfd_target_bytes: usize = "먹었다".nfd().map(char::len_utf8).sum();
        let target = nfd_prefix_bytes..nfd_prefix_bytes + nfd_target_bytes;
        let span = sentence_span(&nfd, target.clone(), limits).unwrap();
        assert!(span.len() > limits.max_raw_bytes);
        let window =
            AnalysisWindowRef::from_raw(span.clone(), &nfd[span], limits.max_normalized_scalars)
                .unwrap();
        assert_eq!(window.normalized(), text.trim_end_matches('.'));
        assert_eq!(
            window.original_span(prefix.len()..text.len() - 1),
            Some(target)
        );

        let long_ascii = "x".repeat(limits.max_raw_bytes + 1);
        assert!(matches!(
            sentence_span(&long_ascii, 0..1, limits),
            Err(AnalysisWindowError::RawBytes { limit, .. }) if limit == limits.max_raw_bytes
        ));
    }
}
