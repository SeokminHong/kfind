use std::ops::Range;

use kfind_data::ComponentPos;
use kfind_morph::{LocalSyntaxEvidence, SyntaxRelation};

use super::ContextualSentence;

/// The role supported by the selected auxiliary's ending.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContextualPredicateEnding {
    Final,
    Connective,
    Adnominal,
    Unresolved,
}

/// A lexical predicate and auxiliary path in the original source.
/// Arguments and frame support belong to the enclosing lexical alternative.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContextualCompoundPredicate {
    pub relation: SyntaxRelation,
    pub evidence: LocalSyntaxEvidence,
    pub host: Range<usize>,
    pub auxiliary: Range<usize>,
    pub ending: ContextualPredicateEnding,
}

pub(super) fn observations(
    sentence: &ContextualSentence<'_, '_>,
    host: usize,
) -> Vec<ContextualCompoundPredicate> {
    let syntax = &sentence.syntax;
    let original = |index: usize| {
        sentence
            .window
            .original_span(syntax.paths[index].token.clone())
    };
    let mut compounds = Vec::new();
    for link in syntax.relations.iter().filter(|edge| {
        edge.left == host
            && matches!(
                edge.evidence,
                LocalSyntaxEvidence::MorphologySupported
                    | LocalSyntaxEvidence::UnresolvedConnectiveEnding
                    | LocalSyntaxEvidence::UnresolvedNegativeHost
            )
            && matches!(
                edge.relation,
                SyntaxRelation::GoAuxiliary
                    | SyntaxRelation::ResultStateAuxiliary
                    | SyntaxRelation::VowelAuxiliary
                    | SyntaxRelation::NegativeAuxiliary
            )
    }) {
        let (Some(host), Some(auxiliary)) = (original(host), original(link.right)) else {
            continue;
        };
        let last = syntax.paths[link.right]
            .records
            .last()
            .and_then(|(_, record)| record.positions().last())
            .copied();
        let ending = match last {
            Some(ComponentPos::EF) => ContextualPredicateEnding::Final,
            Some(ComponentPos::EC) => ContextualPredicateEnding::Connective,
            Some(ComponentPos::ETM)
                if syntax.relations.iter().any(|edge| {
                    edge.left == link.right
                        && edge.evidence == LocalSyntaxEvidence::MorphologySupported
                        && edge.relation == SyntaxRelation::AdnominalHead
                }) =>
            {
                ContextualPredicateEnding::Adnominal
            }
            _ => ContextualPredicateEnding::Unresolved,
        };
        let compound = ContextualCompoundPredicate {
            relation: link.relation,
            evidence: link.evidence,
            host,
            auxiliary,
            ending,
        };
        if !compounds.contains(&compound) {
            compounds.push(compound);
        }
    }
    compounds
}
