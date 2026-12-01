use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use kfind::{CandidateExpr, CandidatePlan};
use rusqlite::limits::Limit;
use rusqlite::types::Value;
use rusqlite::{Connection, Result, params, params_from_iter};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Variant {
    Direct,
    Udf,
    Trigram,
    EncodedFts,
    Postings,
    Hybrid,
}

impl Variant {
    pub const ALL: [Self; 6] = [
        Self::Direct,
        Self::Udf,
        Self::Trigram,
        Self::EncodedFts,
        Self::Postings,
        Self::Hybrid,
    ];

    pub fn create(self, db: &Connection) -> Result<()> {
        if matches!(self, Self::Trigram | Self::Hybrid) {
            db.execute_batch(
                "CREATE VIRTUAL TABLE trigrams USING fts5(body, tokenize='trigram case_sensitive 1', detail=none, content='')",
            )?;
        }
        if self == Self::EncodedFts {
            db.execute_batch(
                "CREATE VIRTUAL TABLE terms USING fts5(tokens, tokenize='ascii', detail=none, content='')",
            )?;
        }
        if matches!(self, Self::Postings | Self::Hybrid) {
            db.execute_batch(
                "CREATE TABLE postings(gram BLOB NOT NULL, id INTEGER NOT NULL, PRIMARY KEY(gram, id)) WITHOUT ROWID",
            )?;
        }
        Ok(())
    }

