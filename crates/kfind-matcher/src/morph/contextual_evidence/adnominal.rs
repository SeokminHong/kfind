use std::ops::Range;

use kfind_data::ComponentPos;
use kfind_morph::{
    AdnominalRival, LocalSyntax, LocalSyntaxEvidence, LocalSyntaxRole, SyntaxRelation,
};

/// A complete predicate tail conflicts with an adnominal origin if the tail
/// provides no nominal host and the target has a construction of its own.
pub(super) fn lacks_required_head(
    syntax: &LocalSyntax<'_>,
    text: &str,
    target: &Range<usize>,
    rival: AdnominalRival,
) -> bool {
    let adjacent = |left: usize, right: usize| {
        left < right && text[left..right].chars().all(char::is_whitespace)
    };
    let right = |span: &Range<usize>| span.start >= target.end;
    if !syntax.can_test_adnominal_head(target.end) {
        return false;
    }

    let has_adverb = rival == AdnominalRival::NominalOrAdverb
        && syntax
            .paths
            .iter()
            .any(|path| path.token == *target && path.is_lexical_adverb());
    let is_case = |relation| {
        matches!(
            relation,
            SyntaxRelation::NominativePredicate | SyntaxRelation::AccusativePredicate
        )
    };
    let supported = |evidence| evidence == LocalSyntaxEvidence::MorphologySupported;
    let determiner = syntax.relations.iter().any(|edge| {
        edge.relation == SyntaxRelation::DeterminerHead
            && supported(edge.evidence)
            && edge.through.is_empty()
            && syntax.paths[edge.right].token == *target
            && adjacent(syntax.paths[edge.left].token.end, target.start)
    });
    let direct_case = syntax.relations.iter().filter(|edge| {
        is_case(edge.relation)
            && supported(edge.evidence)
            && edge.through.is_empty()
            && syntax.paths[edge.left].token == *target
            && adjacent(target.end, syntax.paths[edge.right].token.start)
    });
    if !has_adverb && !determiner && direct_case.clone().next().is_none() {
        return false;
    }

    let mut closed = vec![false; syntax.paths.len()];
    let end = text.trim_end().len();
    // A chain uses the very same path at each shared endpoint.
    for (index, path) in syntax
        .paths
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, path)| right(&path.token))
    {
        closed[index] = path.token.end == end
            && matches!(
                path.role,
                LocalSyntaxRole::Final | LocalSyntaxRole::Auxiliary
            )
            && path
                .records
                .last()
                .is_some_and(|(_, record)| record.positions().last() == Some(&ComponentPos::EF))
            || syntax.relations.iter().any(|edge| {
                edge.left == index
                    && supported(edge.evidence)
                    && edge.through.is_empty()
                    && matches!(
                        edge.relation,
                        SyntaxRelation::GoAuxiliary
                            | SyntaxRelation::NegativeAuxiliary
                            | SyntaxRelation::ResultStateAuxiliary
                            | SyntaxRelation::VowelAuxiliary
                    )
                    && closed[edge.right]
                    && adjacent(path.token.end, syntax.paths[edge.right].token.start)
            });
    }
    (has_adverb || determiner)
        && syntax.paths.iter().zip(&closed).any(|(path, closed)| {
            *closed && path.token.start >= target.end && adjacent(target.end, path.token.start)
        })
        || direct_case.clone().any(|edge| closed[edge.right])
}
