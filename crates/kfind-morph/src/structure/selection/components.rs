use crate::structure::StructuralEvidence;
use crate::structure::evidence::{TokenEvidence, minimum_unit_path};
use crate::structure::graph::Unit;
use crate::structure::lexical::has_grammatical_particle_chain;
use crate::structure::paths::predicate::PredicateComponent;
use crate::{CandidateSpans, MorphContinuation, QueryMorphPattern};
use kfind_data::{ComponentPos as StructuralPos, ComponentResource, DataFinePos};
use std::ops::Range;
use std::sync::OnceLock;

const NIKL_ATTACHED_NOMINAL_SUFFIXES: &str =
    include_str!("../../../../../data/rules/nikl-attached-nominal-suffixes.tsv");
const UNSEGMENTED_NOMINAL_HEADS: &[&str] =
    include!("../../../../../data/rules/attested-unsegmented-nominal-heads.rs");

pub(super) fn starts_aligned_spaced_nominal(
    resource: &ComponentResource,
    first: &str,
    next: &str,
) -> bool {
    let text = format!("{first} {next}");
    let mut matched = false;
    resource.common_prefix_analysis_refs(text.as_bytes(), |end, analysis| {
        if !matched
            && end > first.len() + 1
            && matches!(
                analysis.positions(),
                [StructuralPos::NNG | StructuralPos::NNP]
            )
            && analysis
                .components()
                .next()
                .is_some_and(|part| part.span == (0..first.len()) && part.pos == "NNG")
        {
            let (word, tail) = text.split_at(end);
            matched = tail.is_empty() || has_grammatical_particle_chain(word, tail);
        }
    });
    matched
}

pub(super) fn is_inside_unsegmented_nominal(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    text: &str,
    evidence: &TokenEvidence,
) -> bool {
    if !pattern.fine_pos.is_nominal() {
        return false;
    }
    UNSEGMENTED_NOMINAL_HEADS.iter().any(|&noun| {
        let host = spans.token.start..spans.token.start + noun.len();
        spans.core != host
            && spans.core.start >= host.start
            && spans.core.end <= host.end
            && text.get(host.clone()) == Some(noun)
            && evidence
                .units
                .starting_at(host.start)
                .iter()
                .any(|unit| unit.span == host && unit.aligned_pos && unit.pos == DataFinePos::Nng)
            && (host == spans.token
                || evidence.nominal_particle_hosts.contains(&host)
                || evidence.complete_nominal_particle_host.as_ref() == Some(&host)
                || evidence.runtime_nominal_derivation_spans.contains(&host))
    })
}

pub(in crate::structure) fn compound_predicate_component_is_supported(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    evidence: &TokenEvidence,
) -> bool {
    matches!(pattern.continuation, MorphContinuation::Predicate { .. })
        && !evidence.has_whole_modifier()
        && spans.core.start > spans.token.start
        && spans.consumed.start == spans.core.start
        && spans.consumed.end == spans.token.end
        && evidence
            .compound_predicate_components
            .binary_search(&PredicateComponent {
                start: spans.core.start,
                end: spans.core.end,
                pos: pattern.fine_pos,
            })
            .is_ok()
}

pub(in crate::structure) fn component_is_shadowed_by_predicate(
    support: StructuralEvidence,
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    evidence: &TokenEvidence,
) -> bool {
    let runtime_adverb = support == StructuralEvidence::RuntimeComponent
        && matches!(pattern.fine_pos, DataFinePos::Mag | DataFinePos::Maj);
    let modifier_inside_derived_nominal = (pattern.fine_pos == DataFinePos::Mm || runtime_adverb)
        && evidence
            .runtime_nominal_derivation_spans
            .iter()
            .any(|nominal| nominal.start == spans.core.start && nominal.end > spans.core.end);
    if modifier_inside_derived_nominal {
        return true;
    }

    let unsupported_runtime_component = support == StructuralEvidence::RuntimeComponent
        && ((pattern.fine_pos.is_nominal() && pattern.lexical_form.as_ref() == "못")
            || (matches!(pattern.fine_pos, DataFinePos::Nng | DataFinePos::Nnp)
                && pattern.lexical_form.chars().count() == 1))
        && evidence
            .runtime_nominal_derivation_spans
            .contains(&spans.core);
    let source_backed_nonderivational_nominal = support == StructuralEvidence::SourceComponent
        && pattern.fine_pos.is_nominal()
        && pattern.lexical_form.as_ref() == "못";
    let bare_adverb_prefix =
        runtime_adverb && spans.consumed.end == spans.core.end && spans.core.end < spans.token.end;
    (unsupported_runtime_component || source_backed_nonderivational_nominal || runtime_adverb)
        && evidence.leading_predicate_spans.iter().any(|predicate| {
            predicate.start == spans.core.start
                && (predicate.end > spans.core.end
                    || (bare_adverb_prefix && predicate.end == spans.core.end))
        })
}

