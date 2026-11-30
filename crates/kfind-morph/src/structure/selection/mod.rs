use crate::structure::evidence::TokenEvidence;
use crate::structure::lexical::{
    adnominal_suffix_is_supported, attested_ha_derivation_pos, complete_ha_predicate_path,
    complete_nominal_host, complete_nominal_particle_host, complete_nominal_particle_host_with,
    complete_predicate_adnominal_path, complete_predicate_connective_ji_path,
    complete_predicate_ending_path, complete_suffix, copular_frame, exact_analysis_ends_with_pos,
    exact_analysis_starts_with_pos, has_adnominal_result_complement, has_auxiliary_adnominal_split,
    has_complete_object_phrase, has_complete_subject_phrase, has_copular_adnominal_split,
    has_exact_fine_pos, has_exact_sequence, has_grammatical_particle_chain,
    has_unambiguous_proper_name, has_verb_nominalization, nominal_particle_hosts,
    predicate_inflected_path,
};
use crate::structure::probes::{has_longer_attached_progressive_verb, has_longer_reo_predicate};
use crate::structure::selection::components::{
    attached_nominal_suffix_is_supported, component_is_shadowed_by_predicate,
    compound_predicate_component_is_supported, has_grammatical_particle_component,
    has_nominal_copula_tail, is_inside_unsegmented_nominal,
    modifier_led_nominal_component_is_on_preferred_path, nominal_component_is_supported,
    nominal_prefix_is_shadowed_by_predicate, proper_noun_dependent_noun_frame,
    runtime_nominal_component_is_supported, starts_aligned_spaced_nominal,
    unaligned_nominal_prefix_is_inside_noun,
};
use crate::structure::selection::runtime::{
    composed_nominal_subpath, has_complete_nominal_tail, is_predicate_nominalization,
    nominal_derivation_before_predicate, nominalization_conflicts_with_nominal_host,
    query_nominal_particle_path, runtime_position_is_supported, whole_predicate_continuation,
};
use crate::structure::{BoundedTokenContext, ConstraintSupport, StructuralEvidence};
use crate::{CandidateSpans, MorphContinuation, QueryMorphPattern};
use kfind_data::{ComponentPos as StructuralPos, ComponentResource, DataFinePos};
use std::ops::Range;

include!("../../../../../data/rules/nikl-relative-location-nouns.rs");

pub(super) mod components;
pub(super) mod runtime;

#[derive(Clone, Debug)]
pub(in crate::structure) enum StructureSelection {
    Whole,
    Adverb,
    AdverbOrDeterminer,
    AdjacentDeterminer {
        excludes_pronoun: bool,
        excludes_predicate: bool,
        preserves_proper_name: bool,
        preserves_common_noun: bool,
        preserves_dependent_noun: bool,
    },
    NominalWhole,
    DeterminedNominal,
    NominalOrContinuedPredicate,
    RelativeLocationNoun {
        preserves_determiner: bool,
    },
    NominalOrAdverbWhole,
    BeforeHonorificSsi {
        preserves_anonymous_pronoun: bool,
    },
    ProperNameOrAdnominal {
        only_adnominal: bool,
    },
    VerbAdnominal,
    ConnectiveJiNominalFrame {
        fallback: Box<StructureSelection>,
    },
    SourceAlignedConnective {
        fallback: Box<StructureSelection>,
    },
    NominalSpan {
        selected: Range<usize>,
        allow_components: bool,
        allow_whole_nominal_source_components: bool,
        has_whole_adverb_or_adjective_connective: bool,
    },
    CopularFrame {
        nominal: Range<usize>,
        copula: Range<usize>,
    },
    DependentNoun,
    NumericUnit {
        unit: Range<usize>,
    },
    NumericUnitDependentNoun {
        unit: Range<usize>,
        tail: Range<usize>,
    },
    NumeralSequence {
        fallback: Box<StructureSelection>,
    },
    AdnominalDerivation {
        fallback: Box<StructureSelection>,
    },
    RuntimeCompatible {
        graph_nominal_host: Option<Range<usize>>,
    },
}

impl StructureSelection {
    pub(in crate::structure) fn graph_nominal_host(&self) -> Option<&Range<usize>> {
        match self {
            Self::RuntimeCompatible { graph_nominal_host } => graph_nominal_host.as_ref(),
            Self::NumeralSequence { fallback } => fallback.graph_nominal_host(),
            Self::AdnominalDerivation { fallback } => fallback.graph_nominal_host(),
            Self::ConnectiveJiNominalFrame { fallback }
            | Self::SourceAlignedConnective { fallback } => fallback.graph_nominal_host(),
            _ => None,
        }
    }

