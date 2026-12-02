use std::ops::Range;
use std::sync::Arc;

use kfind_data::ComponentAnalysisRef;

use super::lexical::ends_in_vowel_connective_surface;
use super::{ConstraintResolver, ConstraintUnavailable, SyntaxRelation, is_syntax_line_break};
use crate::{LexicalAlternation, PredicatePos, matches_negative_auxiliary_inflection};

mod constituents;
mod paths;

pub use constituents::{
    LocalConstituents, LocalNominalPhrase, LocalRelativeCandidate, LocalRelativeClause,
};

/// The role a token's morphology can support before choosing a syntactic head.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocalSyntaxRole {
    /// Nominal with an observed nominative marker.
    Subject,
    /// Nominal with an observed accusative marker.
    Object,
    /// Nominal with an observed genitive marker.
    Genitive,
    Nominal,
    Adverbial,
    Determiner,
    Adnominal,
    Connective,
    Final,
    Auxiliary,
    UnresolvedPredicate,
    /// A source particle tag whose role is unsupported by the verified standard path.
    UnresolvedParticle,
}

#[derive(Clone, Debug)]
pub struct LocalSyntaxPath<'a> {
    pub token: Range<usize>,
    pub role: LocalSyntaxRole,
    pub records: Vec<(Range<usize>, ComponentAnalysisRef<'a>)>,
    pub generated_auxiliary: bool,
    pub generated_connective: Option<&'static LocalVowelConnective>,
    nominal_predicate: bool,
    nominal_hypothesis: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub struct LocalVowelConnective {
    pub lemma: Box<str>,
    pub pos: PredicatePos,
    pub alternation: LexicalAlternation,
}

#[derive(Clone, Debug)]
pub struct LocalSyntaxRelation {
    pub relation: SyntaxRelation,
    pub left: usize,
    pub right: usize,
    pub through: Vec<Arc<[usize]>>,
    pub evidence: LocalSyntaxEvidence,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocalSyntaxEvidence {
    MorphologySupported,
    UnresolvedInterveningToken,
    UnresolvedConnectiveEnding,
    UnresolvedNegativeHost,
    UnresolvedNominalBoundary,
    UnresolvedRelativeArgument,
    UnresolvedNominalPredicate,
    UnresolvedObjectGovernor,
    UnresolvedCloserNominalHead,
    UnresolvedBareCompoundHead,
    PossibleArgumentSharing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocalSyntaxCompatibility {
    Compatible,
    MorphologyConflict,
    DirectAttachmentConflict,
    Unresolved,
}

#[derive(Debug)]
pub struct LocalSyntax<'a> {
    pub paths: Vec<LocalSyntaxPath<'a>>,
    pub relations: Vec<LocalSyntaxRelation>,
    pub unresolved_tokens: Vec<Range<usize>>,
    pub possible_shared_arguments: Vec<LocalSyntaxRelation>,
    /// Whether possible shared attachments fit in the remaining diagnostic budget.
    pub argument_sharing_complete: bool,
    /// Whether possible attachments across a marked nominal phrase fit in the budget.
    pub nominal_boundary_complete: bool,
    case_projection: Option<Vec<TokenPaths>>,
}

/// The structures that can change the current precision decision.
#[derive(Clone, Copy, Debug, Default)]
pub struct LocalPrecisionDemand {
    pub nominalization: bool,
    pub adnominal_head: Option<AdnominalRival>,
    pub object_frame: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdnominalRival {
    Nominal,
    NominalOrAdverb,
}

type TokenPaths = (Range<usize>, Range<usize>, bool);

struct LocalSyntaxTokens<'a> {
    paths: Vec<LocalSyntaxPath<'a>>,
    tokens: Vec<TokenPaths>,
}

impl LocalSyntax<'_> {
    #[must_use]
    pub fn is_case_projection(&self) -> bool {
        self.case_projection.is_some()
    }

    /// Whether the analyzed suffix still allows testing an adnominal head requirement.
    #[must_use]
    pub fn can_test_adnominal_head(&self, target_end: usize) -> bool {
        !self
            .unresolved_tokens
            .iter()
            .any(|span| span.start >= target_end)
            && !self
                .paths
                .iter()
                .any(|path| path.token.start >= target_end && path.may_supply_adnominal_head())
    }

    /// A structure assigns a single morphology path to each token.
    #[must_use]
    pub fn relations_compatible(&self, relations: &[&LocalSyntaxRelation]) -> bool {
        let mut allowed: Vec<&[usize]> = Vec::new();
        for relation in relations {
            allowed.extend([
                std::slice::from_ref(&relation.left),
                std::slice::from_ref(&relation.right),
            ]);
            allowed.extend(relation.through.iter().map(Arc::as_ref));
        }
        allowed.iter().all(|choices| {
            let token = &self.paths[choices[0]].token;
            choices.iter().any(|choice| {
                allowed
                    .iter()
                    .all(|other| self.paths[other[0]].token != *token || other.contains(choice))
            })
        })
    }

    /// Checks selected direct attachments and their shared morphology paths.
    #[must_use]
    pub fn structure_compatibility(
        &self,
        relations: &[&LocalSyntaxRelation],
    ) -> LocalSyntaxCompatibility {
        use LocalSyntaxCompatibility as Compatibility;
        if !self.relations_compatible(relations) {
            return Compatibility::MorphologyConflict;
        }
        let mut modifier_heads = std::collections::HashMap::new();
        for edge in relations {
            if matches!(
                edge.relation,
                SyntaxRelation::AdnominalHead
                    | SyntaxRelation::GenitiveHead
                    | SyntaxRelation::DeterminerHead
            ) {
                let head = self.paths[edge.right].token.start;
                if modifier_heads
                    .insert(edge.left, head)
                    .is_some_and(|other| other != head)
                {
                    return Compatibility::DirectAttachmentConflict;
                }
            }
        }
        if relations
            .iter()
            .any(|edge| edge.evidence != LocalSyntaxEvidence::MorphologySupported)
        {
            Compatibility::Unresolved
        } else {
            Compatibility::Compatible
        }
    }
}

impl ConstraintResolver {
    /// Finds paths and their relations in a bounded NFC window around a target.
    /// Path and token offsets refer to the supplied window.
    pub fn local_syntax<'a>(
        &'a self,
        text: &str,
        target: Range<usize>,
        limit: usize,
        is_token_character: impl Fn(char) -> bool,
    ) -> Result<LocalSyntax<'a>, ConstraintUnavailable> {
        if target.is_empty() || text.get(target.clone()).is_none() {
            return Err(ConstraintUnavailable::InvalidSpans);
        }
        let source = self.local_syntax_tokens(text, limit, &is_token_character, None, None)?;
        self.local_syntax_relations(text, target, limit, source, false)
    }

    /// Builds only the relations requested by precision selection.
    /// Returns no graph when the requested evidence cannot affect selection.
    pub fn local_syntax_for_precision<'a>(
        &'a self,
        text: &str,
        target: Range<usize>,
        demand: LocalPrecisionDemand,
        limit: usize,
        is_token_character: impl Fn(char) -> bool,
    ) -> Result<Option<LocalSyntax<'a>>, ConstraintUnavailable> {
        let Some(core) = text.get(target.clone()).filter(|core| !core.is_empty()) else {
            return Err(ConstraintUnavailable::InvalidSpans);
        };
        if !core.chars().all(&is_token_character) {
            return Ok(None);
        }
        let start = text[..target.start]
            .char_indices()
            .rev()
            .find(|&(_, ch)| !is_token_character(ch))
            .map_or(0, |(at, ch)| at + ch.len_utf8());
        let end = text[target.end..]
            .char_indices()
            .find(|&(_, ch)| !is_token_character(ch))
            .map_or(text.len(), |(at, _)| target.end + at);
        let token = start..end;
        let mut paths = Vec::new();
        self.syntax_paths(text, token.clone(), &mut paths, limit)?;
        let nominal_rival = demand.nominalization
            && paths
                .iter()
                .any(|path| path.lexical_nominal_head_at(&target))
            && !paths
                .iter()
                .any(|path| path.predicate_nominalization_at(&target));
        let adnominal_rival = demand.adnominal_head.is_some_and(|rival| {
            paths.iter().any(|path| {
                matches!(
                    path.role,
                    LocalSyntaxRole::Subject | LocalSyntaxRole::Object
                ) || rival == AdnominalRival::NominalOrAdverb && path.is_lexical_adverb()
            }) || paths.iter().any(LocalSyntaxPath::has_nominal_head) && {
                let before = text[..start].trim_end();
                let previous = before.rsplit(|ch| !is_token_character(ch)).next();
                previous.is_some_and(|word| self.has_whole_determiner(word))
            }
        });
        let competing_final = demand.object_frame && {
            let mut finals = paths
                .iter()
                .filter(|path| path.role == LocalSyntaxRole::Final);
            finals.next().is_some_and(|first| {
                finals.next().is_some() || first.past_vowel_analysis(text).is_some()
            })
        };
        if !nominal_rival && !adnominal_rival && !competing_final {
            return Ok(None);
        }
        let target_end = token.end;
        let require_object_before = (!nominal_rival && !adnominal_rival).then_some(token.start);
        let source = self.local_syntax_tokens(
            text,
            limit,
            &is_token_character,
            Some((token, paths)),
            require_object_before,
        )?;
        let all_relations = nominal_rival
            || adnominal_rival
                && !source
                    .paths
                    .iter()
                    .any(|path| path.token.start >= target_end && path.may_supply_adnominal_head())
                && !source
                    .tokens
                    .iter()
                    .any(|(span, paths, _)| span.start >= target_end && paths.is_empty());
        if !all_relations
            && (!competing_final
                || !source.paths.iter().any(|path| {
                    path.token.end <= target.start && path.role == LocalSyntaxRole::Object
                }))
        {
            return Ok(None);
        }
        self.local_syntax_relations(text, 0..text.len(), limit, source, !all_relations)
            .map(Some)
    }

    /// Completes the relations of a case projection from the same NFC text and morphology paths.
    pub fn complete_case_projection<'a>(
        &self,
        text: &str,
        limit: usize,
        projection: &LocalSyntax<'a>,
    ) -> Result<Option<LocalSyntax<'a>>, ConstraintUnavailable> {
        let Some(tokens) = &projection.case_projection else {
            return Ok(None);
        };
        let source = LocalSyntaxTokens {
            paths: projection.paths.clone(),
            tokens: tokens.clone(),
        };
        self.local_syntax_relations(text, 0..text.len(), limit, source, false)
            .map(Some)
    }

    fn local_syntax_tokens<'a>(
        &'a self,
        text: &str,
        limit: usize,
        is_token_character: &impl Fn(char) -> bool,
        mut prepared: Option<(Range<usize>, Vec<LocalSyntaxPath<'a>>)>,
        require_object_before: Option<usize>,
    ) -> Result<LocalSyntaxTokens<'a>, ConstraintUnavailable> {
        let mut paths = Vec::new();
        let mut start = None;
        let mut tokens = Vec::new();
        for (at, ch) in text.char_indices().chain([(text.len(), ' ')]) {
            if is_token_character(ch) {
                start.get_or_insert(at);
            } else if let Some(from) = start.take() {
                if require_object_before == Some(from)
                    && !paths
                        .iter()
                        .any(|path: &LocalSyntaxPath<'_>| path.role == LocalSyntaxRole::Object)
                {
                    // A frame-only decision needs a preceding object. Skip the suffix.
                    break;
                }
                let first = paths.len();
                if let Some((_, mut token_paths)) =
                    prepared.take_if(|(span, _)| *span == (from..at))
                {
                    if paths.len() + token_paths.len() > limit {
                        return Err(ConstraintUnavailable::NodeLimit {
                            actual: limit.saturating_add(1),
                            limit,
                        });
                    }
                    paths.append(&mut token_paths);
                } else {
                    self.syntax_paths(text, from..at, &mut paths, limit)?;
                }
                let token_paths = &paths[first..];
                let competing_predicate = token_paths.iter().any(|path| path.nominal_predicate)
                    && token_paths
                        .iter()
                        .any(|path| path.predicate_pos().is_some());
                tokens.push((from..at, first..paths.len(), competing_predicate));
            }
        }
        Ok(LocalSyntaxTokens { paths, tokens })
    }

    fn local_syntax_relations<'a>(
        &self,
        text: &str,
        target: Range<usize>,
        limit: usize,
        source: LocalSyntaxTokens<'a>,
        case_only: bool,
    ) -> Result<LocalSyntax<'a>, ConstraintUnavailable> {
        let LocalSyntaxTokens { paths, tokens } = source;
        let adjacent = |left: &Range<usize>, right: &Range<usize>| {
            text[left.end..right.start]
                .chars()
                .all(|ch| ch.is_whitespace() && !is_syntax_line_break(ch))
        };
        let mut relations = Vec::new();
        let mut across_nominal_phrases = Vec::new();
        let mut nominal_boundary_complete = true;
        let mut sharing = Vec::new();
        let mut argument_sharing_complete = true;
        let sharing_capacity = limit - paths.len();
        use LocalSyntaxRole as Role;
        let touches_target =
            |span: &Range<usize>| span.start < target.end && target.start < span.end;
        for (index, (span, source_paths, _)) in tokens.iter().enumerate() {
            for left in source_paths.clone() {
                let role = paths[left].modifier_role(&text[span.clone()]);
                if case_only && !matches!(role, Role::Subject | Role::Object) {
                    continue;
                }
                if matches!(
                    role,
                    Role::Nominal
                        | Role::Adverbial
                        | Role::Final
                        | Role::Auxiliary
                        | Role::UnresolvedPredicate
                        | Role::UnresolvedParticle
                ) {
                    continue;
                }
                let mut previous = span;
                let mut through = Vec::new();
                let mut evidence = LocalSyntaxEvidence::MorphologySupported;
                let mut crossed_nominal_phrase = false;
                let mut crossed_marked_head = false;
                let mut remaining = tokens[index + 1..].iter().peekable();
                while let Some((next, destination_paths, competing_predicate)) = remaining.next() {
                    if !adjacent(previous, next) {
                        break;
                    }
                    previous = next;
                    if destination_paths.is_empty() {
                        evidence = LocalSyntaxEvidence::UnresolvedInterveningToken;
                        continue;
                    }
                    let mut auxiliary = None;
                    let mut relative_argument = false;
                    for right in destination_paths.clone() {
                        let mut edge_evidence = if crossed_marked_head
                            && evidence == LocalSyntaxEvidence::MorphologySupported
                        {
                            LocalSyntaxEvidence::UnresolvedCloserNominalHead
                        } else {
                            evidence
                        };
                        let relation = match (role, paths[right].role) {
                            (Role::Subject, Role::Adnominal | Role::Connective | Role::Final)
                                if !paths[right].is_nominal_modifier() =>
                            {
                                SyntaxRelation::NominativePredicate
                            }
                            (Role::Object, Role::Adnominal | Role::Connective | Role::Final)
                                if !paths[right].is_nominal_modifier() =>
                            {
                                if edge_evidence == LocalSyntaxEvidence::MorphologySupported
                                    && (paths[right].predicate_pos()
                                        == Some(PredicatePos::Adjective)
                                        || paths[right].nominal_predicate)
                                {
                                    edge_evidence = LocalSyntaxEvidence::UnresolvedObjectGovernor;
                                }
                                SyntaxRelation::AccusativePredicate
                            }
                            (Role::Adnominal, _) if paths[right].has_nominal_head() => {
                                SyntaxRelation::AdnominalHead
                            }
                            (Role::Genitive, _) if paths[right].has_nominal_head() => {
                                SyntaxRelation::GenitiveHead
                            }
                            (Role::Determiner, _) if paths[right].has_nominal_head() => {
                                SyntaxRelation::DeterminerHead
                            }
                            (Role::Connective, Role::Auxiliary) => {
                                let found = auxiliary.get_or_insert_with(|| {
                                    self.auxiliary_relation(
                                        &text[span.clone()],
                                        &text[next.clone()],
                                    )
                                });
                                let host = paths[left].predicate_pos();
                                let ending = paths[left].connective_ending(text);
                                let relation = match (*found, host) {
                                    (None, Some(host)) if matches!(ending, Some("지" | "치")) => {
                                        let auxiliary_pos = if host.is_action() {
                                            PredicatePos::AuxiliaryVerb
                                        } else {
                                            PredicatePos::AuxiliaryAdjective
                                        };
                                        if !matches_negative_auxiliary_inflection(
                                            &text[next.clone()],
                                            auxiliary_pos,
                                        ) || (ending == Some("치")
                                            && !self
                                                .has_negative_connective_host(&text[span.clone()]))
                                        {
                                            continue;
                                        }
                                        SyntaxRelation::NegativeAuxiliary
                                    }
                                    (
                                        Some(SyntaxRelation::GoAuxiliary),
                                        Some(PredicatePos::Verb),
                                    ) => SyntaxRelation::GoAuxiliary,
                                    (
                                        Some(SyntaxRelation::ResultStateAuxiliary),
                                        Some(PredicatePos::Verb),
                                    ) => SyntaxRelation::ResultStateAuxiliary,
                                    (None, Some(host))
                                        if ends_in_vowel_connective_surface(
                                            &text[span.clone()],
                                        ) && self.has_vowel_auxiliary_inflection(
                                            &text[next.clone()],
                                            host,
                                        ) =>
                                    {
                                        SyntaxRelation::VowelAuxiliary
                                    }
                                    _ => continue,
                                };
                                match ending {
                                    Some("지" | "치")
                                        if relation == SyntaxRelation::NegativeAuxiliary =>
                                    {
                                        let nominal_end = paths[left].records.last()
                                            .filter(|(_, record)| {
                                                record.positions() == [kfind_data::ComponentPos::JX]
                                            })
                                            .map_or(span.end, |(particle, _)| particle.start);
                                        if edge_evidence == LocalSyntaxEvidence::MorphologySupported
                                            && self.has_exact_common_noun_surface(
                                                &text[span.start..nominal_end],
                                            )
                                        {
                                            edge_evidence = LocalSyntaxEvidence::UnresolvedNegativeHost;
                                        }
                                    }
                                    Some("고") if relation == SyntaxRelation::GoAuxiliary => {}
                                    Some("아" | "어" | "여")
                                        if relation != SyntaxRelation::GoAuxiliary => {}
                                    Some(tail)
                                        if relation != SyntaxRelation::GoAuxiliary
                                            && crate::predicate::has_resultative_vowel_connective(tail) => {}
                                    None
                                        if relation != SyntaxRelation::GoAuxiliary
                                            && paths[left].generated_connective.is_some() => {}
                                    Some(_) => continue,
                                    None => {
                                        edge_evidence =
                                            LocalSyntaxEvidence::UnresolvedConnectiveEnding;
                                    }
                                }
                                relation
                            }
                            _ => continue,
                        };
                        if edge_evidence == LocalSyntaxEvidence::MorphologySupported
                            && *competing_predicate
                            && paths[right].nominal_predicate
                        {
                            edge_evidence = LocalSyntaxEvidence::UnresolvedNominalPredicate;
                        }
                        if edge_evidence == LocalSyntaxEvidence::MorphologySupported
                            && paths[right].nominal_hypothesis
                        {
                            edge_evidence = LocalSyntaxEvidence::UnresolvedBareCompoundHead;
                        }
                        relative_argument |= edge_evidence
                            == LocalSyntaxEvidence::MorphologySupported
                            && matches!(
                                relation,
                                SyntaxRelation::NominativePredicate
                                    | SyntaxRelation::AccusativePredicate
                            )
                            && paths[right].role == Role::Adnominal;
                        if touches_target(span) || touches_target(next) {
                            if case_only && crossed_nominal_phrase {
                                continue;
                            }
                            let output = if crossed_nominal_phrase {
                                &mut across_nominal_phrases
                            } else {
                                &mut relations
                            };
                            if output.len() == sharing_capacity {
                                if crossed_nominal_phrase {
                                    nominal_boundary_complete = false;
                                    continue;
                                }
                                return Err(ConstraintUnavailable::NodeLimit {
                                    actual: limit.saturating_add(1),
                                    limit,
                                });
                            }
                            output.push(LocalSyntaxRelation {
                                relation,
                                left,
                                right,
                                through: through.clone(),
                                evidence: edge_evidence,
                            });
                        }
                        if !case_only
                            && matches!(
                                relation,
                                SyntaxRelation::NominativePredicate
                                    | SyntaxRelation::AccusativePredicate
                            )
                            && edge_evidence == LocalSyntaxEvidence::MorphologySupported
                            && paths[right].role == Role::Connective
                            && matches!(
                                paths[right].connective_ending(text),
                                Some("아" | "어" | "여" | "고")
                            )
                            && argument_sharing_complete
                        {
                            let mut previous = next;
                            let mut intervening = Vec::new();
                            for (shared, shared_paths, _) in remaining.clone() {
                                if !adjacent(previous, shared) {
                                    break;
                                }
                                let mut predicates = shared_paths.clone().filter(|&second| {
                                    matches!(
                                        paths[second].role,
                                        Role::Adnominal | Role::Connective | Role::Final
                                    ) && paths[second].predicate_pos().is_some_and(|pos| {
                                        role == Role::Subject || pos == PredicatePos::Verb
                                    })
                                });
                                if let Some(second) = predicates.next() {
                                    if touches_target(span) || touches_target(shared) {
                                        let mut through = through.clone();
                                        through.push(Arc::from([right]));
                                        through.extend(intervening);
                                        for second in std::iter::once(second).chain(predicates) {
                                            if sharing.len() == sharing_capacity {
                                                argument_sharing_complete = false;
                                                break;
                                            }
                                            sharing.push(LocalSyntaxRelation {
                                                relation,
                                                left,
                                                right: second,
                                                through: through.clone(),
                                                evidence:
                                                    LocalSyntaxEvidence::PossibleArgumentSharing,
                                            });
                                        }
                                    }
                                    break;
                                }
                                let adverbs: Vec<_> = shared_paths
                                    .clone()
                                    .filter(|&path| paths[path].role == Role::Adverbial)
                                    .collect();
                                if adverbs.is_empty() {
                                    break;
                                }
                                intervening.push(Arc::from(adverbs));
                                previous = shared;
                            }
                        }
                    }
                    if destination_paths.len() == 1
                        && paths[destination_paths.start].nominal_hypothesis
                    {
                        evidence = LocalSyntaxEvidence::UnresolvedInterveningToken;
                        continue;
                    }
                    let mut transparent: Vec<usize> = destination_paths
                        .clone()
                        .filter(|&path| match role {
                            Role::Subject | Role::Object => matches!(
                                paths[path].role,
                                Role::Adverbial | Role::Subject | Role::Object | Role::Determiner
                            ),
                            Role::Adnominal | Role::Genitive | Role::Determiner => matches!(
                                paths[path].role,
                                Role::Adverbial | Role::Adnominal | Role::Determiner
                            ),
                            Role::Connective => paths[path].role == Role::Adverbial,
                            _ => false,
                        })
                        .collect();
                    if transparent.is_empty() {
                        if matches!(role, Role::Subject | Role::Object)
                            && let Some((head, head_paths, _)) = remaining.peek()
                            && adjacent(next, head)
                        {
                            let modifiers: Vec<_> = destination_paths
                                .clone()
                                .filter(|&path| {
                                    paths[path].modifier_role(&text[next.clone()])
                                        == Role::Adnominal
                                })
                                .collect();
                            if !modifiers.is_empty() {
                                let mut heads: Vec<_> = head_paths
                                    .clone()
                                    .filter(|&path| {
                                        paths[path].role == Role::Adverbial
                                            && paths[path].has_nominal_head()
                                    })
                                    .collect();
                                if heads.is_empty() {
                                    heads.extend(head_paths.clone().filter(|&path| {
                                        matches!(
                                            (role, paths[path].role),
                                            (Role::Subject, Role::Object)
                                                | (Role::Object, Role::Subject)
                                        )
                                    }));
                                    if !heads.is_empty() {
                                        crossed_nominal_phrase = true;
                                        if evidence == LocalSyntaxEvidence::MorphologySupported {
                                            evidence =
                                                LocalSyntaxEvidence::UnresolvedNominalBoundary;
                                        }
                                    }
                                }
                                if !heads.is_empty() {
                                    if relative_argument
                                        && through.iter().all(|choices: &Arc<[usize]>| {
                                            choices.iter().all(|&choice| {
                                                paths[choice].role == Role::Adverbial
                                                    && !paths[choice].has_nominal_head()
                                            })
                                        })
                                        && evidence == LocalSyntaxEvidence::MorphologySupported
                                    {
                                        evidence = LocalSyntaxEvidence::UnresolvedRelativeArgument;
                                    }
                                    through.extend([Arc::from(modifiers), Arc::from(heads)]);
                                    previous = head;
                                    remaining.next();
                                    continue;
                                }
                            }
                        }
                        transparent.extend(
                            destination_paths
                                .clone()
                                .filter(|&path| paths[path].role == Role::UnresolvedParticle),
                        );
                        if transparent.is_empty() {
                            break;
                        }
                        evidence = LocalSyntaxEvidence::UnresolvedInterveningToken;
                    }
                    if !crossed_marked_head {
                        crossed_marked_head = match role {
                            Role::Adnominal => destination_paths
                                .clone()
                                .any(|path| paths[path].has_marked_nominal_head()),
                            Role::Determiner | Role::Genitive => {
                                evidence == LocalSyntaxEvidence::MorphologySupported
                                    && transparent
                                        .iter()
                                        .all(|&path| paths[path].has_marked_nominal_head())
                            }
                            _ => false,
                        };
                    }
                    through.push(Arc::from(transparent));
                }
            }
        }
        let available = sharing_capacity - relations.len();
        argument_sharing_complete &= sharing.len() <= available;
        sharing.truncate(available);
        let available = available - sharing.len();
        nominal_boundary_complete &= across_nominal_phrases.len() <= available;
        relations.extend(across_nominal_phrases.into_iter().take(available));
        let unresolved_tokens = tokens
            .iter()
            .filter(|(_, indices, _)| indices.is_empty() || paths[indices.start].nominal_hypothesis)
            .map(|(token, _, _)| token.clone())
            .collect();
        Ok(LocalSyntax {
            paths,
            relations,
            unresolved_tokens,
            possible_shared_arguments: sharing,
            argument_sharing_complete,
            nominal_boundary_complete,
            case_projection: case_only.then_some(tokens),
        })
    }
}