pub(in crate::structure) fn nominal_component_is_supported(
    allow_components: bool,
    support: StructuralEvidence,
    spans: &CandidateSpans,
    selected: &Range<usize>,
    evidence: &TokenEvidence,
    pos: DataFinePos,
    lexical_form: &str,
) -> bool {
    if allow_components {
        return true;
    }
    let core = &spans.core;
    match support {
        StructuralEvidence::SourceComponent => {
            ((core.start == selected.start
                || core.end < selected.end
                || spans.consumed.end == spans.token.end)
                && evidence.has_unambiguous_nominal_source_component(selected, core, pos))
                || nominal_source_component_is_on_preferred_path(core, selected, evidence)
        }
        StructuralEvidence::RuntimeComponent => {
            lexical_form.chars().count() > 1
                && nominal_component_is_on_preferred_path(core, selected, evidence)
        }
        StructuralEvidence::Whole => false,
    }
}

pub(super) fn nominal_prefix_is_shadowed_by_predicate(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    text: &str,
    evidence: &TokenEvidence,
) -> bool {
    matches!(
        pattern.fine_pos,
        DataFinePos::Nng | DataFinePos::Nnp | DataFinePos::Nnb
    ) && matches!(pattern.continuation, MorphContinuation::NominalParticles)
        && spans.core.start == spans.token.start
        && spans.consumed.end < spans.token.end
        && pattern.lexical_form.chars().count() == 1
        && evidence
            .leading_predicate_spans
            .iter()
            .any(|stem| stem.end >= spans.core.end)
        && !evidence.has_nominal_source_component(&spans.core)
        && !(evidence
            .runtime_nominal_derivation_spans
            .contains(&spans.core)
            && evidence
                .derivational_suffix_starts
                .binary_search(&spans.core.end)
                .is_ok())
        && !evidence.has_nominal_copula_host(&spans.core)
        && !has_nominal_copula_tail(text, &spans.core, spans.token.end, evidence)
}

pub(super) fn has_nominal_copula_tail(
    text: &str,
    host: &Range<usize>,
    end: usize,
    evidence: &TokenEvidence,
) -> bool {
    let tail = &text[host.end..end];
    let Some(last) = text[host.clone()].chars().next_back() else {
        return false;
    };
    let verifies = |ending| {
        (ending == "고" && !crate::hangul::has_final(last))
            || crate::verify_copula_surface_after_nominal(last, ending)
    };
    verifies(tail)
        || tail.char_indices().skip(1).any(|(offset, _)| {
            let split = host.end + offset;
            evidence
                .units
                .starting_at(split)
                .iter()
                .any(|unit| unit.aligned_pos && unit.pos.is_particle())
                && verifies(&tail[..offset])
                && has_grammatical_particle_chain(&text[host.start..split], &tail[offset..])
        })
}

fn nominal_component_is_on_preferred_path(
    core: &Range<usize>,
    selected: &Range<usize>,
    evidence: &TokenEvidence,
) -> bool {
    component_is_on_preferred_path(core, selected, evidence, |unit| {
        unit.pos.is_nominal() && unit.span != *selected
    })
}

fn nominal_source_component_is_on_preferred_path(
    core: &Range<usize>,
    selected: &Range<usize>,
    evidence: &TokenEvidence,
) -> bool {
    component_is_on_preferred_path(core, selected, evidence, |unit| unit.pos.is_nominal())
}

pub(in crate::structure) fn has_grammatical_particle_component(
    core: &Range<usize>,
    host: &Range<usize>,
    text: &str,
    evidence: &TokenEvidence,
) -> bool {
    evidence
        .units
        .starting_at(core.start)
        .iter()
        .any(|unit| unit.span == *core && unit.pos.is_particle())
        && has_grammatical_particle_chain(&text[host.clone()], &text[core.clone()])
}

