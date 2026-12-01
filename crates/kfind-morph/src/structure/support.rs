use crate::structure::evidence::TokenEvidence;
use crate::structure::selection::components::compound_predicate_component_is_supported;
use crate::structure::selection::runtime::{
    attached_auxiliary_is_supported, composed_nominal_subpath, is_predicate_nominalization,
    nominal_derivation_before_predicate, query_nominal_particle_path,
};
use crate::structure::{ConstraintSupport, StructuralEvidence};
use crate::{CandidateSpans, MorphContinuation, QueryMorphPattern};
use kfind_data::DataFinePos;
use std::ops::Range;

pub(super) fn collect_pattern_supports(
    evidence: &TokenEvidence,
    spans: &CandidateSpans,
    patterns: &[QueryMorphPattern],
    graph_nominal_host: Option<&Range<usize>>,
) -> Vec<ConstraintSupport> {
    let mut supports = Vec::new();
    let core_is_grammatical_suffix = evidence.grammatical_nominal_suffixes.contains(&spans.core);
    for (pattern_index, pattern) in patterns.iter().enumerate() {
        let allows_runtime = pattern.component_capability.allows_runtime()
            && !(core_is_grammatical_suffix && pattern.fine_pos.is_nominal())
            && internal_predicate_has_join_evidence(pattern, spans, evidence);
        let support_start = supports.len();
        for unit in evidence.units.all() {
            if unit.span != spans.core || unit.pos != pattern.fine_pos {
                continue;
            }
            let allowed = match unit.evidence {
                StructuralEvidence::Whole => true,
                StructuralEvidence::SourceComponent => pattern.component_capability.allows_source(),
                StructuralEvidence::RuntimeComponent => allows_runtime,
            };
            if allowed {
                supports.push(ConstraintSupport {
                    pattern_index,
                    evidence: unit.evidence,
                });
            }
        }
        if supports.len() == support_start && is_predicate_nominalization(pattern) {
            for unit in evidence
                .units
                .all()
                .iter()
                .filter(|unit| unit.span == spans.anchor && unit.pos.is_nominal())
            {
                supports.push(ConstraintSupport {
                    pattern_index,
                    evidence: unit.evidence,
                });
            }
        }
        if supports.len() == support_start
            && allows_runtime
            && supports_runtime_pattern(pattern, spans, evidence, graph_nominal_host)
        {
            supports.push(ConstraintSupport {
                pattern_index,
                evidence: StructuralEvidence::RuntimeComponent,
            });
        }
    }
    supports
}

fn internal_predicate_has_join_evidence(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    evidence: &TokenEvidence,
) -> bool {
    let needs_join = matches!(
        pattern.fine_pos,
        DataFinePos::Vv | DataFinePos::Va | DataFinePos::Vx
    ) && matches!(pattern.continuation, MorphContinuation::Predicate { .. })
        && spans.token.start < spans.core.start
        && spans.core.start == spans.consumed.start
        && spans.consumed.end == spans.token.end
        && evidence.has_complete_path
        && ((spans.core.end < spans.consumed.end
            && evidence
                .inflected_predicate_ends
                .binary_search(&spans.core.start)
                .is_ok())
            || evidence
                .terminal_ending_positions
                .binary_search(&spans.core.start)
                .is_ok());
    !needs_join
        || compound_predicate_component_is_supported(pattern, spans, evidence)
        || attached_auxiliary_is_supported(pattern, spans, evidence)
}

fn requires_aligned_component_evidence(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    evidence: &TokenEvidence,
) -> bool {
    matches!(
        pattern.fine_pos,
        DataFinePos::Np | DataFinePos::Mm | DataFinePos::Mag | DataFinePos::Maj
    ) || (matches!(
        pattern.fine_pos,
        DataFinePos::Nng | DataFinePos::Nnp | DataFinePos::Nnb
    ) && evidence
        .runtime_nominal_derivation_spans
        .contains(&spans.core))
}

fn bare_dependent_noun_competes_with_suffix(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    evidence: &TokenEvidence,
) -> bool {
    pattern.fine_pos == DataFinePos::Nnb
        && spans.core.start > spans.token.start
        && spans.core.end == spans.token.end
        && spans.consumed == spans.core
        && !evidence.has_numeral_sequence
        && (evidence
            .leading_predicate_spans
            .iter()
            .any(|stem| stem.end <= spans.core.start)
            || evidence
                .complete_nominal_particle_host
                .as_ref()
                .is_some_and(|host| host.end == spans.core.start))
}

fn supports_runtime_pattern(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    evidence: &TokenEvidence,
    graph_nominal_host: Option<&Range<usize>>,
) -> bool {
    query_nominal_particle_path(pattern, spans)
        || composed_nominal_subpath(pattern, spans, evidence)
        || nominal_derivation_before_predicate(pattern, spans, evidence)
        || ((!requires_aligned_component_evidence(pattern, spans, evidence)
            || spans.core == spans.token)
            && evidence.runtime_spans.contains(&spans.core)
            && !bare_dependent_noun_competes_with_suffix(pattern, spans, evidence))
        || attached_auxiliary_is_supported(pattern, spans, evidence)
        || (pattern.fine_pos.is_nominal() && evidence.has_nominal_copula_host(&spans.core))
        || supports_complete_runtime_span(pattern, spans, evidence, graph_nominal_host)
        || (!evidence.has_complete_path
            && (spans.consumed == spans.token
                || matches!(pattern.continuation, MorphContinuation::Predicate { .. })))
}

fn supports_complete_runtime_span(
    pattern: &QueryMorphPattern,
    spans: &CandidateSpans,
    evidence: &TokenEvidence,
    graph_nominal_host: Option<&Range<usize>>,
) -> bool {
    match pattern.continuation {
        MorphContinuation::NominalParticles => {
            spans.core == spans.token
                || (pattern.fine_pos.is_nominal()
                    && graph_nominal_host == Some(&spans.core)
                    && spans.consumed == spans.token)
        }
        MorphContinuation::Predicate { .. } => {
            spans.consumed == spans.token
                && (spans.core.start == spans.token.start || evidence.has_whole(pattern.fine_pos))
        }
        _ => false,
    }
}
