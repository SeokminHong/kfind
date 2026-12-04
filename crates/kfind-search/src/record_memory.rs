use kfind_matcher::structured::{
    AtomFragments, ProjectedAnalysis, ProjectedMatch, ProjectedPrecision, ProjectedRecovery,
};
use kfind_query::PhraseMatch;

use crate::{FileMatchEvidence, SearchRecord};

pub(super) fn retained_bytes(record: &SearchRecord) -> usize {
    let inline = size_of::<SearchRecord>();
    let (SearchRecord::Line(line) | SearchRecord::MatchBatch(line)) = record else {
        return inline;
    };
    inline
        + line.source.retained_bytes()
        + nested_bytes(&line.matches, phrase_bytes)
        + nested_bytes(&line.query_atom_indices, vector_bytes)
        + nested_bytes(&line.atom_fragments, |atoms| {
            nested_bytes(atoms, fragment_bytes)
        })
        + nested_bytes(&line.evidence, evidence_bytes)
}

pub(super) fn projected_bytes(matched: &ProjectedMatch) -> usize {
    size_of::<ProjectedMatch>()
        + phrase_bytes(&matched.routed.matched)
        + vector_bytes(&matched.routed.query_atom_indices)
        + vector_bytes(&matched.fragments)
        + nested_bytes(&matched.atoms, fragment_bytes)
        + nested_bytes(&matched.recoveries, recovery_bytes)
        + nested_bytes(&matched.precision, precision_bytes)
        + nested_bytes(&matched.alternatives, alternate_bytes)
}

fn vector_bytes<T>(values: &Vec<T>) -> usize {
    values.capacity() * size_of::<T>()
}

fn nested_bytes<T>(values: &Vec<T>, owned_bytes: impl FnMut(&T) -> usize) -> usize {
    vector_bytes(values) + values.iter().map(owned_bytes).sum::<usize>()
}

fn phrase_bytes(matched: &PhraseMatch) -> usize {
    nested_bytes(&matched.atoms, |atom| {
        nested_bytes(&atom.origins, |origin| {
            nested_bytes(&origin.rule_path, |rule| rule.owned_capacity())
        })
    })
}

fn fragment_bytes(fragments: &AtomFragments) -> usize {
    vector_bytes(&fragments.core) + vector_bytes(&fragments.token)
}

fn evidence_bytes(evidence: &FileMatchEvidence) -> usize {
    nested_bytes(&evidence.edits, recovery_bytes)
        + nested_bytes(&evidence.precision, precision_bytes)
        + nested_bytes(&evidence.alternatives, alternate_bytes)
}

fn recovery_bytes(recovery: &ProjectedRecovery) -> usize {
    vector_bytes(&recovery.supporting_rules)
        + recovery.observed.capacity()
        + recovery.corrected.capacity()
        + vector_bytes(&recovery.source_edits)
        + vector_bytes(&recovery.contextual_ranges)
        + recovery.construction.as_ref().map_or(0, |construction| {
            vector_bytes(&construction.anchor) + vector_bytes(&construction.analyzed)
        })
}

fn precision_bytes(precision: &ProjectedPrecision) -> usize {
    nested_bytes(&precision.alternatives, |alternative| {
        alternative
            .predicate
            .as_ref()
            .map_or(0, |predicate| predicate.len())
            + nested_bytes(&alternative.subjects, vector_bytes)
            + nested_bytes(&alternative.objects, vector_bytes)
    })
}

fn alternate_bytes(analysis: &ProjectedAnalysis) -> usize {
    phrase_bytes(&analysis.routed.matched)
        + vector_bytes(&analysis.routed.query_atom_indices)
        + vector_bytes(&analysis.fragments)
        + nested_bytes(&analysis.atoms, fragment_bytes)
        + nested_bytes(&analysis.recoveries, recovery_bytes)
        + nested_bytes(&analysis.precision, precision_bytes)
}
