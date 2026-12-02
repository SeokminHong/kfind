use std::ops::Range;

use super::{LocalSyntax, LocalSyntaxCompatibility, LocalSyntaxEvidence, LocalSyntaxRelation};
use crate::SyntaxRelation;

#[derive(Debug, Eq, PartialEq)]
pub struct LocalNominalPhrase {
    /// Index of the nominal head in the local morphology paths.
    pub head: usize,
    pub span: Range<usize>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct LocalRelativeClause {
    /// Index of the terminal adnominal predicate in the local morphology paths.
    pub predicate: usize,
    /// Index of the nominal head modified by the clause.
    pub head: usize,
    /// The span supported by selected, observed dependencies.
    pub span: Range<usize>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct LocalRelativeCandidate {
    pub clause: LocalRelativeClause,
    /// Whether competing dependencies prevented a single supported extent.
    pub extent_uncertain: bool,
}

#[derive(Debug)]
pub struct LocalConstituents {
    pub nominal_phrases: Vec<LocalNominalPhrase>,
    pub relative_clauses: Vec<LocalRelativeClause>,
    /// Whether any selected dependencies have unresolved evidence.
    pub has_unresolved_relations: bool,
}

impl LocalSyntax<'_> {
    /// Projects each supported relative head with compatible incoming dependencies.
    /// Competing attachments remain in the graph and mark the extent uncertain.
    pub fn relative_constituents(&self) -> Vec<LocalRelativeCandidate> {
        use SyntaxRelation as Relation;
        let mut incoming = vec![Vec::new(); self.paths.len()];
        let mut outgoing = vec![Vec::new(); self.paths.len()];
        let mut destinations = vec![None; self.paths.len()];
        let mut competing = vec![false; self.paths.len()];
        for edge in self.relations.iter().filter(|edge| {
            matches!(
                edge.evidence,
                LocalSyntaxEvidence::MorphologySupported
                    | LocalSyntaxEvidence::UnresolvedRelativeArgument
            )
        }) {
            if edge.evidence == LocalSyntaxEvidence::MorphologySupported {
                incoming[edge.right].push(edge);
            }
            outgoing[edge.left].push(edge);
            let destination = self.paths[edge.right].token.start;
            competing[edge.left] |= destinations[edge.left]
                .replace(destination)
                .is_some_and(|other| other != destination);
        }
        let mut clauses = Vec::new();
        for seed in self.relations.iter().filter(|edge| {
            edge.relation == Relation::AdnominalHead
                && edge.evidence == LocalSyntaxEvidence::MorphologySupported
                && !self.paths[edge.left].is_nominal_modifier()
        }) {
            let mut selected = vec![seed];
            let mut pending = vec![(seed.left, false)];
            let mut visited = vec![false; self.paths.len()];
            let mut extent_uncertain = false;
            while let Some((right, nominal_modifiers_only)) = pending.pop() {
                if std::mem::replace(&mut visited[right], true) {
                    continue;
                }
                for &edge in &incoming[right] {
                    if nominal_modifiers_only
                        && !matches!(
                            edge.relation,
                            Relation::DeterminerHead | Relation::GenitiveHead
                        )
                    {
                        continue;
                    }
                    if competing[edge.left] {
                        extent_uncertain = true;
                        if outgoing[edge.left]
                            .iter()
                            .filter(|other| {
                                self.paths[other.right].token != self.paths[edge.right].token
                            })
                            .all(|other| {
                                other.evidence == LocalSyntaxEvidence::UnresolvedRelativeArgument
                            })
                        {
                            selected.push(edge);
                            if self.relations_compatible(&selected) {
                                pending.push((edge.left, true));
                            } else {
                                selected.pop();
                            }
                        }
                        continue;
                    }
                    selected.push(edge);
                    // The destination precheck already excludes competing heads.
                    if self.relations_compatible(&selected) {
                        pending.push((edge.left, nominal_modifiers_only));
                    } else {
                        selected.pop();
                        extent_uncertain = true;
                    }
                }
            }
            let extent = self.constituents(&selected).ok().and_then(|structure| {
                structure
                    .relative_clauses
                    .into_iter()
                    .find(|clause| clause.head == seed.right && clause.predicate == seed.left)
                    .map(|clause| clause.span)
            });
            clauses.push(LocalRelativeCandidate {
                extent_uncertain: extent_uncertain || extent.is_none(),
                clause: LocalRelativeClause {
                    predicate: seed.left,
                    head: seed.right,
                    span: extent.unwrap_or_else(|| self.paths[seed.left].token.clone()),
                },
            });
        }
        clauses
    }

    /// Projects constituents of one selection without expanding through-path alternatives.
    ///
    /// Extents are evidence from the supplied relations. They may be partial at
    /// window cuts or wherever further dependencies remain unselected.
    pub fn constituents(
        &self,
        relations: &[&LocalSyntaxRelation],
    ) -> Result<LocalConstituents, LocalSyntaxCompatibility> {
        use LocalSyntaxCompatibility as Compatibility;
        let compatibility = self.structure_compatibility(relations);
        if matches!(
            compatibility,
            Compatibility::MorphologyConflict | Compatibility::DirectAttachmentConflict
        ) {
            return Err(compatibility);
        }
        let mut direct: Vec<_> = relations
            .iter()
            .copied()
            .filter(|edge| edge.evidence == LocalSyntaxEvidence::MorphologySupported)
            .collect();
        direct.sort_unstable_by_key(|edge| edge.right);

        // Each supported edge points to a later token. The constituent ending
        // at its source already includes that source's selected dependents.
        let mut nominal_starts = vec![None::<usize>; self.paths.len()];
        let mut predicate_starts = vec![None::<usize>; self.paths.len()];
        let mut relative_clauses = Vec::new();
        for edge in direct {
            use SyntaxRelation as Relation;
            let source = self.paths[edge.left].token.clone();
            let nominal_start = nominal_starts[edge.left].unwrap_or(source.start);
            let predicate_start = predicate_starts[edge.left].unwrap_or(source.start);
            let (start, starts) = match edge.relation {
                Relation::AdnominalHead if self.paths[edge.left].is_nominal_modifier() => {
                    (nominal_start, &mut nominal_starts)
                }
                Relation::AdnominalHead => {
                    relative_clauses.push(LocalRelativeClause {
                        predicate: edge.left,
                        head: edge.right,
                        span: predicate_start..source.end,
                    });
                    (predicate_start, &mut nominal_starts)
                }
                Relation::DeterminerHead | Relation::GenitiveHead | Relation::CountedUnit => {
                    (nominal_start, &mut nominal_starts)
                }
                Relation::NominativePredicate | Relation::AccusativePredicate => {
                    (nominal_start, &mut predicate_starts)
                }
                Relation::GoAuxiliary
                | Relation::ResultStateAuxiliary
                | Relation::VowelAuxiliary
                | Relation::NegativeAuxiliary => (predicate_start, &mut predicate_starts),
            };
            let start_at_head = &mut starts[edge.right];
            *start_at_head = Some(start_at_head.map_or(start, |previous| previous.min(start)));
        }
        let nominal_phrases = nominal_starts
            .into_iter()
            .enumerate()
            .filter_map(|(head, start)| {
                Some(LocalNominalPhrase {
                    head,
                    span: start?..self.paths[head].token.end,
                })
            })
            .collect();
        Ok(LocalConstituents {
            nominal_phrases,
            relative_clauses,
            has_unresolved_relations: compatibility == Compatibility::Unresolved,
        })
    }
}
