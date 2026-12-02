use std::ops::Range;

use kfind_data::ComponentPos;
use kfind_morph::{LocalSyntaxEvidence, SyntaxRelation};

use super::{ContextualSentence, FrameSupport};

/// The role supported by the selected auxiliary's ending.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContextualPredicateEnding {
    Final,
    Connective,
    Adnominal,
    Unresolved,
}

/// A compatible lexical predicate and auxiliary path in the original source.
#[derive(Debug, Eq, PartialEq)]
pub struct ContextualCompoundPredicate {
    pub relation: SyntaxRelation,
    pub evidence: LocalSyntaxEvidence,
    pub host: Range<usize>,
    pub auxiliary: Range<usize>,
    pub ending: ContextualPredicateEnding,
    pub subjects: Vec<Range<usize>>,
    pub objects: Vec<Range<usize>>,
    pub frame_support: FrameSupport,
}

pub(super) fn observations(
    sentence: &ContextualSentence<'_, '_>,
    host: usize,
    [subjects, objects]: [&[Range<usize>]; 2],
    frame_support: FrameSupport,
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
        // Incoming arguments end at the host path. The forward auxiliary
        // relation shares that path and extends only to later tokens.
        let compound = ContextualCompoundPredicate {
            relation: link.relation,
            evidence: link.evidence,
            host,
            auxiliary,
            ending,
            subjects: subjects.to_vec(),
            objects: objects.to_vec(),
            frame_support,
        };
        if !compounds.contains(&compound) {
            compounds.push(compound);
        }
    }
    compounds
}
