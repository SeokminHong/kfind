use super::{
    ContextualAlternative, ContextualConstructionRequirement as Requirement,
    ContextualConstructionSupport as Support, ContextualDisposition, ContextualSentence,
    FrameSupport, adnominal, frame_support, predicate_identity,
};
use kfind_data::{DataFinePos, PredicateFrames};
use kfind_morph::{
    LocalPrecisionDemand, LocalSyntax, LocalSyntaxEvidence, LocalSyntaxRole, SyntaxRelation,
};
use kfind_query::VerifiedSpan;
use std::ops::Range;

pub(super) struct StructuralPreference {
    pub disposition: ContextualDisposition,
    pub requirement: Requirement,
    pub support: Support,
    pub anchor: usize,
}

pub(super) fn structural_preference(
    sentence: &ContextualSentence<'_, '_>,
    matched: &VerifiedSpan,
    normalized: &Range<usize>,
    demand: LocalPrecisionDemand,
) -> Option<StructuralPreference> {
    if !sentence.partial
        && demand.nominalization
        && let Some((support, anchor)) = nominal_phrase_supports_rival(&sentence.syntax, normalized)
    {
        return Some(StructuralPreference {
            disposition: ContextualDisposition::CompetingNominalAttribution,
            requirement: Requirement::NominalizedClause,
            support,
            anchor,
        });
    }
    if sentence.right_boundary_observed
        && let Some(rival) = demand.adnominal_head
        && let Some(token) = sentence.window.normalized_span(matched.token.clone())
        && let Some((support, anchor)) = adnominal::lacks_required_head(
            &sentence.syntax,
            sentence.window.normalized(),
            &token,
            rival,
        )
    {
        return Some(StructuralPreference {
            disposition: ContextualDisposition::CompetingStructure,
            requirement: Requirement::AdnominalHead,
            support,
            anchor,
        });
    }
    None
}

pub(super) fn nominal_phrase_supports_rival(
    syntax: &LocalSyntax<'_>,
    target: &Range<usize>,
) -> Option<(Support, usize)> {
    if syntax
        .paths
        .iter()
        .any(|path| path.predicate_nominalization_at(target))
    {
        return None;
    }
    let modifies_nominal = |relation| {
        matches!(
            relation,
            SyntaxRelation::AdnominalHead | SyntaxRelation::DeterminerHead
        )
    };
    let edge = syntax.relations.iter().find(|edge| {
        modifies_nominal(edge.relation)
            && edge.evidence == LocalSyntaxEvidence::MorphologySupported
            && edge.through.is_empty()
            && syntax.paths[edge.right].lexical_nominal_head_at(target)
            && !syntax.paths.iter().any(|path| {
                path.token == syntax.paths[edge.left].token
                    && matches!(
                        path.role,
                        LocalSyntaxRole::Subject | LocalSyntaxRole::Object
                    )
            })
            && !syntax.relations.iter().any(|other| {
                other.left == edge.left
                    && modifies_nominal(other.relation)
                    && syntax.paths[other.right].token != syntax.paths[edge.right].token
            })
    })?;
    let support = if edge.relation == SyntaxRelation::DeterminerHead {
        Support::DeterminerHead
    } else {
        Support::AdnominalHead
    };
    Some((support, edge.left))
}

pub(super) fn object_attribution_supports_rival(
    sentence: &ContextualSentence<'_, '_>,
    target: &Range<usize>,
    alternatives: &[ContextualAlternative],
    frames: Option<&PredicateFrames>,
) -> bool {
    let Some(frames) = frames else {
        return false;
    };
    let syntax = &sentence.syntax;
    let window = &sentence.window;
    let word = |index: usize| &syntax.paths[index].token;
    let at_target = |span: &Range<usize>| span.start <= target.start && target.end <= span.end;
    let alternatives = alternatives
        .iter()
        .filter(|candidate| candidate.role == LocalSyntaxRole::Final);
    let mut primary = alternatives
        .clone()
        .filter(|candidate| candidate.supports_query_origin == Some(true));
    let Some(query) = primary.next() else {
        return false;
    };
    let Some(identity) = query.predicate.as_ref() else {
        return false;
    };
    if identity.pos != DataFinePos::Va
        || primary.any(|candidate| {
            candidate.predicate.as_ref() != Some(identity) || !candidate.observed_objects.is_empty()
        })
        || !query.observed_objects.is_empty()
        || frame_support(Some(frames), Some(identity), false, true)
            != FrameSupport::ObservedCasesUnrecorded
        || frames
            .lookup(&identity.lemma, identity.pos)
            .iter()
            .flat_map(|sense| &sense.patterns)
            .any(|pattern| !pattern.unresolved.is_empty())
    {
        return false;
    }
    alternatives
        .filter(|candidate| {
            candidate.supports_query_origin == Some(false)
                && candidate
                    .predicate
                    .as_ref()
                    .is_some_and(|predicate| predicate.pos == DataFinePos::Vv)
                && candidate.frame_support == FrameSupport::ObservedCasesSupported
        })
        .any(|rival| {
            let [object] = rival.observed_objects.as_slice() else {
                return false;
            };
            let Some(object) = window.normalized_span(object.clone()) else {
                return false;
            };
            if syntax
                .unresolved_tokens
                .iter()
                .any(|span| span.start >= object.start && span.end <= target.end)
            {
                return false;
            }
            let nominal_objects = syntax.relations.iter().filter(|edge| {
                *word(edge.left) == object && edge.relation == SyntaxRelation::AccusativePredicate
            });
            if nominal_objects
                .clone()
                .any(|edge| !at_target(word(edge.right)))
            {
                return false;
            }
            nominal_objects.clone().any(|query_edge| {
                let path = &syntax.paths[query_edge.right];
                query_edge.evidence == LocalSyntaxEvidence::UnresolvedObjectGovernor
                    && path.role == LocalSyntaxRole::Final
                    && window.normalized()[path.token.end..].trim().is_empty()
                    && predicate_identity(path, window.normalized(), Some(frames)).as_ref()
                        == Some(identity)
                    && nominal_objects.clone().any(|rival_edge| {
                        let rival_path = &syntax.paths[rival_edge.right];
                        rival_edge.evidence == LocalSyntaxEvidence::MorphologySupported
                            && rival_edge.left == query_edge.left
                            && rival_edge.through == query_edge.through
                            && rival_path.role == LocalSyntaxRole::Final
                            && predicate_identity(rival_path, window.normalized(), Some(frames))
                                == rival.predicate
                    })
            })
        })
}