pub(in crate::structure) fn modifier_led_nominal_component_is_on_preferred_path(
    core: &Range<usize>,
    selected: &Range<usize>,
    text: &str,
    evidence: &TokenEvidence,
) -> bool {
    if core.start == selected.start {
        return false;
    }
    let direct_modifier = selected.start..core.start;
    let mut has_leading_modifier = false;
    for unit in evidence.units.all() {
        if unit.span == *selected
            && (unit.evidence == StructuralEvidence::Whole
                || (unit.pos.is_nominal()
                    && unit.aligned_pos
                    && (core.end < selected.end
                        || (!evidence.numeric_spans.contains(&direct_modifier)
                            && !evidence.has_nominal_source_component(core)))))
        {
            return false;
        }
        has_leading_modifier |= unit.pos == DataFinePos::Mm
            && unit.span.start == selected.start
            && matches!(
                unit.evidence,
                StructuralEvidence::SourceComponent | StructuralEvidence::RuntimeComponent
            );
    }
    if !has_leading_modifier {
        return false;
    }
    let single_syllable_direct_modifier = core.end == selected.end
        && evidence.units.all().iter().any(|unit| {
            unit.pos == DataFinePos::Mm
                && unit.span == direct_modifier
                && text
                    .get(unit.span.clone())
                    .is_some_and(|surface| surface.chars().count() == 1)
        });
    if single_syllable_direct_modifier
        && !evidence.units.all().iter().any(|unit| {
            unit.pos == DataFinePos::Nr
                && unit.span == direct_modifier
                && matches!(
                    unit.evidence,
                    StructuralEvidence::SourceComponent | StructuralEvidence::RuntimeComponent
                )
        })
    {
        return false;
    }
    component_is_on_preferred_path(core, selected, evidence, |unit| {
        (unit.pos == DataFinePos::Mm && unit.span.start == selected.start)
            || (matches!(
                unit.pos,
                DataFinePos::Nng | DataFinePos::Nnp | DataFinePos::Nnb
            ) && unit.span.start > selected.start)
    })
}

fn component_is_on_preferred_path(
    core: &Range<usize>,
    selected: &Range<usize>,
    evidence: &TokenEvidence,
    accepts: impl Copy + Fn(&Unit) -> bool,
) -> bool {
    evidence
        .units
        .contains_on_preferred_path(core, selected, accepts)
}

pub(in crate::structure) fn runtime_nominal_component_is_supported(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    evidence: &TokenEvidence,
    graph_nominal_host: Option<&Range<usize>>,
) -> bool {
    let Some(host) = graph_nominal_host else {
        return !(matches!(
            pattern.fine_pos,
            DataFinePos::Nng | DataFinePos::Nnp | DataFinePos::Nnb
        ) && spans.core == spans.consumed
            && spans.core.start > spans.token.start
            && !evidence.has_numeral_sequence
            && evidence.has_whole(DataFinePos::Maj));
    };
    if !pattern.fine_pos.is_nominal()
        || spans.core == *host
        || spans.core.start < host.start
        || spans.core.end > host.end
    {
        return true;
    }
    if proper_noun_dependent_noun_frame(pattern, spans, host, evidence) {
        return true;
    }
    if attached_nominal_suffix_is_supported(pattern, spans, evidence) {
        return true;
    }
    if *host == spans.token
        && spans.core.end == host.end
        && matches!(pattern.fine_pos, DataFinePos::Nng | DataFinePos::Nnp)
        && evidence.units.all().iter().any(|unit| {
            unit.evidence == StructuralEvidence::RuntimeComponent
                && unit.span == (host.start..spans.core.start)
                && matches!(unit.pos, DataFinePos::Nng | DataFinePos::Nnp)
        })
        && evidence.units.all().iter().any(|unit| {
            unit.evidence == StructuralEvidence::RuntimeComponent
                && unit.span == spans.core
                && unit.pos == pattern.fine_pos
        })
    {
        return true;
    }
    if spans.core.start == host.start && pattern.lexical_form.chars().count() > 1 {
        return true;
    }
    pattern.lexical_form.chars().count() > 1
        && nominal_component_is_on_preferred_path(&spans.core, host, evidence)
}

