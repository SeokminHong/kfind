use std::collections::{HashMap, HashSet};

use kfind::{CandidateExpr, CandidatePlan};

use super::super::grams;

pub(super) enum Predicate {
    All,
    Empty,
    Match(String),
    Shared,
}

#[derive(Clone, Copy)]
enum Condition {
    All,
    Empty,
    Node(usize),
    Shared,
}

enum Node {
    Term(String),
    Boolean {
        and: bool,
        children: Vec<usize>,
        flat: bool,
    },
}

pub(super) fn expression(plan: &CandidatePlan<'_>, max_bytes: usize) -> Predicate {
    let mut conditions = Vec::with_capacity(plan.nodes().len());
    let mut nodes = Vec::new();
    let mut terms = HashMap::new();
    for expr in plan.nodes() {
        let condition = match expr {
            CandidateExpr::Contains(anchor) => {
                if let Some(gram) = grams::probe(anchor) {
                    Condition::Node(*terms.entry(gram.clone()).or_insert_with(|| {
                        let id = nodes.len();
                        nodes.push(Node::Term(gram));
                        id
                    }))
                } else {
                    Condition::All
                }
            }
            CandidateExpr::None => Condition::Empty,
            CandidateExpr::And(children) | CandidateExpr::Or(children) => combine(
                children,
                &conditions,
                &mut nodes,
                matches!(expr, CandidateExpr::And(_)),
            ),
            _ => Condition::All,
        };
        conditions.push(condition);
    }
    match conditions[plan.root()] {
        Condition::All => Predicate::All,
        Condition::Empty => Predicate::Empty,
        Condition::Shared => Predicate::Shared,
        Condition::Node(root) => {
            let mut output = String::new();
            if serialize(root, &nodes, &mut output, max_bytes) {
                Predicate::Match(output)
            } else {
                Predicate::Shared
            }
        }
    }
}

fn combine(
    indices: &[usize],
    conditions: &[Condition],
    nodes: &mut Vec<Node>,
    and: bool,
) -> Condition {
    let mut children = Vec::new();
    let mut shared = false;
    for &index in indices {
        let id = match conditions[index] {
            Condition::All if !and => return Condition::All,
            Condition::Empty if and => return Condition::Empty,
            Condition::All | Condition::Empty => continue,
            Condition::Shared => {
                shared = true;
                continue;
            }
            Condition::Node(id) => id,
        };
        match &nodes[id] {
            Node::Boolean {
                and: op,
                children: inner,
                ..
            } if *op == and => children.extend(inner),
            Node::Boolean { flat: false, .. } => shared = true,
            _ => children.push(id),
        }
    }
    // Retain deeply nested conditions as shared CTEs to avoid expanding paths
    // and leaving FTS parser depth dependent on query nesting.
    if shared {
        return Condition::Shared;
    }
    let mut seen = HashSet::new();
    children.retain(|id| seen.insert(*id));
    match children.as_slice() {
        [] if and => Condition::All,
        [] => Condition::Empty,
        [child] => Condition::Node(*child),
        _ => {
            let flat = children
                .iter()
                .all(|&id| matches!(nodes[id], Node::Term(_)));
            // A homogeneous group can absorb other groups of the same
            // operator. An alternating group may contain only flat groups.
            if children
                .iter()
                .any(|&id| matches!(nodes[id], Node::Boolean { flat: false, .. }))
            {
                return Condition::Shared;
            }
            let id = nodes.len();
            nodes.push(Node::Boolean {
                and,
                children,
                flat,
            });
            Condition::Node(id)
        }
    }
}

fn serialize(id: usize, nodes: &[Node], output: &mut String, max_bytes: usize) -> bool {
    match &nodes[id] {
        Node::Term(gram) => output.push_str(gram),
        Node::Boolean { and, children, .. } => {
            output.push('(');
            let join = if *and { " AND " } else { " OR " };
            for (position, &child) in children.iter().enumerate() {
                if position != 0 {
                    output.push_str(join);
                }
                if !serialize(child, nodes, output, max_bytes) {
                    return false;
                }
            }
            output.push(')');
        }
    }
    output.len() <= max_bytes
}
