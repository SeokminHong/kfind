use std::collections::{HashMap, HashSet};

use memchr::memmem;

use super::MorphMatcher;

/// A document-level necessary condition for a matcher result.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum CandidateExpr<'matcher> {
    /// Every document in scope.
    All,
    /// No document in scope.
    None,
    /// The complete byte sequence occurs somewhere in the original document.
    Contains(&'matcher [u8]),
    /// Every referenced condition holds in the same document.
    And(Vec<usize>),
    /// At least one referenced condition holds in the document.
    Or(Vec<usize>),
}

/// A backend-independent candidate filter for one compiled matcher.
///
/// An index must retrieve at least the documents that satisfy the filter.
/// Verify those documents with the same matcher and original bytes to obtain
/// spans, routes, provenance, and verification diagnostics.
#[derive(Clone, Debug)]
pub struct CandidatePlan<'matcher> {
    nodes: Vec<CandidateExpr<'matcher>>,
}

impl<'matcher> CandidatePlan<'matcher> {
    /// Returns nodes in dependency order. Children are indices into this slice.
    #[must_use]
    pub fn nodes(&self) -> &[CandidateExpr<'matcher>] {
        &self.nodes
    }

    /// Index of the root condition in [Self::nodes].
    #[must_use]
    pub fn root(&self) -> usize {
        self.nodes.len() - 1
    }

    /// Evaluates the candidate condition against the original document bytes.
    #[must_use]
    pub fn accepts(&self, document: &[u8]) -> bool {
        let mut values = Vec::with_capacity(self.nodes.len());
        for node in &self.nodes {
            let value = match node {
                CandidateExpr::All => true,
                CandidateExpr::None => false,
                CandidateExpr::Contains(bytes) => memmem::find(document, bytes).is_some(),
                CandidateExpr::And(children) => children.iter().all(|&child| values[child]),
                CandidateExpr::Or(children) => children.iter().any(|&child| values[child]),
            };
            values.push(value);
        }
        values[self.root()]
    }
}

impl MorphMatcher {
    /// Derives a plan from the same program links used to dispatch anchor hits.
    #[must_use]
    pub fn candidate_plan(&self) -> CandidatePlan<'_> {
        let mut builder = PlanBuilder::default();
        let all = builder.intern(CandidateExpr::All);
        let mut alternatives = vec![Vec::new(); self.plan.atoms.len()];
        for anchor_index in 0..self.anchor_programs.offsets.len() - 1 {
            let programs = self.anchor_programs.get(anchor_index);
            let condition = if Some(anchor_index) == self.fused_copula_anchor {
                all
            } else {
                let first = programs[0];
                let atom = &self.plan.atoms[first.atom_index];
                builder.intern(CandidateExpr::Contains(
                    &atom.programs[first.program_index].anchor,
                ))
            };
            for program in programs {
                alternatives[program.atom_index].push(condition);
            }
        }
        let atoms = alternatives
            .into_iter()
            .map(|choices| builder.combine(choices, false))
            .collect::<Vec<_>>();
        let root = if let Some(graph) = &self.plan.graph {
            let mut paths = Vec::with_capacity(atoms.len());
            for (index, condition) in atoms.into_iter().enumerate() {
                let prefix = if graph.starts[index] {
                    all
                } else {
                    builder.combine(
                        graph.predecessors[index].iter().map(|&pred| paths[pred]),
                        false,
                    )
                };
                paths.push(builder.combine([prefix, condition], true));
            }
            builder.combine(
                paths
                    .into_iter()
                    .zip(&graph.ends)
                    .filter_map(|(path, &end)| end.then_some(path)),
                false,
            )
        } else {
            // A flat disjunction is compiled into the programs of a single atom.
            builder.combine(atoms, true)
        };
        builder.finish(root)
    }
}

#[derive(Default)]
struct PlanBuilder<'matcher> {
    nodes: Vec<CandidateExpr<'matcher>>,
    indices: HashMap<CandidateExpr<'matcher>, usize>,
}

impl<'matcher> PlanBuilder<'matcher> {
    fn intern(&mut self, node: CandidateExpr<'matcher>) -> usize {
        *self.indices.entry(node.clone()).or_insert_with(|| {
            let index = self.nodes.len();
            self.nodes.push(node);
            index
        })
    }

    fn combine(&mut self, children: impl IntoIterator<Item = usize>, conjunction: bool) -> usize {
        let (identity, absorbing) = if conjunction {
            (CandidateExpr::All, CandidateExpr::None)
        } else {
            (CandidateExpr::None, CandidateExpr::All)
        };
        let mut seen = HashSet::new();
        let mut normalized = Vec::new();
        for child in children {
            if self.nodes[child] == absorbing {
                return child;
            }
            if self.nodes[child] != identity && seen.insert(child) {
                normalized.push(child);
            }
        }
        match normalized.as_slice() {
            [] => self.intern(identity),
            [only] => *only,
            _ => self.intern(if conjunction {
                CandidateExpr::And(normalized)
            } else {
                CandidateExpr::Or(normalized)
            }),
        }
    }

    fn finish(mut self, root: usize) -> CandidatePlan<'matcher> {
        let mut reachable = vec![false; root + 1];
        reachable[root] = true;
        for index in (0..=root).rev() {
            if reachable[index]
                && let CandidateExpr::And(children) | CandidateExpr::Or(children) =
                    &self.nodes[index]
            {
                for &child in children {
                    reachable[child] = true;
                }
            }
        }
        let mut next = 0;
        let mut remap = Vec::with_capacity(reachable.len());
        for &keep in &reachable {
            remap.push(next);
            next += usize::from(keep);
        }
        self.nodes.truncate(reachable.len());
        let mut nodes = Vec::with_capacity(next);
        for (mut node, keep) in self.nodes.into_iter().zip(reachable) {
            if !keep {
                continue;
            }
            if let CandidateExpr::And(children) | CandidateExpr::Or(children) = &mut node {
                for child in children {
                    *child = remap[*child];
                }
            }
            nodes.push(node);
        }
        CandidatePlan { nodes }
    }
}
