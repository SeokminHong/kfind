use kfind::{CandidateExpr, CandidatePlan};
use serde::Serialize;
use wasm_bindgen::{JsError, JsValue};

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Node<'a> {
    All,
    None,
    Contains { text: &'a str },
    And { children: &'a [usize] },
    Or { children: &'a [usize] },
}

#[derive(Serialize)]
struct Plan<'a> {
    version: u8,
    root: usize,
    nodes: Vec<Node<'a>>,
}

pub(crate) fn serialize(plan: &CandidatePlan<'_>) -> Result<JsValue, JsError> {
    let nodes = plan
        .nodes()
        .iter()
        .map(|node| match node {
            CandidateExpr::None => Node::None,
            CandidateExpr::Contains(bytes) => {
                std::str::from_utf8(bytes).map_or(Node::All, |text| Node::Contains { text })
            }
            CandidateExpr::And(children) => Node::And { children },
            CandidateExpr::Or(children) => Node::Or { children },
            _ => Node::All,
        })
        .collect();
    serde_wasm_bindgen::to_value(&Plan {
        version: 1,
        root: plan.root(),
        nodes,
    })
    .map_err(|error| JsError::new(&format!("failed to serialize candidate plan: {error}")))
}