    pub(in crate::structure) fn accepts(
        &self,
        support: &ConstraintSupport,
        spans: &CandidateSpans,
        patterns: &[QueryMorphPattern],
        text: &str,
        evidence: &TokenEvidence,
    ) -> bool {
        let Some(pattern) = patterns.get(support.pattern_index) else {
            return false;
        };
        if support.evidence == StructuralEvidence::RuntimeComponent
            && matches!(
                pattern.fine_pos,
                DataFinePos::Nng | DataFinePos::Nnp | DataFinePos::Nnb
            )
            && spans.core.start > spans.token.start
            && spans.consumed.end == spans.token.end
            && (evidence.has_longer_aligned_nominal_tail(&spans.core)
                || evidence.has_pronoun_host_for_nominal_tail(spans))
            && !evidence.has_nominal_source_component(&spans.core)
        {
            return false;
        }
        if is_predicate_nominalization(pattern)
            && spans.consumed.end < spans.token.end
            && nominalization_conflicts_with_nominal_host(
                spans,
                text,
                evidence,
                support.evidence,
                pattern.fine_pos,
            )
        {
            return false;
        }
        if evidence.has_bound_go
            && support.evidence == StructuralEvidence::RuntimeComponent
            && pattern.fine_pos.is_nominal()
            && spans.core == spans.consumed
            && spans.core.start > spans.token.start
            && spans.core.end == spans.token.end
            && pattern.lexical_form.chars().count() == 1
            && !evidence
                .units
                .all()
                .iter()
                .any(|unit| unit.evidence == StructuralEvidence::Whole && unit.pos.is_nominal())
        {
            return false;
        }
        if support.evidence == StructuralEvidence::RuntimeComponent
            && pattern.fine_pos == DataFinePos::Np
            && spans.core.start == spans.token.start
            && spans.consumed == spans.core
            && spans.core.end < spans.token.end
            && !evidence.has_nominal_copula_host(&spans.core)
        {
            let has_longer_predicate = evidence
                .leading_predicate_spans
                .iter()
                .any(|part| part.end > spans.core.end);
            if ((has_longer_predicate && !evidence.leading_predicate_spans.contains(&spans.core))
                || has_longer_reo_predicate(text, spans.core.end)
                || has_longer_attached_progressive_verb(text, spans.core.end))
                && !evidence.has_whole_nominal_source_component(&spans.core, pattern.fine_pos)
                && !has_nominal_copula_tail(text, &spans.core, spans.token.end, evidence)
            {
                return false;
            }
            if (has_longer_predicate
                || evidence
                    .nominal_derivation_predicate_prefixes
                    .iter()
                    .any(|part| part.end > spans.core.end)
                || evidence
                    .adnominal_derivation_suffix_starts
                    .iter()
                    .any(|start| *start > spans.core.end))
                && !has_complete_nominal_tail(&spans.core, &spans.token, evidence)
            {
                return false;
            }
        }
        if let Self::ConnectiveJiNominalFrame { fallback } = self {
            return !pattern.fine_pos.is_predicate()
                && fallback.accepts(support, spans, patterns, text, evidence);
        }
        if let Self::SourceAlignedConnective { fallback } = self {
            return !(pattern.fine_pos.is_predicate()
                && support.evidence == StructuralEvidence::RuntimeComponent)
                && fallback.accepts(support, spans, patterns, text, evidence);
        }
        if support.evidence == StructuralEvidence::RuntimeComponent
            && is_inside_unsegmented_nominal(pattern, spans, text, evidence)
        {
            return false;
        }
        if query_nominal_particle_path(pattern, spans) {
            return true;
        }
        // Runtime composition must preserve the boundaries of longer lexical nouns.
        if support.evidence == StructuralEvidence::RuntimeComponent
            && unaligned_nominal_prefix_is_inside_noun(pattern, spans, text, evidence)
        {
            return false;
        }
        if composed_nominal_subpath(pattern, spans, evidence) {
            return true;
        }
        if nominal_derivation_before_predicate(pattern, spans, evidence) {
            return true;
        }
        if support.evidence == StructuralEvidence::RuntimeComponent
            && nominal_prefix_is_shadowed_by_predicate(pattern, spans, text, evidence)
        {
            return false;
        }
        if matches!(pattern.fine_pos, DataFinePos::Va | DataFinePos::Vcn)
            && support.evidence == StructuralEvidence::RuntimeComponent
            && spans.core.start > spans.token.start
            && evidence
                .leading_predicate_spans
                .iter()
                .any(|stem| stem.end >= spans.core.end)
        {
            return false;
        }
        let compound_predicate =
            compound_predicate_component_is_supported(pattern, spans, evidence);
        if support.evidence == StructuralEvidence::RuntimeComponent
            && pattern.fine_pos.is_predicate()
            && evidence.grammatical_nominal_suffixes.contains(&spans.core)
            && !compound_predicate
            && !evidence.has_whole_predicate()
        {
            return false;
        }
        if support.evidence == StructuralEvidence::RuntimeComponent
            && matches!(
                pattern.fine_pos,
                DataFinePos::Vv | DataFinePos::Va | DataFinePos::Vx | DataFinePos::Vcn
            )
            && spans.consumed != spans.token
            && evidence
                .units
                .starting_at(spans.token.start)
                .iter()
                .any(|unit| {
                    unit.evidence == StructuralEvidence::Whole
                        && matches!(unit.pos, DataFinePos::Nng | DataFinePos::Nnp)
                })
            && !evidence
                .units
                .starting_at(spans.token.start)
                .iter()
                .any(|unit| unit.span == spans.token && unit.pos.is_predicate())
            && !(compound_predicate && text[..spans.core.start].ends_with(['아', '어', '여']))
        {
            return false;
        }
        let selected_nominal = match self {
            Self::NominalWhole | Self::DeterminedNominal => Some(&spans.token),
            Self::NominalSpan { selected, .. } => Some(selected),
            Self::RuntimeCompatible {
                graph_nominal_host: Some(selected),
            } if *selected == spans.token => Some(selected),
            _ => None,
        };
        if support.evidence == StructuralEvidence::RuntimeComponent
            && matches!(
                pattern.continuation,
                MorphContinuation::Predicate {
                    state: crate::ContinuationState::AOrEo,
                    ..
                }
            )
            && spans.core == spans.anchor
            && spans.core.start > spans.token.start
            && !(compound_predicate && text[..spans.core.start].ends_with(['아', '어', '여']))
            && !evidence
                .leading_predicate_spans
                .iter()
                .any(|stem| stem.end >= spans.core.end)
            && let Some(host) = evidence.complete_nominal_particle_host.as_ref()
            && !whole_predicate_continuation(pattern, spans, evidence)
            && evidence
                .units
                .starting_at(spans.core.start)
                .iter()
                .any(|unit| {
                    matches!(unit.pos, DataFinePos::Nng | DataFinePos::Nnp)
                        && unit.aligned_pos
                        && spans.core.end < unit.span.end
                        && unit.span.end <= host.end
                        && evidence
                            .units
                            .contains_on_preferred_path(&unit.span, host, |part| {
                                matches!(part.pos, DataFinePos::Nng | DataFinePos::Nnp)
                            })
                })
            && !evidence.has_whole_predicate()
        {
            return false;
        }
        if support.evidence == StructuralEvidence::RuntimeComponent
            && matches!(
                pattern.fine_pos,
                DataFinePos::Vv | DataFinePos::Va | DataFinePos::Vx
            )
            && selected_nominal.is_some_and(|span| {
                span.start < spans.core.start
                    && spans.core.start < span.end
                    && !evidence
                        .leading_predicate_spans
                        .iter()
                        .any(|stem| stem.end >= span.end)
            })
            && !evidence.has_whole_predicate()
            && !(compound_predicate && text[..spans.core.start].ends_with(['아', '어', '여']))
        {
            return false;
        }
        let selected_nominal_particle_tail = matches!(
            self,
            Self::NominalSpan { selected, .. } if selected.end == spans.core.start
        ) && !evidence.has_whole_predicate();
        if compound_predicate
            && support.evidence == StructuralEvidence::RuntimeComponent
            && let Self::NominalSpan { selected, .. } = self
            && selected.end < spans.core.start
            && evidence.units.starting_at(selected.end).iter().any(|unit| {
                unit.pos.is_particle() && unit.aligned_pos && spans.core.end <= unit.span.end
            })
            && has_grammatical_particle_chain(&text[selected.clone()], &text[selected.end..])
            && !evidence.has_whole_predicate()
        {
            return false;
        }
        if !matches!(
            self,
            Self::NominalWhole
                | Self::DeterminedNominal
                | Self::AdnominalDerivation { .. }
                | Self::NumeralSequence { .. }
        ) && !selected_nominal_particle_tail
            && compound_predicate
        {
            return true;
        }
        match self {
            Self::Whole => support.evidence == StructuralEvidence::Whole,
            Self::Adverb | Self::AdverbOrDeterminer => {
                support.evidence == StructuralEvidence::Whole
                    && (pattern.fine_pos == DataFinePos::Mag
                        || (matches!(self, Self::AdverbOrDeterminer)
                            && pattern.fine_pos == DataFinePos::Mm))
            }
            Self::AdjacentDeterminer {
                excludes_pronoun,
                excludes_predicate,
                preserves_proper_name,
                preserves_common_noun,
                preserves_dependent_noun,
            } => {
                (support.evidence == StructuralEvidence::Whole
                    && (pattern.fine_pos == DataFinePos::Mm
                        || (*preserves_dependent_noun && pattern.fine_pos == DataFinePos::Nnb)
                        || (*preserves_proper_name && pattern.fine_pos == DataFinePos::Nnp)
                        || (*preserves_common_noun && pattern.fine_pos == DataFinePos::Nng)))
                    || (!matches!(
                        pattern.fine_pos,
                        DataFinePos::Nng | DataFinePos::Nnp | DataFinePos::Nnb
                    ) && (!excludes_pronoun || pattern.fine_pos != DataFinePos::Np)
                        && (!excludes_predicate || !pattern.fine_pos.is_predicate()))
            }
            Self::NominalWhole | Self::DeterminedNominal | Self::NominalOrAdverbWhole => {
                (support.evidence == StructuralEvidence::Whole
                    && (pattern.fine_pos.is_nominal()
                        || (matches!(self, Self::NominalOrAdverbWhole)
                            && pattern.fine_pos == DataFinePos::Mag)))
                    || (matches!(self, Self::DeterminedNominal)
                        && support.evidence == StructuralEvidence::SourceComponent
                        && matches!(pattern.fine_pos, DataFinePos::Nng | DataFinePos::Nnp)
                        && spans.consumed == spans.core
                        && evidence.has_unambiguous_nominal_source_component(
                            &spans.token,
                            &spans.core,
                            pattern.fine_pos,
                        ))
            }
            Self::NominalOrContinuedPredicate => {
                (support.evidence == StructuralEvidence::Whole && pattern.fine_pos.is_nominal())
                    || (matches!(pattern.continuation, MorphContinuation::Predicate { .. })
                        && spans.core.start == spans.token.start
                        && spans.core.end < spans.anchor.end
                        && spans.anchor.end < spans.consumed.end
                        && spans.consumed == spans.token)
            }
            Self::RelativeLocationNoun {
                preserves_determiner,
            } => {
                support.evidence == StructuralEvidence::Whole
                    && (matches!(pattern.fine_pos, DataFinePos::Nng | DataFinePos::Nnb)
                        || (*preserves_determiner && pattern.fine_pos == DataFinePos::Mm))
            }
            Self::BeforeHonorificSsi {
                preserves_anonymous_pronoun,
            } => {
                support.evidence == StructuralEvidence::Whole
                    && (pattern.fine_pos == DataFinePos::Nnp
                        || pattern.fine_pos
                            == if *preserves_anonymous_pronoun {
                                DataFinePos::Np
                            } else {
                                DataFinePos::Mm
                            })
            }
            Self::ProperNameOrAdnominal { only_adnominal } => {
                support.evidence == StructuralEvidence::Whole
                    && (pattern.fine_pos == DataFinePos::Vv
                        || (!only_adnominal && pattern.fine_pos == DataFinePos::Nnp))
            }
            Self::VerbAdnominal => {
                !matches!(pattern.fine_pos, DataFinePos::Va | DataFinePos::Vcn)
                    && (!pattern.fine_pos.is_nominal()
                        || support.evidence != StructuralEvidence::RuntimeComponent
                        || runtime_position_is_supported(pattern, spans, text, evidence))
            }
            Self::ConnectiveJiNominalFrame { .. } | Self::SourceAlignedConnective { .. } => {
                unreachable!("handled before shared rules")
            }
            Self::NominalSpan {
                selected,
                allow_components,
                allow_whole_nominal_source_components,
                has_whole_adverb_or_adjective_connective,
            } => {
                (support.evidence == StructuralEvidence::Whole
                    && spans.core == spans.token
                    && spans.consumed == spans.token)
                    || (pattern.fine_pos.is_nominal()
                        && !component_is_shadowed_by_predicate(
                            support.evidence,
                            pattern,
                            spans,
                            evidence,
                        )
                        && ((*allow_whole_nominal_source_components
                            && support.evidence == StructuralEvidence::SourceComponent
                            && evidence.has_whole_nominal_source_component(
                                &spans.core,
                                pattern.fine_pos,
                            ))
                            || (matches!(
                                pattern.fine_pos,
                                DataFinePos::Nng | DataFinePos::Nnp | DataFinePos::Nnb
                            ) && !evidence.has_whole_analysis(&spans.token)
                                && (modifier_led_nominal_component_is_on_preferred_path(
                                    &spans.core,
                                    selected,
                                    text,
                                    evidence,
                                ) || (selected.start == spans.token.start
                                    && selected.end == spans.core.start
                                    && modifier_led_nominal_component_is_on_preferred_path(
                                        &spans.core,
                                        &spans.token,
                                        text,
                                        evidence,
                                    )
                                    && !has_grammatical_particle_component(
                                        &spans.core,
                                        selected,
                                        text,
                                        evidence,
                                    ))))
                            || (spans.core == *selected
                                && (support.evidence != StructuralEvidence::RuntimeComponent
                                    || spans.consumed != spans.core
                                    || spans.core.start != spans.token.start
                                    || spans.core.end == spans.token.end
                                    || (!has_whole_adverb_or_adjective_connective
                                        && !has_unverified_particle_suffix(
                                            selected, text, evidence,
                                        )
                                        && !has_verbal_go_after_closed_host(
                                            selected, text, evidence,
                                        ))))
                            || (selected.end == spans.core.start
                                && matches!(
                                    pattern.fine_pos,
                                    DataFinePos::Nng | DataFinePos::Nnp
                                )
                                && matches!(
                                    pattern.continuation,
                                    MorphContinuation::NominalParticles
                                )
                                && spans.consumed.end == spans.token.end
                                && text[spans.core.clone()].chars().nth(1).is_some()
                                && text[selected.clone()].chars().nth(1).is_some()
                                && !evidence.has_whole_analysis(&spans.token)
                                && evidence.units.starting_at(spans.core.start).iter().any(
                                    |unit| unit.span == spans.core && unit.pos == pattern.fine_pos,
                                ))
                            || (evidence.nominal_particle_hosts.contains(&spans.core)
                                && spans.consumed == spans.token
                                && matches!(
                                    pattern.continuation,
                                    MorphContinuation::NominalParticles
                                ))
                            || (spans.core.start == selected.start
                                && spans.consumed.end == selected.end
                                && evidence.units.all().iter().any(|unit| {
                                    unit.span == (spans.core.end..selected.end)
                                        && unit.pos.is_particle()
                                }))
                            || attached_nominal_suffix_is_supported(pattern, spans, evidence)
                            || ((nominal_component_is_supported(
                                *allow_components,
                                support.evidence,
                                spans,
                                selected,
                                evidence,
                                pattern.fine_pos,
                                &pattern.lexical_form,
                            ) || proper_noun_dependent_noun_frame(
                                pattern, spans, selected, evidence,
                            )) && spans.core.start >= selected.start
                                && spans.core.end <= selected.end
                                && spans.core != *selected)))
                    || (is_predicate_nominalization(pattern)
                        && spans.anchor.start >= selected.start
                        && spans.anchor.end <= selected.end
                        && (spans.consumed.end == spans.token.end
                            || spans.anchor.start > selected.start
                            || (spans.anchor.end < selected.end
                                && evidence.has_nominal_source_component(&spans.anchor))
                            || (spans.anchor != spans.token
                                && evidence.units.all().iter().any(|unit| {
                                    unit.span == spans.token
                                        && unit.evidence == StructuralEvidence::Whole
                                        && unit.pos.is_nominal()
                                }))))
                    || (matches!(pattern.continuation, MorphContinuation::Predicate { .. })
                        && (spans.core.start == selected.start
                            || (pattern.fine_pos == DataFinePos::Vcp
                                && spans.core.start == selected.end
                                && (spans.consumed.end > spans.core.end
                                    || matches!(
                                        pattern.continuation,
                                        MorphContinuation::Predicate {
                                            state: crate::ContinuationState::Terminal,
                                            ..
                                        }
                                    ))))
                        && spans.consumed.end == spans.token.end
                        && runtime_position_is_supported(pattern, spans, text, evidence))
                    || (matches!(pattern.fine_pos, DataFinePos::Np | DataFinePos::Nr)
                        && spans.core == *selected
                        && spans.consumed.end == spans.token.end)
            }
            Self::CopularFrame { nominal, copula } => {
                (spans.core == *nominal && pattern.fine_pos.is_nominal())
                    || (spans.core == *copula && pattern.fine_pos == DataFinePos::Vcp)
            }
            Self::DependentNoun => {
                support.evidence == StructuralEvidence::Whole
                    && pattern.fine_pos == DataFinePos::Nnb
            }
            Self::NumericUnit { unit } => {
                matches!(pattern.fine_pos, DataFinePos::Nnb | DataFinePos::Nr)
                    && spans.core == *unit
                    && spans.consumed.end == spans.token.end
            }
            Self::NumericUnitDependentNoun { unit, tail } => {
                (matches!(pattern.fine_pos, DataFinePos::Nnb | DataFinePos::Nr)
                    && spans.core == *unit)
                    || (pattern.fine_pos == DataFinePos::Nnb
                        && spans.core == *tail
                        && spans.consumed.end == spans.token.end)
            }
            Self::NumeralSequence { fallback } => {
                (pattern.fine_pos == DataFinePos::Nr
                    && evidence.numeric_spans.contains(&spans.core))
                    || fallback.accepts(support, spans, patterns, text, evidence)
            }
            Self::AdnominalDerivation { fallback } => {
                !(support.evidence == StructuralEvidence::RuntimeComponent
                    && pattern.fine_pos.is_nominal()
                    && evidence
                        .adnominal_derivation_suffix_starts
                        .binary_search(&spans.core.start)
                        .is_ok())
                    && fallback.accepts(support, spans, patterns, text, evidence)
            }
            Self::RuntimeCompatible { graph_nominal_host } => match support.evidence {
                StructuralEvidence::Whole => true,
                StructuralEvidence::SourceComponent => {
                    !component_is_shadowed_by_predicate(support.evidence, pattern, spans, evidence)
                }
                StructuralEvidence::RuntimeComponent => {
                    let overlaps_predicate_ending = graph_nominal_host.is_none()
                        && pattern.fine_pos == DataFinePos::Nnb
                        && spans.core.start > spans.token.start
                        && spans.core == spans.consumed
                        && spans.core.end == spans.token.end
                        && evidence
                            .terminal_predicate_edge_start
                            .is_some_and(|start| start < spans.core.start)
                        && !evidence.has_nominal_source_component(&spans.core);
                    !overlaps_predicate_ending
                        && !component_is_shadowed_by_predicate(
                            support.evidence,
                            pattern,
                            spans,
                            evidence,
                        )
                        && runtime_position_is_supported(pattern, spans, text, evidence)
                        && runtime_nominal_component_is_supported(
                            pattern,
                            spans,
                            evidence,
                            graph_nominal_host.as_ref(),
                        )
                }
            },
        }
    }
}

