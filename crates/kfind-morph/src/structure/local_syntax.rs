use std::ops::Range;

use kfind_data::{ComponentAnalysisRef, ComponentPos as Pos};

use super::lexical::{
    PARTICLE_VERIFIER, complete_inflected_ending, ends_in_vowel_connective_surface,
};
use super::{ConstraintResolver, ConstraintUnavailable, SyntaxRelation};
use crate::PredicatePos;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocalSyntaxRole {
    Subject,
    Object,
    Genitive,
    Nominal,
    Adverbial,
    Determiner,
    Adnominal,
    Connective,
    Final,
    Auxiliary,
}

#[derive(Clone, Debug)]
pub struct LocalSyntaxPath<'a> {
    pub token: Range<usize>,
    pub role: LocalSyntaxRole,
    pub records: Vec<(Range<usize>, ComponentAnalysisRef<'a>)>,
    pub generated_auxiliary: bool,
}

#[derive(Clone, Debug)]
pub struct LocalSyntaxRelation {
    pub relation: SyntaxRelation,
    pub left: usize,
    pub right: usize,
    pub through: Vec<Vec<usize>>,
}

#[derive(Debug)]
pub struct LocalSyntax<'a> {
    pub paths: Vec<LocalSyntaxPath<'a>>,
    pub relations: Vec<LocalSyntaxRelation>,
    pub unresolved_tokens: Vec<Range<usize>>,
}

