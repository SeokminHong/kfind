use std::collections::HashMap;
use std::fmt::Write;

use kfind::{CandidateExpr, CandidatePlan};
use rusqlite::limits::Limit;
use rusqlite::types::Value;
use rusqlite::{Connection, Result};

use super::grams;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Condition {
    All,
    None,
    Select(usize),
}

pub(super) struct SearchSql {
    pub statement: String,
    pub parameters: Vec<Value>,
}

impl SearchSql {
    pub(super) fn scan(after_id: Option<i64>) -> Self {
        Self::ordered(
            "SELECT d.id, d.body FROM main.kfind_documents AS d".to_owned(),
            "d.id",
            Vec::new(),
            after_id,
        )
    }

    pub(super) fn indexed(
        db: &Connection,
        plan: &CandidatePlan<'_>,
        after_id: Option<i64>,
    ) -> Result<Self> {
        let max_clauses =
            usize::try_from(db.limit(Limit::SQLITE_LIMIT_COMPOUND_SELECT)?).unwrap_or(0);
        let max_parameters = usize::try_from(db.limit(Limit::SQLITE_LIMIT_VARIABLE_NUMBER)?)
            .unwrap_or(0)
            .saturating_sub(usize::from(after_id.is_some()));
        let mut terms = HashMap::new();
        let mut conditions = Vec::with_capacity(plan.nodes().len());
        let mut selects = Vec::new();
        let mut parameters = Vec::new();
        for node in plan.nodes() {
            let condition = match node {
                CandidateExpr::Contains(anchor) => {
                    if let Some(term) = grams::probe(anchor)
                        && parameters.len() < max_parameters
                    {
                        *terms.entry(term.clone()).or_insert_with(|| {
                            let id = selects.len();
                            parameters.push(Value::Text(term));
                            selects.push(format!(
                                "q{id} AS (SELECT rowid AS id FROM main.kfind_grams WHERE kfind_grams MATCH ?{})",
                                parameters.len()
                            ));
                            Condition::Select(id)
                        })
                    } else {
                        Condition::All
                    }
                }
                CandidateExpr::None => Condition::None,
                CandidateExpr::And(children) | CandidateExpr::Or(children) => {
                    let (identity, absorbing, operator) = if matches!(node, CandidateExpr::And(_)) {
                        (Condition::All, Condition::None, " INTERSECT ")
                    } else {
                        (Condition::None, Condition::All, " UNION ")
                    };
                    let mut inputs = children
                        .iter()
                        .map(|&child| conditions[child])
                        .filter(|&child| child != identity)
                        .collect::<Vec<_>>();
                    if inputs.contains(&absorbing) {
                        absorbing
                    } else {
                        inputs.sort_unstable();
                        inputs.dedup();
                        match inputs.as_slice() {
                            [] => identity,
                            [only] => *only,
                            _ if inputs.len() > max_clauses => Condition::All,
                            _ => {
                                let id = selects.len();
                                let statements = inputs.into_iter().map(|child| {
                                    let Condition::Select(child) = child else {
                                        unreachable!("constant conditions are simplified before SQL generation");
                                    };
                                    format!("SELECT id FROM q{child}")
                                }).collect::<Vec<_>>();
                                selects.push(format!("q{id} AS ({})", statements.join(operator)));
                                Condition::Select(id)
                            }
                        }
                    }
                }
                _ => Condition::All,
            };
            conditions.push(condition);
        }
        Ok(match conditions[plan.root()] {
            Condition::All => Self::scan(after_id),
            Condition::None => Self {
                statement: "SELECT id, body FROM main.kfind_documents WHERE 0".to_owned(),
                parameters: Vec::new(),
            },
            Condition::Select(id) => {
                let sql = Self::ordered(
                    format!(
                        "WITH {} SELECT q.id, d.body FROM q{id} AS q LEFT JOIN main.kfind_documents AS d ON d.id=q.id",
                        selects.join(",")
                    ),
                    "q.id",
                    parameters,
                    after_id,
                );
                let max_sql =
                    usize::try_from(db.limit(Limit::SQLITE_LIMIT_SQL_LENGTH)?).unwrap_or(0);
                if sql.statement.len() > max_sql {
                    Self::scan(after_id)
                } else {
                    sql
                }
            }
        })
    }

    fn ordered(
        mut statement: String,
        id_column: &str,
        mut parameters: Vec<Value>,
        after_id: Option<i64>,
    ) -> Self {
        if let Some(id) = after_id {
            parameters.push(Value::Integer(id));
            write!(&mut statement, " WHERE {id_column} > ?{}", parameters.len())
                .expect("writing into a String cannot fail");
        }
        write!(&mut statement, " ORDER BY {id_column}").expect("writing into a String cannot fail");
        Self {
            statement,
            parameters,
        }
    }
}
