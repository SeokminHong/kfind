use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use kfind::{CandidateExpr, CandidatePlan};
use rusqlite::{Connection, OptionalExtension, Result};

enum Condition {
    All,
    Empty,
    Text(String),
}

pub fn expression(db: &Connection, plan: &CandidatePlan<'_>, mode: &str) -> Result<Option<String>> {
    let mut formatted = Vec::with_capacity(plan.nodes().len());
    let mut frequencies = HashMap::new();
    for node in plan.nodes() {
        let value = match node {
            CandidateExpr::None => Condition::Empty,
            CandidateExpr::Contains(anchor) => {
                let Ok(text) = std::str::from_utf8(anchor) else {
                    formatted.push(Condition::All);
                    continue;
                };
                let mut grams = max_grams(text);
                if mode != "ends" {
                    let mut seen = HashSet::new();
                    grams.retain(|gram| seen.insert(gram.clone()));
                }
                match mode {
                    "boolean" | "factor" => {
                        grams.truncate(1);
                    }
                    "ends" => {
                        if grams.len() > 2 {
                            let end = grams.pop().expect("at least three grams");
                            grams.truncate(1);
                            if grams[0] != end {
                                grams.push(end);
                            }
                        }
                    }
                    "rare" | "rare2" => {
                        let mut lookup =
                            db.prepare_cached("SELECT doc FROM temp.bench_vocab WHERE term=?1")?;
                        for term in &grams {
                            if !frequencies.contains_key(term) {
                                let count: Option<i64> =
                                    lookup.query_row([term], |row| row.get(0)).optional()?;
                                frequencies.insert(term.clone(), count.unwrap_or(0));
                            }
                        }
                        grams.sort_unstable_by_key(|term| frequencies[term]);
                        grams.truncate(if mode == "rare" { 1 } else { 2 });
                    }
                    _ => {}
                }
                if grams.is_empty() {
                    Condition::All
                } else if grams.len() == 1 {
                    Condition::Text(grams.pop().expect("one gram"))
                } else {
                    Condition::Text(format!("({})", grams.join(" AND ")))
                }
            }
            CandidateExpr::And(children) | CandidateExpr::Or(children) => combine(
                children,
                &formatted,
                matches!(node, CandidateExpr::And(_)),
                mode == "factor",
            ),
            _ => Condition::All,
        };
        formatted.push(value);
    }
    Ok(match formatted.pop().expect("plan always has a root") {
        Condition::All => None,
        Condition::Empty => Some("z".into()),
        Condition::Text(text) => Some(text),
    })
}

fn combine(children: &[usize], nodes: &[Condition], and: bool, dedup: bool) -> Condition {
    let mut parts = Vec::new();
    let mut seen = HashSet::new();
    for &child in children {
        match &nodes[child] {
            Condition::All if !and => return Condition::All,
            Condition::Empty if and => return Condition::Empty,
            Condition::Text(text) if !dedup || seen.insert(text) => parts.push(text.as_str()),
            _ => {}
        }
    }
    match parts.as_slice() {
        [] if and => Condition::All,
        [] => Condition::Empty,
        [only] => Condition::Text((*only).to_owned()),
        _ => Condition::Text(format!(
            "({})",
            parts.join(if and { " AND " } else { " OR " })
        )),
    }
}

fn max_grams(text: &str) -> Vec<String> {
    let boundaries = text
        .char_indices()
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect::<Vec<_>>();
    let width = boundaries.len().saturating_sub(1).min(3);
    if width == 0 {
        return Vec::new();
    }
    let mut terms = Vec::new();
    for window in boundaries.windows(width + 1) {
        let gram = &text[window[0]..window[width]];
        let mut term = String::from("g");
        for byte in gram.bytes() {
            write!(term, "{byte:02x}").expect("writing into a String cannot fail");
        }
        terms.push(term);
    }
    terms
}