fn has_unverified_particle_suffix(
    host: &Range<usize>,
    text: &str,
    evidence: &TokenEvidence,
) -> bool {
    let stem = &text[host.clone()];
    let suffix = &text[host.end..];
    let shortened_source_inside_noun = suffix == "선"
        && (evidence.has_whole(DataFinePos::Nng) || evidence.has_whole(DataFinePos::Nnp));
    let closed_host_before_ji = suffix == "지"
        && stem
            .chars()
            .next_back()
            .is_some_and(crate::hangul::has_final);
    evidence.units.starting_at(host.end).iter().any(|unit| {
        unit.span.end == text.len()
            && (unit.pos == DataFinePos::Jko
                || ((closed_host_before_ji || shortened_source_inside_noun)
                    && unit.pos.is_particle()))
    }) && evidence
        .units
        .starting_at(host.start)
        .iter()
        .any(|unit| unit.evidence == StructuralEvidence::Whole && unit.pos.is_nominal())
        && !has_grammatical_particle_chain(stem, suffix)
}

fn has_verbal_go_after_closed_host(
    host: &Range<usize>,
    text: &str,
    evidence: &TokenEvidence,
) -> bool {
    evidence.has_bound_go
        && &text[host.end..] == "고"
        && text[host.clone()]
            .chars()
            .next_back()
            .is_some_and(crate::hangul::has_final)
        && evidence.leading_predicate_spans.contains(host)
        && !evidence.has_nominal_source_component(host)
}