impl LocalSyntax<'_> {
    /// A structure assigns a single morphology path to each token.
    #[must_use]
    pub fn relations_compatible(&self, relations: &[&LocalSyntaxRelation]) -> bool {
        let mut allowed: Vec<&[usize]> = Vec::new();
        for relation in relations {
            allowed.extend([
                std::slice::from_ref(&relation.left),
                std::slice::from_ref(&relation.right),
            ]);
            allowed.extend(relation.through.iter().map(Vec::as_slice));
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
        let mut paths = Vec::new();
        let mut start = None;
        let mut tokens = Vec::new();
        for (at, ch) in text.char_indices().chain([(text.len(), ' ')]) {
            if is_token_character(ch) {
                start.get_or_insert(at);
            } else if let Some(from) = start.take() {
                let first = paths.len();
                self.syntax_paths(text, from..at, &mut paths, limit)?;
                tokens.push((from..at, first..paths.len()));
            }
        }
        let adjacent = |left: &Range<usize>, right: &Range<usize>| {
            text[left.end..right.start].chars().all(|ch| {
                ch.is_whitespace() && !matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}')
            })
        };
        let mut relations = Vec::new();
        use LocalSyntaxRole as Role;
        for (index, (span, source_paths)) in tokens.iter().enumerate() {
            for left in source_paths.clone() {
                let role = paths[left].role;
                if matches!(
                    role,
                    Role::Nominal | Role::Adverbial | Role::Final | Role::Auxiliary
                ) {
                    continue;
                }
                let mut previous = span;
                let mut through = Vec::new();
                for (next, destination_paths) in &tokens[index + 1..] {
                    if !adjacent(previous, next) || destination_paths.is_empty() {
                        break;
                    }
                    let mut auxiliary = None;
                    for right in destination_paths.clone() {
                        let relation = match (role, paths[right].role) {
                            (Role::Subject, Role::Adnominal | Role::Connective | Role::Final) => {
                                SyntaxRelation::NominativePredicate
                            }
                            (Role::Object, Role::Adnominal | Role::Connective | Role::Final) => {
                                SyntaxRelation::AccusativePredicate
                            }
                            (Role::Adnominal, Role::Nominal | Role::Object | Role::Subject) => {
                                SyntaxRelation::AdnominalHead
                            }
                            (Role::Genitive, Role::Nominal | Role::Object | Role::Subject) => {
                                SyntaxRelation::GenitiveHead
                            }
                            (Role::Determiner, Role::Nominal | Role::Object | Role::Subject) => {
                                SyntaxRelation::DeterminerHead
                            }
                            (Role::Connective, Role::Auxiliary) => {
                                let found = auxiliary.get_or_insert_with(|| {
                                    self.auxiliary_relation(
                                        &text[span.clone()],
                                        &text[next.clone()],
                                    )
                                });
                                let host =
                                    paths[left].records.first().and_then(
                                        |(_, record)| match record.positions().first() {
                                            Some(&Pos::VV) => Some(PredicatePos::Verb),
                                            Some(&Pos::VA) => Some(PredicatePos::Adjective),
                                            _ => None,
                                        },
                                    );
                                match (*found, host) {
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
                                }
                            }
                            _ => continue,
                        };
                        if (span.start < target.end && target.start < span.end)
                            || (next.start < target.end && target.start < next.end)
                        {
                            if paths.len() + relations.len() == limit {
                                return Err(ConstraintUnavailable::NodeLimit {
                                    actual: limit.saturating_add(1),
                                    limit,
                                });
                            }
                            relations.push(LocalSyntaxRelation {
                                relation,
                                left,
                                right,
                                through: through.clone(),
                            });
                        }
                    }
                    let transparent: Vec<usize> = destination_paths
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
                        break;
                    }
                    through.push(transparent);
                    previous = next;
                }
            }
        }
        let unresolved_tokens = tokens
            .into_iter()
            .filter_map(|(token, paths)| paths.is_empty().then_some(token))
            .collect();
        Ok(LocalSyntax {
            paths,
            relations,
            unresolved_tokens,
        })
    }

    fn syntax_paths<'a>(
        &'a self,
        text: &str,
        span: Range<usize>,
        paths: &mut Vec<LocalSyntaxPath<'a>>,
        limit: usize,
    ) -> Result<(), ConstraintUnavailable> {
        let word = &text[span.clone()];
        use LocalSyntaxRole as Role;
        let initial = paths.len();
        let mut observed = 0;
        let mut add = |role, records, generated_auxiliary| {
            observed += 1;
            if paths.len() < limit {
                paths.push(LocalSyntaxPath {
                    token: span.clone(),
                    role,
                    records,
                    generated_auxiliary,
                });
            }
        };
        let subject = self.has_subject_marked_nominal(word);
        let object = self.has_object_marked_nominal(word);
        let adnominal = super::relations::has_adnominal_final(word);
        let verified_tail =
            |tail: &str, prefix: &str| PARTICLE_VERIFIER.verify_exact(prefix, tail).is_some();
        let role = |positions: &[Pos], split: usize| {
            let first = *positions.first()?;
            let last = *positions.last()?;
            if first.is_nominal_tag() {
                return match last {
                    Pos::JKS if subject => Some(Role::Subject),
                    Pos::JKO if object => Some(Role::Object),
                    Pos::JKS | Pos::JKO => None,
                    Pos::JKG => Some(Role::Genitive),
                    Pos::JKB => Some(Role::Adverbial),
                    _ if last.is_nominal_tag() || last.is_particle() => Some(Role::Nominal),
                    _ => None,
                };
            }
            match (first, last, split == word.len()) {
                (Pos::MM, Pos::MM, true) => Some(Role::Determiner),
                (Pos::MAG, Pos::MAG, true) => Some(Role::Adverbial),
                (Pos::VX, Pos::EF | Pos::EC | Pos::ETM, _) => Some(Role::Auxiliary),
                (pos, Pos::ETM, _) if pos.is_predicate() && adnominal => Some(Role::Adnominal),
                (pos, Pos::EC, _) if pos.is_predicate() => Some(Role::Connective),
                (pos, Pos::EF, _) if pos.is_predicate() => Some(Role::Final),
                _ => None,
            }
        };
        self.resource
            .common_prefix_analysis_refs(word.as_bytes(), |end, head| {
                let whole = span.start..span.start + end;
                if end == word.len() {
                    if let Some(found) = role(head.positions(), end) {
                        add(found, vec![(whole, head)], false);
                    }
                    return;
                }
                let (prefix, tail) = word.split_at(end);
                let head_tags = head.positions();
                self.resource
                    .common_prefix_analysis_refs(tail.as_bytes(), |n, suffix| {
                        if n != tail.len() {
                            return;
                        }
                        let suffix_tags = suffix.positions();
                        let Some(&last) = suffix_tags.last() else {
                            return;
                        };
                        let supported = head_tags.first().is_some_and(|head| head.is_nominal_tag())
                            && head_tags.last().is_some_and(|head| head.is_nominal_tag())
                            && matches!(suffix_tags, [tag] if tag.is_particle())
                            && verified_tail(tail, prefix)
                            || head_tags.first().is_some_and(|head| head.is_predicate())
                                && complete_inflected_ending(
                                    &self.resource,
                                    word,
                                    end,
                                    &head_tags[1..],
                                    |ending| ending == last,
                                )
                                && suffix_tags[..suffix_tags.len() - 1]
                                    .iter()
                                    .all(|tag| *tag == Pos::EP);
                        if supported && let Some(found) = role(&[head_tags[0], last], end) {
                            add(
                                found,
                                vec![(whole.clone(), head), (whole.end..span.end, suffix)],
                                false,
                            );
                        }
                    });
                if head_tags.first().is_some_and(|tag| tag.is_predicate())
                    && head_tags[1..].iter().all(|tag| *tag == Pos::EP)
                {
                    self.resource
                        .common_prefix_analysis_refs(tail.as_bytes(), |n, prefinal| {
                            if n >= tail.len()
                                || prefinal.positions().is_empty()
                                || !prefinal.positions().iter().all(|tag| *tag == Pos::EP)
                            {
                                return;
                            }
                            self.resource.common_prefix_analysis_refs(
                                &tail.as_bytes()[n..],
                                |m, ending| {
                                    let Some(&last) = ending.positions().last() else {
                                        return;
                                    };
                                    if n + m == tail.len()
                                        && ending.positions()[..ending.positions().len() - 1]
                                            .iter()
                                            .all(|tag| *tag == Pos::EP)
                                        && complete_inflected_ending(
                                            &self.resource,
                                            word,
                                            end,
                                            &head_tags[1..],
                                            |tag| tag == last,
                                        )
                                        && let Some(found) = role(&[head_tags[0], last], end)
                                    {
                                        let split = whole.end + n;
                                        add(
                                            found,
                                            vec![
                                                (whole.clone(), head),
                                                (whole.end..split, prefinal),
                                                (split..span.end, ending),
                                            ],
                                            false,
                                        );
                                    }
                                },
                            );
                        });
                }
            });
        if self.has_go_auxiliary_form(word)
            || self.has_vowel_auxiliary_inflection(word, PredicatePos::Verb)
            || self.has_vowel_auxiliary_inflection(word, PredicatePos::Adjective)
        {
            add(Role::Auxiliary, Vec::new(), true);
        }
        if initial + observed > limit {
            return Err(ConstraintUnavailable::NodeLimit {
                actual: initial + observed,
                limit,
            });
        }
        Ok(())
    }
}