pub(super) fn unaligned_nominal_prefix_is_inside_noun(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    text: &str,
    evidence: &TokenEvidence,
) -> bool {
    if !matches!(
        pattern.fine_pos,
        DataFinePos::Nng | DataFinePos::Nnp | DataFinePos::Nnb | DataFinePos::Np
    ) || spans.core.start != spans.token.start
        || spans.core != spans.consumed
        || spans.core.end == spans.token.end
    {
        return false;
    }

    let leading = evidence.units.starting_at(spans.token.start);
    if pattern.fine_pos == DataFinePos::Np {
        if !evidence
            .leading_predicate_spans
            .iter()
            .any(|part| part.end > spans.core.end)
            && !evidence.has_whole_nominal_source_component(&spans.core, DataFinePos::Np)
            && leading.iter().any(|unit| {
                unit.pos == DataFinePos::Nng
                    && unit.aligned_pos
                    && unit.span.end > spans.core.end
                    && (unit.span.end == spans.token.end
                        || evidence.nominal_particle_hosts.contains(&unit.span)
                        || has_nominal_copula_tail(text, &unit.span, spans.token.end, evidence)
                        || evidence.has_whole_nominal_path
                            && !(evidence.has_adnominal_ending_at(spans.token.end)
                                && evidence
                                    .units
                                    .starting_at(unit.span.end)
                                    .iter()
                                    .any(|tail| {
                                        tail.span.end == spans.token.end && tail.pos.is_predicate()
                                    }))
                            && evidence.units.contains_on_preferred_path(
                                &unit.span,
                                &spans.token,
                                |part| part.pos.is_nominal(),
                            ))
            })
            && !has_nominal_copula_tail(text, &spans.core, spans.token.end, evidence)
        {
            return true;
        }
        if !evidence.leading_predicate_spans.is_empty() {
            return false;
        }
    }
    let is_proper_host = |host: &Range<usize>| {
        if spans.core.end >= host.end {
            return false;
        }
        let mut positions = leading
            .iter()
            .filter(|unit| unit.span == *host && unit.aligned_pos)
            .map(|unit| unit.pos);
        positions.next() == Some(DataFinePos::Nnp) && positions.all(|pos| pos == DataFinePos::Nnp)
    };
    is_proper_host(&spans.token)
        || evidence
            .nominal_particle_hosts
            .last()
            .or(evidence.complete_nominal_particle_host.as_ref())
            .is_some_and(is_proper_host)
}

pub(in crate::structure) fn proper_noun_dependent_noun_frame(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    host: &Range<usize>,
    evidence: &TokenEvidence,
) -> bool {
    pattern.fine_pos == DataFinePos::Nnb
        && evidence.has_complete_path
        && pattern.lexical_form.chars().count() == 1
        && matches!(pattern.continuation, MorphContinuation::NominalParticles)
        && spans.core.end == host.end
        && spans.consumed.end > spans.core.end
        && (matches!(
            pattern.lexical_form.as_ref(),
            "공" | "군" | "님" | "씨" | "양" | "옹"
        ) || (evidence.has_nominal_source_component(&spans.core)
            && evidence.units.starting_at(host.start).iter().any(|unit| {
                unit.span == *host
                    && unit.pos == DataFinePos::Nng
                    && unit.evidence != StructuralEvidence::SourceComponent
            }))
            || !evidence.units.starting_at(host.start).iter().any(|unit| {
                unit.span == *host
                    && matches!(unit.pos, DataFinePos::Nng | DataFinePos::Nnp)
                    && unit.evidence != StructuralEvidence::SourceComponent
            }))
        && evidence.units.all().iter().any(|unit| {
            unit.pos == DataFinePos::Nnp
                && unit.span.start == host.start
                && unit.span.end == spans.core.start
                && unit.span.len() > spans.core.len()
        })
        && evidence.units.all().iter().any(|unit| {
            unit.pos.is_particle()
                && unit.span.start == spans.core.end
                && unit.span.end <= spans.consumed.end
        })
}

pub(in crate::structure) fn attached_nominal_suffix_is_supported(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    evidence: &TokenEvidence,
) -> bool {
    let nominal_host = spans.token.start..spans.core.end;
    pattern.fine_pos == DataFinePos::Nng
        && pattern.lexical_form.chars().count() == 1
        && matches!(pattern.continuation, MorphContinuation::NominalParticles)
        && evidence.has_complete_path
        && spans.core.start > spans.token.start
        && spans.consumed.end == spans.token.end
        && spans.consumed.end > spans.core.end
        && !evidence.units.all().iter().any(|unit| {
            unit.span == nominal_host && unit.evidence != StructuralEvidence::SourceComponent
        })
        && is_nikl_attached_nominal_suffix(&pattern.lexical_form)
        && minimum_unit_path(
            &(spans.token.start..spans.core.start),
            evidence,
            DataFinePos::is_nominal,
        )
        .is_some()
        && minimum_unit_path(
            &(spans.core.end..spans.consumed.end),
            evidence,
            DataFinePos::is_particle,
        )
        .is_some()
}

fn is_nikl_attached_nominal_suffix(lexical_form: &str) -> bool {
    static SURFACES: OnceLock<Box<[&'static str]>> = OnceLock::new();
    let surfaces = SURFACES.get_or_init(|| {
        let mut surfaces = NIKL_ATTACHED_NOMINAL_SUFFIXES
            .lines()
            .skip(1)
            .filter_map(|line| line.split_once('\t').map(|(surface, _)| surface))
            .filter(|surface| !surface.is_empty())
            .collect::<Vec<_>>();
        surfaces.sort_unstable();
        surfaces.dedup();
        surfaces.into_boxed_slice()
    });
    surfaces.binary_search(&lexical_form).is_ok()
}