fn has_conditional_limit_frame(
    resource: &ComponentResource,
    context: BoundedTokenContext<'_>,
) -> bool {
    // 표준국어대사전의 조건 명사 한(限)은 용언의 현재 관형형 뒤에 온다.
    // https://www.korean.go.kr/front/onlineQna/onlineQnaView.do?qna_seq=328592
    let adnominal = |pos| pos == StructuralPos::ETM;
    context.previous.is_some_and(|previous| {
        if previous.ends_with('는') {
            complete_predicate_adnominal_path(resource, previous)
                || previous.strip_suffix("하는").is_some_and(|host| {
                    attested_ha_derivation_pos(host) == Some(StructuralPos::XSV)
                        && predicate_inflected_path(
                            resource,
                            "하는",
                            |pos| pos == StructuralPos::XSV,
                            adnominal,
                        )
                })
        } else {
            !previous.ends_with('던')
                && previous
                    .chars()
                    .next_back()
                    .and_then(crate::hangul::decompose_syllable)
                    .is_some_and(|syllable| syllable.jongseong == crate::hangul::JONG_NIEUN)
                && (predicate_inflected_path(
                    resource,
                    previous,
                    |pos| pos == StructuralPos::VA,
                    adnominal,
                ) || previous.strip_suffix('한').is_some_and(|host| {
                    attested_ha_derivation_pos(host) == Some(StructuralPos::XSA)
                        && has_exact_sequence(
                            resource,
                            "한",
                            &[StructuralPos::XSA, StructuralPos::ETM],
                        )
                }))
        }
    }) && (context.next_separated_by_list_punctuation
        || context.next.is_some_and(|next| {
            complete_nominal_particle_host_with(resource, next, |host, particles| {
                has_exact_sequence(resource, host, &[StructuralPos::NP])
                    && has_grammatical_particle_chain(host, particles)
                    || (particles == "까지"
                        && has_exact_sequence(resource, particles, &[StructuralPos::JX]))
            })
            .is_some()
        }))
}

