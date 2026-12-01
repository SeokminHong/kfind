use super::ConstraintResolver;
use super::lexical::{
    complete_connective_path, derived_inflected_path, has_grammatical_particle_chain,
    predicate_inflected_path,
};
use crate::hangul::{JONG_NIEUN, JONG_RIEUL, decompose_syllable};
use kfind_data::ComponentPos;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyntaxRelation {
    AdnominalHead,
    GenitiveHead,
    DeterminerHead,
    CountedUnit,
    NominativePredicate,
    AccusativePredicate,
    GoAuxiliary,
    ResultStateAuxiliary,
    VowelAuxiliary,
}

/// Positive evidence from two adjacent NFC token views. Several relations may
/// be supported, and absence of a relation does not establish a violation.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AdjacentSyntaxEvidence {
    pub left_independent_final: bool,
    pub left_connective: bool,
    pub left_clause_boundary: bool,
    pub right_independent_final: bool,
    pub right_auxiliary_final: bool,
    pub relations: Vec<SyntaxRelation>,
}

pub(super) fn has_adnominal_final(text: &str) -> bool {
    text.chars()
        .next_back()
        .and_then(decompose_syllable)
        .is_some_and(|syllable| matches!(syllable.jongseong, JONG_NIEUN | JONG_RIEUL))
}

impl ConstraintResolver {
    /// Observes morphology-backed relations without selecting a clause parse.
    /// The caller supplies bounded NFC token views, their original separator,
    /// and retains the mapping from those views to the source text.
    #[must_use]
    pub fn observe_adjacent_syntax(
        &self,
        left: &str,
        separator: &str,
        right: &str,
    ) -> AdjacentSyntaxEvidence {
        let (left_independent_final, _) = self.final_predicate_paths(left);
        let (right_independent_final, right_auxiliary_final) = self.final_predicate_paths(right);
        let left_connective = complete_connective_path(&self.resource, left);
        let left_clause_boundary = left_independent_final
            && (!left_connective
                || separator
                    .trim_start()
                    .starts_with(['.', '?', '!', '。', '？', '！']));
        let mut evidence = AdjacentSyntaxEvidence {
            left_independent_final,
            left_connective,
            left_clause_boundary,
            right_independent_final,
            right_auxiliary_final,
            relations: Vec::new(),
        };
        if left.is_empty()
            || right.is_empty()
            || separator.is_empty()
            || !separator.chars().all(|character| {
                character.is_whitespace()
                    && !matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}')
            })
        {
            return evidence;
        }
        if self.has_attested_nominal_with_verified_particles(right) {
            if has_adnominal_final(left) && self.has_predicate_adnominal_analysis(left) {
                evidence.relations.push(SyntaxRelation::AdnominalHead);
            }
            if left.strip_suffix('의').is_some_and(|host| {
                self.has_complete_nominal_surface(host)
                    && has_grammatical_particle_chain(host, "의")
            }) {
                evidence.relations.push(SyntaxRelation::GenitiveHead);
            }
            if self.has_whole_determiner(left) {
                evidence.relations.push(SyntaxRelation::DeterminerHead);
            }
        }
        if self.has_inflected_counted_unit(left, right) {
            evidence.relations.push(SyntaxRelation::CountedUnit);
        }
        if evidence.right_independent_final {
            if self.has_subject_marked_nominal(left) {
                evidence.relations.push(SyntaxRelation::NominativePredicate);
            }
            if self.has_object_marked_nominal(left) {
                evidence.relations.push(SyntaxRelation::AccusativePredicate);
            }
        }
        evidence
            .relations
            .extend(self.auxiliary_relation(left, right));
        evidence
    }

    pub(super) fn auxiliary_relation(&self, left: &str, right: &str) -> Option<SyntaxRelation> {
        let connective = |pos| pos == ComponentPos::EC;
        if left.ends_with('고')
            && self.has_go_auxiliary_form(right)
            && (predicate_inflected_path(
                &self.resource,
                left,
                |pos| pos == ComponentPos::VV,
                connective,
            ) || derived_inflected_path(
                &self.resource,
                left,
                |pos| pos == ComponentPos::XSV,
                connective,
            ))
        {
            Some(SyntaxRelation::GoAuxiliary)
        } else {
            self.has_result_state_auxiliary_frame(left, right)
                .then_some(SyntaxRelation::ResultStateAuxiliary)
        }
    }
}