    pub fn insert(self, db: &Connection, id: i64, body: &str) -> Result<()> {
        if matches!(self, Self::Trigram | Self::Hybrid) {
            db.prepare_cached("INSERT INTO trigrams(rowid, body) VALUES(?1, ?2)")?
                .execute(params![id, body.replace('\0', "�")])?;
        }
        match self {
            Self::EncodedFts => {
                let terms = grams(body, 3)
                    .into_iter()
                    .map(encode)
                    .collect::<Vec<_>>()
                    .join(" ");
                db.prepare_cached("INSERT INTO terms(rowid, tokens) VALUES(?1, ?2)")?
                    .execute(params![id, terms])?;
            }
            Self::Postings | Self::Hybrid => {
                let mut stmt =
                    db.prepare_cached("INSERT INTO postings(gram, id) VALUES(?1, ?2)")?;
                let max = if self == Self::Postings { 3 } else { 2 };
                for gram in grams(body, max) {
                    stmt.execute(params![gram.as_bytes(), id])?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn delete(self, db: &Connection, id: i64, body: &str) -> Result<()> {
        if matches!(self, Self::Trigram | Self::Hybrid) {
            db.prepare_cached(
                "INSERT INTO trigrams(trigrams, rowid, body) VALUES('delete', ?1, ?2)",
            )?
            .execute(params![id, body.replace('\0', "�")])?;
        }
        match self {
            Self::EncodedFts => {
                let terms = grams(body, 3)
                    .into_iter()
                    .map(encode)
                    .collect::<Vec<_>>()
                    .join(" ");
                db.prepare_cached(
                    "INSERT INTO terms(terms, rowid, tokens) VALUES('delete', ?1, ?2)",
                )?
                .execute(params![id, terms])?;
            }
            Self::Postings | Self::Hybrid => {
                let mut stmt = db.prepare_cached("DELETE FROM postings WHERE gram=?1 AND id=?2")?;
                let max = if self == Self::Postings { 3 } else { 2 };
                for gram in grams(body, max) {
                    stmt.execute(params![gram.as_bytes(), id])?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn probe(self, anchor: &[u8]) -> Option<(&'static str, Value)> {
        let text = std::str::from_utf8(anchor).ok()?;
        let mut positions = text.char_indices();
        let end = positions.nth(3).map_or(text.len(), |(index, _)| index);
        let gram = &text[..end];
        let trigram = gram.chars().count() == 3;
        match self {
            Self::Trigram | Self::Hybrid if trigram && !gram.contains('\0') => Some((
                "SELECT rowid AS id FROM trigrams WHERE trigrams MATCH",
                Value::Text(format!("\"{}\"", gram.replace('"', "\"\""))),
            )),
            Self::Trigram | Self::Direct | Self::Udf => None,
            Self::EncodedFts => Some((
                "SELECT rowid AS id FROM terms WHERE terms MATCH",
                Value::Text(encode(gram)),
            )),
            Self::Postings | Self::Hybrid => {
                if self == Self::Hybrid && trigram {
                    return None;
                }
                Some((
                    "SELECT id FROM postings WHERE gram =",
                    Value::Blob(gram.as_bytes().to_vec()),
                ))
            }
        }
    }
}

fn grams(text: &str, max: usize) -> HashSet<&str> {
    let mut result = HashSet::new();
    for (start, _) in text.char_indices() {
        let suffix = &text[start..];
        let ends = suffix
            .char_indices()
            .map(|(index, _)| index)
            .skip(1)
            .chain([suffix.len()]);
        result.extend(ends.take(max).map(|end| &suffix[..end]));
    }
    result
}

fn encode(gram: &str) -> String {
    let mut term = String::with_capacity(1 + gram.len() * 2);
    term.push('g');
    for byte in gram.bytes() {
        write!(&mut term, "{byte:02x}").expect("writing into a String cannot fail");
    }
    term
}

pub struct CandidateSql {
    statement: String,
    params: Vec<Value>,
}

impl CandidateSql {
    pub fn plan(variant: Variant, plan: &CandidatePlan<'_>, db: &Connection) -> Result<Self> {
        let mut queries = Vec::new();
        let mut params = Vec::new();
        let mut probes = HashMap::<(&str, Vec<u8>), usize>::new();
        let mut nodes = Vec::with_capacity(plan.nodes().len());
        let max_clauses =
            usize::try_from(db.limit(Limit::SQLITE_LIMIT_COMPOUND_SELECT)?).unwrap_or(0);
        let max_params =
            usize::try_from(db.limit(Limit::SQLITE_LIMIT_VARIABLE_NUMBER)?).unwrap_or(0);
        for node in plan.nodes() {
            let reference = match node {
                CandidateExpr::None => Reference::Empty,
                CandidateExpr::Contains(anchor) => match variant.probe(anchor) {
                    Some((sql, value)) if params.len() < max_params => {
                        let bytes = match &value {
                            Value::Text(text) => text.as_bytes(),
                            Value::Blob(bytes) => bytes,
                            _ => unreachable!("probe values are bytes or encoded terms"),
                        };
                        let id = *probes.entry((sql, bytes.to_vec())).or_insert_with(|| {
                            let id = queries.len();
                            params.push(value);
                            queries.push(format!("q{id} AS ({sql} ?{})", params.len()));
                            id
                        });
                        Reference::Query(id)
                    }
                    _ => Reference::All,
                },
                CandidateExpr::And(items) | CandidateExpr::Or(items) => {
                    let intersect = matches!(node, CandidateExpr::And(_));
                    let (identity, absorbing, operator) = if intersect {
                        (Reference::All, Reference::Empty, " INTERSECT ")
                    } else {
                        (Reference::Empty, Reference::All, " UNION ")
                    };
                    let children = items.iter().map(|&child| nodes[child]);
                    if children.clone().any(|child| child == absorbing) {
                        absorbing
                    } else {
                        let mut unique: Vec<_> =
                            children.filter(|child| *child != identity).collect();
                        unique.sort_unstable();
                        unique.dedup();
                        match unique.as_slice() {
                            [] => identity,
                            [child] => *child,
                            _ if unique.len() > max_clauses => Reference::All,
                            _ => {
                                let id = queries.len();
                                let selects = unique
                                    .into_iter()
                                    .map(|child| match child {
                                        Reference::Query(query) => {
                                            format!("SELECT id FROM q{query}")
                                        }
                                        _ => unreachable!("constant conditions were simplified"),
                                    })
                                    .collect::<Vec<_>>();
                                queries.push(format!("q{id} AS ({})", selects.join(operator)));
                                Reference::Query(id)
                            }
                        }
                    }
                }
                _ => Reference::All,
            };
            nodes.push(reference);
        }
        let select = match nodes[plan.root()] {
            Reference::All => Self::scan(),
            Reference::Empty => Self {
                statement: "SELECT id FROM documents WHERE 0".to_owned(),
                params: Vec::new(),
            },
            Reference::Query(id) => Self {
                statement: format!(
                    "WITH {} SELECT id FROM q{id} ORDER BY id",
                    queries.join(",")
                ),
                params,
            },
        };
        Ok(select)
    }

    fn scan() -> Self {
        Self {
            statement: "SELECT id FROM documents ORDER BY id".to_owned(),
            params: Vec::new(),
        }
    }

    pub fn retrieve(&self, db: &Connection) -> Result<Vec<i64>> {
        let mut stmt = db.prepare_cached(&self.statement)?;
        stmt.query_map(params_from_iter(&self.params), |r| r.get(0))?
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Reference {
    All,
    Empty,
    Query(usize),
}
