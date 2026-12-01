use std::collections::HashMap;
use std::fmt::Write;

use kfind::{CandidateExpr, CandidatePlan};
use rusqlite::limits::Limit;
use rusqlite::types::Value;
use rusqlite::{Connection, Result};

use super::grams;

mod boolean;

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

enum Lowered {
    All,
    None,
    Boolean(String),
    Select {
        ctes: String,
        root: usize,
        parameters: Vec<Value>,
    },
}

pub(super) fn candidate_ids(
    db: &Connection,
    plan: &CandidatePlan<'_>,
    fts: &str,
) -> Result<Option<SearchSql>> {
    let query = match lower(db, plan, fts, 0)? {
        Lowered::All => return Ok(None),
        Lowered::None => SearchSql {
            statement: "SELECT NULL AS id WHERE 0".to_owned(),
            parameters: Vec::new(),
        },
        Lowered::Boolean(expression) => SearchSql {
            statement: format!("SELECT rowid AS id FROM main.{fts}(?1)"),
            parameters: vec![Value::Text(expression)],
        },
        Lowered::Select {
            ctes,
            root,
            parameters,
        } => SearchSql {
            statement: format!("WITH {ctes} SELECT id FROM q{root}"),
            parameters,
        },
    };
    let max_sql = usize::try_from(db.limit(Limit::SQLITE_LIMIT_SQL_LENGTH)?).unwrap_or(0);
    Ok((query.statement.len() <= max_sql).then_some(query))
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
        let sql = match lower(db, plan, "kfind_grams", usize::from(after_id.is_some()))? {
                Lowered::All => Self::scan(after_id),
                Lowered::None => Self {
                    statement: "SELECT id, body FROM main.kfind_documents WHERE 0".to_owned(),
                    parameters: Vec::new(),
                },
                Lowered::Boolean(expression) => Self::ordered(
                    "SELECT q.rowid, d.body FROM main.kfind_grams(?1) AS q LEFT JOIN main.kfind_documents AS d ON d.id=q.rowid".to_owned(),
                    "q.rowid",
                    vec![Value::Text(expression)],
                    after_id,
                ),
                Lowered::Select {
                    ctes,
                    root,
                    parameters,
                } => {
                    Self::ordered(
                        format!(
                            "WITH {ctes} SELECT q.id, d.body FROM q{root} AS q LEFT JOIN main.kfind_documents AS d ON d.id=q.id"
                        ),
                        "q.id",
                        parameters,
                        after_id,
                    )
                }
            };
        let max_sql = usize::try_from(db.limit(Limit::SQLITE_LIMIT_SQL_LENGTH)?).unwrap_or(0);
        Ok(if sql.statement.len() > max_sql {
            Self::scan(after_id)
        } else {
            sql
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

fn lower(
    db: &Connection,
    plan: &CandidatePlan<'_>,
    fts: &str,
    reserved_parameters: usize,
) -> Result<Lowered> {
    let variable_limit =
        usize::try_from(db.limit(Limit::SQLITE_LIMIT_VARIABLE_NUMBER)?).unwrap_or(0);
    // SQLite can prepare internal FTS statements with two bindings.
    if variable_limit < 2 {
        return Ok(Lowered::All);
    }
    let max_parameters = variable_limit.saturating_sub(reserved_parameters);
    if max_parameters != 0 {
        let max_bytes = usize::try_from(db.limit(Limit::SQLITE_LIMIT_LENGTH)?).unwrap_or(0);
        use boolean::Predicate;
        match boolean::expression(plan, max_bytes) {
            Predicate::All => return Ok(Lowered::All),
            Predicate::Empty => return Ok(Lowered::None),
            Predicate::Match(text) => return Ok(Lowered::Boolean(text)),
            Predicate::Shared => {}
        }
    }
    let max_clauses = usize::try_from(db.limit(Limit::SQLITE_LIMIT_COMPOUND_SELECT)?).unwrap_or(0);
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
                            "q{id} AS (SELECT rowid AS id FROM main.{fts} WHERE {fts} MATCH ?{})",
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
        Condition::All => Lowered::All,
        Condition::None => Lowered::None,
        Condition::Select(root) => Lowered::Select {
            ctes: selects.join(","),
            root,
            parameters,
        },
    })
}