pub(in crate::structure) fn select_structure(
    resource: &ComponentResource,
    context: BoundedTokenContext<'_>,
    evidence: &TokenEvidence,
) -> StructureSelection {
    if (context.previous == Some(context.current) || context.next == Some(context.current))
        && evidence.has_whole(DataFinePos::Mag)
    {
        return StructureSelection::Adverb;
    }
    if let Some(tail) = context.next.and_then(|next| next.strip_prefix('씨'))
        && context.current.chars().count() == 1
        && evidence.has_whole(DataFinePos::Nnp)
        && has_exact_sequence(resource, "씨", &[StructuralPos::NNB])
        && (tail.is_empty() || complete_suffix(resource, tail, StructuralPos::is_particle))
    {
        return StructureSelection::BeforeHonorificSsi {
            preserves_anonymous_pronoun: context.current == "모"
                && context.previous.is_some_and(|previous| {
                    has_exact_fine_pos(resource, previous, |pos| pos == DataFinePos::Nnp)
                }),
        };
    }
    let demonstrative = matches!(context.current, "이" | "그" | "저");
    // The Standard Korean Dictionary licenses nominal modifiers for 때문 (NIKL 313417).
    if demonstrative
        && evidence.has_whole(DataFinePos::Np)
        && context
            .next
            .and_then(|next| next.strip_prefix("때문"))
            .is_some_and(|tail| {
                has_exact_sequence(resource, "때문", &[StructuralPos::NNB])
                    && (tail.is_empty()
                        || (has_grammatical_particle_chain("때문", tail)
                            && complete_suffix(resource, tail, StructuralPos::is_particle))
                        || crate::verify_copula_surface_after_nominal('문', tail))
            })
    {
        return StructureSelection::NominalWhole;
    }
    let (
        next_starts_nominal,
        next_is_unambiguous_nominal,
        next_starts_determiner_nominal,
        next_is_counter,
        next_has_counted_head,
        next_is_numeral,
        has_parallel_single_syllable_nominal,
    ) = context
        .next
        .map_or((false, false, false, false, false, false, false), |next| {
            let mut exact_nominal = false;
            let mut exact_dependent_or_counter_nominal = false;
            let mut exact_counter = false;
            let mut exact_numeral = false;
            let mut exact_non_numeral = false;
            let mut exact_competitor = false;
            let mut exact_lexical_competitor = false;
            resource.common_prefix_positions(next.as_bytes(), |length, positions| {
                if length != next.len() {
                    return;
                }
                let Some(pos) = positions.first().copied() else {
                    return;
                };
                exact_nominal |= pos.is_nominal_tag();
                exact_dependent_or_counter_nominal |=
                    matches!(pos, StructuralPos::NNB | StructuralPos::NNBC);
                exact_counter |= pos == StructuralPos::NNBC
                    && positions[1..].iter().all(|pos| pos.is_particle());
                exact_numeral |= pos == StructuralPos::NR
                    && positions[1..].iter().all(|pos| pos.is_particle())
                    && !positions[1..].contains(&StructuralPos::JKG);
                exact_non_numeral |= pos != StructuralPos::NR;
                exact_competitor |= !pos.is_nominal_tag();
                exact_lexical_competitor |=
                    !pos.is_nominal_tag() && !matches!(pos, StructuralPos::XSN | StructuralPos::XR);
            });
            let complete_nominal = complete_nominal_host(resource, next)
                || complete_nominal_particle_host(resource, next).is_some();
            let unambiguous_nominal = (exact_nominal || complete_nominal)
                && !exact_competitor
                && !complete_predicate_ending_path(resource, next);
            let particle_hosts = nominal_particle_hosts(resource, next);
            let starts_nominal = !particle_hosts.is_empty()
                || (!exact_competitor && (exact_nominal || complete_nominal));
            let coordinate_verb = !demonstrative
                && !exact_nominal
                && next.ends_with('고')
                && evidence.has_whole(DataFinePos::Nng)
                && !has_exact_sequence(
                    resource,
                    context.current,
                    &[StructuralPos::VV, StructuralPos::EC],
                )
                && next.strip_suffix('고').is_some_and(|stem| {
                    has_exact_sequence(resource, stem, &[StructuralPos::VV])
                        && has_exact_sequence(resource, "고", &[StructuralPos::EC])
                });
            let starts_determiner_nominal = (starts_nominal && !coordinate_verb)
                || (exact_dependent_or_counter_nominal
                    && (demonstrative || !exact_lexical_competitor));
            (
                starts_nominal,
                unambiguous_nominal,
                starts_determiner_nominal,
                exact_counter,
                evidence.has_whole(DataFinePos::Nr)
                    && particle_hosts.iter().any(|host| {
                        exact_analysis_starts_with_pos(resource, &next[host.clone()], |pos| {
                            matches!(
                                pos,
                                StructuralPos::NNB | StructuralPos::NNBC | StructuralPos::NR
                            )
                        })
                    }),
                !exact_counter
                    && ((exact_numeral && !exact_lexical_competitor)
                        || (evidence.has_whole(DataFinePos::Mm)
                            && evidence.has_whole(DataFinePos::Nng)
                            && !exact_non_numeral
                            && particle_hosts.last().is_some_and(|host| {
                                let head = &next[host.clone()];
                                !has_exact_sequence(
                                    resource,
                                    &next[host.end..],
                                    &[StructuralPos::JKG],
                                ) && has_exact_fine_pos(resource, head, |pos| {
                                    pos == DataFinePos::Nr
                                }) && !has_exact_sequence(resource, head, &[StructuralPos::NNBC])
                            }))),
                context.next_separated_by_list_punctuation
                    && if exact_nominal {
                        next.chars().nth(1).is_none()
                    } else {
                        particle_hosts
                            .last()
                            .is_some_and(|host| next[host.clone()].chars().nth(1).is_none())
                    },
            )
        });
    let particle_host = evidence.nominal_particle_hosts.last().cloned();
    if next_starts_determiner_nominal
        && !next_is_counter
        && RELATIVE_LOCATION_NOUNS.contains(&context.current)
        && evidence.has_whole(DataFinePos::Nng)
        && context.next.is_some_and(|next| {
            !complete_predicate_ending_path(resource, next)
                || has_complete_object_phrase(resource, next)
                || has_complete_subject_phrase(resource, next)
        })
        && let Some(previous) = context.previous
        && !exact_analysis_starts_with_pos(resource, previous, StructuralPos::is_predicate_tag)
    {
        let genitive_reference = previous.strip_suffix('의').is_some_and(|host| {
            complete_nominal_host(resource, host)
                && has_exact_sequence(resource, "의", &[StructuralPos::JKG])
        });
        if genitive_reference
            || (has_exact_fine_pos(resource, previous, DataFinePos::is_nominal) && {
                let whole_common_noun =
                    has_exact_sequence(resource, previous, &[StructuralPos::NNG]);
                complete_nominal_particle_host_with(resource, previous, |host, particle| {
                    !whole_common_noun || has_grammatical_particle_chain(host, particle)
                })
                .is_none_or(|host| {
                    has_exact_sequence(resource, previous, &[StructuralPos::NNP])
                        && !has_exact_sequence(
                            resource,
                            &previous[host.end..],
                            &[StructuralPos::JKB],
                        )
                        && !has_complete_subject_phrase(resource, previous)
                        && !has_complete_object_phrase(resource, previous)
                })
            })
        {
            return StructureSelection::RelativeLocationNoun {
                preserves_determiner: genitive_reference
                    && RELATIVE_LOCATION_HOMOGRAPHIC_DETERMINERS.contains(&context.current),
            };
        }
    }
    if evidence.has_whole(DataFinePos::Mag)
        && evidence
            .units
            .all()
            .iter()
            .any(|unit| unit.evidence == StructuralEvidence::Whole && unit.pos.is_nominal())
        && let Some(next) = context.next
        && complete_ha_predicate_path(resource, next)
        && !has_exact_fine_pos(resource, next, DataFinePos::is_nominal)
    {
        if next_is_numeral {
            return StructureSelection::NominalOrAdverbWhole;
        }
        if evidence.has_whole(DataFinePos::Mm)
            && (complete_nominal_particle_host(resource, next).is_some()
                || next.char_indices().skip(1).any(|(split, _)| {
                    let (head, suffix) = next.split_at(split);
                    !crate::is_omitted_copula_ending(suffix)
                        && head.chars().next_back().is_some_and(|last| {
                            crate::verify_copula_surface_after_nominal(last, suffix)
                        })
                        && complete_nominal_host(resource, head)
                }))
        {
            return StructureSelection::AdverbOrDeterminer;
        }
        return StructureSelection::Adverb;
    }
    let excludes_predicate = next_is_counter && evidence.adnominal_ends.is_empty();
    if context.current == "수"
        && next_starts_determiner_nominal
        && !next_is_counter
        && evidence.has_whole(DataFinePos::Nng)
        && evidence.has_whole(DataFinePos::Mm)
        && context.previous.is_some_and(|previous| {
            has_exact_fine_pos(resource, previous, |pos| {
                matches!(pos, DataFinePos::Nng | DataFinePos::Nnp)
            }) || previous.strip_suffix('의').is_some_and(|host| {
                complete_nominal_host(resource, host)
                    && has_exact_sequence(resource, "의", &[StructuralPos::JKG])
            })
        })
        && context.next.is_some_and(|next| {
            RELATIVE_LOCATION_NOUNS.iter().any(|&location| {
                next.strip_prefix(location).is_some_and(|suffix| {
                    (suffix.is_empty() || has_grammatical_particle_chain(location, suffix))
                        && !has_exact_sequence(resource, location, &[StructuralPos::NNBC])
                })
            })
        })
    {
        return StructureSelection::NominalWhole;
    }
    // Parallel one-syllable nominals leave no shared noun ending to restore.
    if !has_parallel_single_syllable_nominal
        && (next_starts_determiner_nominal || excludes_predicate)
        && context.current.chars().count() == 1
        && evidence.has_whole(DataFinePos::Mm)
    {
        let before_ordinary_nominal = evidence.has_whole(DataFinePos::Nr)
            && next_is_unambiguous_nominal
            && !next_has_counted_head
            && context.next.is_some_and(|next| {
                !exact_analysis_starts_with_pos(resource, next, |pos| {
                    matches!(
                        pos,
                        StructuralPos::NNB | StructuralPos::NNBC | StructuralPos::NR
                    )
                })
            });
        return StructureSelection::AdjacentDeterminer {
            excludes_pronoun: demonstrative && next_starts_determiner_nominal,
            excludes_predicate,
            preserves_dependent_noun: evidence.has_whole(DataFinePos::Nnb)
                && match context.current {
                    "지" => context.previous.is_some_and(|previous| {
                        super::lexical::complete_past_verbal_adnominal_path(resource, previous)
                    }),
                    "한" => !next_is_counter && has_conditional_limit_frame(resource, context),
                    _ => false,
                },
            preserves_common_noun: !demonstrative
                && evidence.has_whole(DataFinePos::Nng)
                && (next_is_numeral
                    || (!next_is_counter
                        && context.next.is_some_and(|next| {
                            (has_unambiguous_proper_name(resource, next)
                                && context.previous.is_some_and(|previous| {
                                    has_exact_fine_pos(resource, previous, |pos| {
                                        pos == DataFinePos::Nnp
                                    }) && has_exact_sequence(
                                        resource,
                                        &format!("{previous}{}", context.current),
                                        &[StructuralPos::NNP],
                                    )
                                }))
                                || (!context.next_separated_by_list_punctuation
                                    && starts_aligned_spaced_nominal(
                                        resource,
                                        context.current,
                                        next,
                                    ))
                        }))),
            preserves_proper_name: !demonstrative
                && !next_is_counter
                && !matches!(
                    context.current,
                    "한" | "두"
                        | "세"
                        | "네"
                        | "석"
                        | "서"
                        | "넉"
                        | "너"
                        | "열"
                        | "쉰"
                        | "몇"
                        | "수"
                )
                && evidence.has_whole(DataFinePos::Nnp)
                && (before_ordinary_nominal
                    || (context.next.is_some_and(|next| {
                        has_exact_fine_pos(resource, next, |pos| pos == DataFinePos::Nng)
                    }) && context.previous.is_some_and(|previous| {
                        complete_nominal_host(resource, previous)
                            && complete_nominal_particle_host(resource, previous).is_none()
                    }))),
        };
    }
    if let Some((nominal, copula)) = copular_frame(resource, context) {
        return StructureSelection::CopularFrame { nominal, copula };
    }
    let has_whole_nominal = evidence
        .units
        .all()
        .iter()
        .any(|unit| unit.evidence == StructuralEvidence::Whole && unit.pos.is_nominal());
    let has_exact_whole_nominal =
        has_exact_fine_pos(resource, context.current, DataFinePos::is_nominal);
    let previous_is_determiner = context.previous.is_some_and(|previous| {
        has_exact_fine_pos(resource, previous, |pos| pos == DataFinePos::Mm)
            && !has_exact_fine_pos(resource, previous, |pos| {
                matches!(pos, DataFinePos::Mag | DataFinePos::Maj)
            })
    });
    if context.current.ends_with('건')
        && evidence.has_whole(DataFinePos::Nng)
        && (next_starts_nominal
            || context.previous.is_some_and(|previous| {
                exact_analysis_ends_with_pos(resource, previous, |pos| pos == StructuralPos::ETM)
            }))
        && !context
            .next
            .and_then(|next| next.strip_suffix('건'))
            .is_some_and(|stem| has_exact_fine_pos(resource, stem, DataFinePos::is_predicate))
        && !evidence.has_whole_predicate()
    {
        return if previous_is_determiner {
            StructureSelection::NominalWhole
        } else {
            StructureSelection::NominalOrAdverbWhole
        };
    }
    if has_whole_nominal
        && context.previous.is_some_and(|previous| {
            has_exact_fine_pos(resource, previous, |pos| pos == DataFinePos::Mm)
        })
        && exact_analysis_ends_with_pos(resource, context.current, |pos| pos == StructuralPos::NNBC)
        && !context.next.is_some_and(|next| {
            let (anchor, state) = if next.starts_with("있었") {
                ("있었", crate::ContinuationState::Past)
            } else {
                ("있", crate::ContinuationState::Eu)
            };
            next.strip_prefix(anchor).is_some_and(|tail| {
                (tail == "다"
                    || crate::verify_predicate_continuation(
                        state,
                        crate::PredicatePos::AuxiliaryVerb,
                        anchor,
                        tail,
                    )
                    .is_some_and(|matched| matched.consumed_bytes == tail.len()))
                    && has_exact_sequence(
                        resource,
                        context.current,
                        &[StructuralPos::VV, StructuralPos::EC],
                    )
                    && has_exact_sequence(resource, "있", &[StructuralPos::VX])
            })
        })
    {
        return StructureSelection::NominalWhole;
    }
    if evidence.has_whole(DataFinePos::Nnp)
        && !evidence.has_whole(DataFinePos::Nng)
        && evidence.has_whole_predicate()
        && context.next.is_some_and(|next| {
            has_unambiguous_proper_name(resource, next)
                && (!evidence.adnominal_ends.contains(&context.current.len())
                    || !nominal_particle_hosts(resource, next).iter().any(|host| {
                        has_exact_sequence(resource, &next[host.clone()], &[StructuralPos::NNG])
                    }))
        })
    {
        if context.previous.is_some_and(|previous| {
            has_complete_object_phrase(resource, previous)
                || previous.strip_suffix("까지").is_some_and(|host| {
                    complete_nominal_host(resource, host)
                        && has_exact_sequence(resource, "까지", &[StructuralPos::JX])
                })
        }) {
            let mut adnominal = false;
            resource.common_prefix_positions(context.current.as_bytes(), |length, positions| {
                adnominal |= length == context.current.len()
                    && matches!(
                        positions,
                        [StructuralPos::VV, prefinals @ .., StructuralPos::ETM]
                            if prefinals.iter().all(|pos| *pos == StructuralPos::EP)
                    );
            });
            if adnominal {
                return StructureSelection::ProperNameOrAdnominal {
                    only_adnominal: false,
                };
            }
        }
        return StructureSelection::NominalWhole;
    }
    if evidence.adnominal_ends.contains(&context.current.len())
        && evidence.has_whole(DataFinePos::Vv)
        && evidence.has_whole(DataFinePos::Va)
        && !context
            .next
            .is_some_and(|next| has_adnominal_result_complement(resource, next))
        && context
            .previous
            .is_some_and(|previous| has_complete_object_phrase(resource, previous))
    {
        return StructureSelection::VerbAdnominal;
    }
    let current_modifies_next_nominal = next_starts_nominal && !evidence.adnominal_ends.is_empty();
    if has_whole_nominal
        && evidence.adnominal_ends.contains(&context.current.len())
        && let Some(next) = context.next
    {
        if evidence.has_whole(DataFinePos::Nng)
            && context
                .previous
                .is_some_and(|previous| has_unambiguous_proper_name(resource, previous))
            && has_verb_nominalization(resource, next)
        {
            return StructureSelection::NominalWhole;
        }
        if !evidence.has_whole_predicate()
            && has_exact_fine_pos(resource, next, |pos| {
                matches!(pos, DataFinePos::Mag | DataFinePos::Maj)
            })
            && has_auxiliary_adnominal_split(resource, context.current)
        {
            return if has_exact_fine_pos(resource, next, |pos| {
                pos.is_nominal() || pos == DataFinePos::Mm
            }) {
                StructureSelection::NominalOrContinuedPredicate
            } else {
                StructureSelection::NominalWhole
            };
        }
    }
    if has_whole_nominal
        && evidence.has_whole(DataFinePos::Mag)
        && !next_starts_nominal
        && exact_analysis_ends_with_pos(resource, context.current, |pos| pos == StructuralPos::ETM)
        && !exact_analysis_ends_with_pos(resource, context.current, |pos| {
            matches!(pos, StructuralPos::EC | StructuralPos::EF)
        })
        && context
            .next
            .is_some_and(|next| complete_predicate_ending_path(resource, next))
    {
        return StructureSelection::NominalOrAdverbWhole;
    }
    let connective_ji_before_nominal = (has_whole_nominal || has_exact_whole_nominal)
        && (next_is_unambiguous_nominal
            || (context.current.ends_with('치')
                && context
                    .next
                    .is_some_and(|next| has_complete_object_phrase(resource, next))))
        && ((context.current.ends_with('지')
            && exact_analysis_ends_with_pos(resource, context.current, |pos| {
                pos == StructuralPos::EC
            }))
            || complete_predicate_connective_ji_path(resource, context.current));
    if previous_is_determiner
        && has_whole_nominal
        && !current_modifies_next_nominal
        && !(evidence.has_whole(DataFinePos::Mag)
            && context.previous.is_some_and(|previous| {
                has_exact_fine_pos(resource, previous, |pos| pos == DataFinePos::Nr)
                    || has_exact_sequence(
                        resource,
                        previous,
                        &[StructuralPos::NP, StructuralPos::JX],
                    )
            }))
    {
        return StructureSelection::DeterminedNominal;
    }
    if evidence.has_whole(DataFinePos::Mag)
        && particle_host.is_none()
        && context.next.is_some_and(|next| {
            exact_analysis_starts_with_pos(resource, next, StructuralPos::is_predicate_tag)
        })
        && has_copular_adnominal_split(resource, context.current)
    {
        return StructureSelection::Whole;
    }
    if let Some(previous) = context.previous
        && (exact_analysis_ends_with_pos(resource, previous, |pos| pos == StructuralPos::ETM)
            || adnominal_suffix_is_supported(resource, previous))
        && has_exact_fine_pos(resource, context.current, |pos| pos == DataFinePos::Nnb)
        && (!evidence.has_whole(DataFinePos::Mag)
            || (complete_predicate_adnominal_path(resource, previous)
                && !has_exact_fine_pos(resource, previous, DataFinePos::is_nominal)))
    {
        return StructureSelection::DependentNoun;
    }
    if !evidence.has_numeral_sequence {
        if let (Some(unit), Some(tail)) = (
            evidence.numeric_spans.first(),
            evidence.numeric_dependent_tail.as_ref(),
        ) {
            return StructureSelection::NumericUnitDependentNoun {
                unit: unit.clone(),
                tail: tail.clone(),
            };
        }
        if let Some(unit) = evidence.numeric_spans.first() {
            return StructureSelection::NumericUnit { unit: unit.clone() };
        }
    }
    let fallback = if let Some(host) = particle_host {
        let allow_components = false;
        let allow_whole_nominal_source_components =
            host != (0..context.current.len()) && evidence.has_whole_nominal_source_components;
        StructureSelection::NominalSpan {
            selected: host,
            allow_components,
            allow_whole_nominal_source_components,
            has_whole_adverb_or_adjective_connective: evidence.has_whole(DataFinePos::Mag)
                || evidence.has_whole(DataFinePos::Maj)
                || has_exact_sequence(
                    resource,
                    context.current,
                    &[StructuralPos::VA, StructuralPos::EC],
                ),
        }
    } else {
        let graph_nominal_host = evidence.complete_nominal_particle_host.clone().or_else(|| {
            let mut whole_positions = evidence
                .units
                .starting_at(0)
                .iter()
                .filter(|unit| unit.evidence == StructuralEvidence::Whole)
                .map(|unit| unit.pos);
            let nominal = |pos| matches!(pos, DataFinePos::Nng | DataFinePos::Nnp);
            (whole_positions.next().is_some_and(nominal) && whole_positions.all(nominal))
                .then_some(0..context.current.len())
        });
        StructureSelection::RuntimeCompatible { graph_nominal_host }
    };
    let fallback = if next_starts_nominal && !evidence.adnominal_derivation_suffix_starts.is_empty()
    {
        StructureSelection::AdnominalDerivation {
            fallback: Box::new(fallback),
        }
    } else {
        fallback
    };
    let fallback = if evidence.has_numeral_sequence {
        StructureSelection::NumeralSequence {
            fallback: Box::new(fallback),
        }
    } else {
        fallback
    };
    if connective_ji_before_nominal {
        StructureSelection::ConnectiveJiNominalFrame {
            fallback: Box::new(fallback),
        }
    } else if context.current.ends_with('려')
        && evidence.has_whole(DataFinePos::Vv)
        && context
            .next
            .and_then(|next| next.strip_suffix('게'))
            .is_some_and(|stem| {
                !stem.is_empty()
                    && has_exact_sequence(resource, stem, &[StructuralPos::VV])
                    && has_exact_sequence(resource, "게", &[StructuralPos::EC])
            })
        && has_exact_sequence(
            resource,
            context.current,
            &[StructuralPos::VV, StructuralPos::EC],
        )
    {
        StructureSelection::SourceAlignedConnective {
            fallback: Box::new(fallback),
        }
    } else {
        fallback
    }
}
