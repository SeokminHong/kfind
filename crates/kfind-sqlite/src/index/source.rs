use std::fmt::{self, Write};

use kfind::CandidatePlan;
use rusqlite::types::Value;
use rusqlite::{Connection, Result, TransactionBehavior, params};

use super::{plan, register_grams};
use crate::user_error;

// The external source metadata has its own format. Its postings use the
// original gram encoding shared with IndexedStore.
const SOURCE_FORMAT: i64 = 1;

/// A named index over one existing main-schema table field.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceIndexSpec<'a> {
    pub name: &'a str,
    pub table: &'a str,
    pub id: &'a str,
    pub text: &'a str,
}

/// An independent FTS index whose originals remain in the caller's table.
pub struct SourceIndex<'db> {
    db: &'db Connection,
    names: Names,
}

/// A candidate subquery returning one integer column named `id`.
pub struct CandidateIds(plan::SearchSql);

impl CandidateIds {
    /// SQL suitable for use inside a CTE or a parenthesized subquery.
    #[must_use]
    pub fn sql(&self) -> &str {
        &self.0.statement
    }

    /// Bind these values at positions 1 onward, then bind caller SQL values.
    #[must_use]
    pub fn parameters(&self) -> &[Value] {
        &self.0.parameters
    }
}

/// Registers gram encoding on a writer connection.
///
/// Enable SQLite recursive triggers before registering, so a REPLACE conflict
/// also removes the replaced document's postings.
pub fn register_source_index_writer(db: &Connection) -> Result<()> {
    let recursive: bool = db.query_row("PRAGMA recursive_triggers", [], |row| row.get(0))?;
    if !recursive {
        return Err(user_error(SourceError(
            "source index writes require recursive_triggers",
        )));
    }
    register_grams(db)
}

impl<'db> SourceIndex<'db> {
    /// Installs triggers and builds postings from existing data atomically.
    pub fn create(db: &'db mut Connection, spec: SourceIndexSpec<'_>) -> Result<Self> {
        let names = Names::new(spec.name)?;
        register_source_index_writer(db)?;
        let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        validate_source(&transaction, spec)?;
        transaction.execute_batch(&names.schema(spec))?;
        transaction.execute(
            &format!("INSERT INTO main.{} VALUES (?1, ?2, ?3, ?4)", names.meta),
            params![SOURCE_FORMAT, spec.table, spec.id, spec.text],
        )?;
        names.command(&transaction, "rebuild", None)?;
        transaction.commit()?;
        Ok(Self { db, names })
    }

    /// Opens one index using the table and field recorded at creation.
    pub fn open(db: &'db Connection, name: &str) -> Result<Self> {
        let names = Names::new(name)?;
        names.validate(db, name)?;
        register_grams(db)?;
        Ok(Self { db, names })
    }

    /// Returns a safe candidate restriction. `None` means use the entire
    /// caller SQL scope. All values in a restriction are bound parameters.
    pub fn candidate_ids(&self, plan: &CandidatePlan<'_>) -> Result<Option<CandidateIds>> {
        plan::candidate_ids(self.db, plan, &self.names.fts).map(|result| result.map(CandidateIds))
    }

    pub fn rebuild(&self) -> Result<()> {
        self.names.command(self.db, "rebuild", None)
    }

    pub fn check_integrity(&self) -> Result<()> {
        self.names.command(self.db, "integrity-check", Some(1))
    }

    /// Removes the named FTS index, metadata, view, and maintenance triggers.
    pub fn drop_index(db: &mut Connection, name: &str) -> Result<()> {
        let names = Names::new(name)?;
        let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        names.validate(&transaction, name)?;
        let Names {
            meta,
            fts,
            content,
            insert,
            update,
            delete,
        } = names;
        transaction.execute_batch(&format!(
            "DROP TRIGGER main.{insert}; DROP TRIGGER main.{update}; DROP TRIGGER main.{delete};
             DROP TABLE main.{fts}; DROP VIEW main.{content}; DROP TABLE main.{meta};"
        ))?;
        transaction.commit()
    }
}

struct Names {
    meta: String,
    fts: String,
    content: String,
    insert: String,
    update: String,
    delete: String,
}

impl Names {
    fn new(name: &str) -> Result<Self> {
        if name.is_empty() {
            return Err(user_error(SourceError("source index name cannot be empty")));
        }
        let mut prefix = "kfind_source_".to_owned();
        for byte in name.bytes() {
            write!(&mut prefix, "{byte:02x}").expect("writing into a String cannot fail");
        }
        Ok(Self {
            meta: format!("{prefix}_meta"),
            fts: format!("{prefix}_fts"),
            content: format!("{prefix}_content"),
            insert: format!("{prefix}_insert"),
            update: format!("{prefix}_update"),
            delete: format!("{prefix}_delete"),
        })
    }

    fn schema(&self, spec: SourceIndexSpec<'_>) -> String {
        let Self {
            meta,
            fts,
            content,
            insert,
            update,
            delete,
        } = self;
        let table = identifier(spec.table);
        let id = identifier(spec.id);
        let text = identifier(spec.text);
        let changed = format!(
            "old.{id} IS NOT new.{id} OR CAST(old.{text} AS BLOB) IS NOT CAST(new.{text} AS BLOB)"
        );
        let require_recursive = "SELECT CASE WHEN (SELECT recursive_triggers FROM pragma_recursive_triggers()) IS NOT 1
                                 THEN RAISE(ABORT, 'source index writes require recursive_triggers') END;";
        format!(
            "CREATE TABLE main.{meta}(version INTEGER, source TEXT, id TEXT, body TEXT) STRICT;
             CREATE VIEW main.{content} AS SELECT {id} AS id, kfind_gram_terms({text}) AS tokens FROM main.{table};
             CREATE VIRTUAL TABLE main.{fts} USING fts5(tokens, content='{content}', content_rowid='id', tokenize='ascii', detail=none);
             CREATE TRIGGER main.{insert} AFTER INSERT ON main.{table} BEGIN
                {require_recursive}
                INSERT INTO {fts}(rowid,tokens) VALUES(new.{id}, kfind_gram_terms(new.{text}));
             END;
             CREATE TRIGGER main.{update} AFTER UPDATE ON main.{table} BEGIN
                {require_recursive}
                INSERT INTO {fts}({fts},rowid,tokens)
                    SELECT 'delete', old.{id}, kfind_gram_terms(old.{text}) WHERE {changed};
                INSERT INTO {fts}(rowid,tokens)
                    SELECT new.{id}, kfind_gram_terms(new.{text}) WHERE {changed};
             END;
             CREATE TRIGGER main.{delete} AFTER DELETE ON main.{table} BEGIN
                INSERT INTO {fts}({fts},rowid,tokens) VALUES('delete', old.{id}, kfind_gram_terms(old.{text}));
             END;"
        )
    }

    fn validate(&self, db: &Connection, name: &str) -> Result<()> {
        let (version, table, id, text): (i64, String, String, String) = db.query_row(
            &format!("SELECT version, source, id, body FROM main.{}", self.meta),
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        if version != SOURCE_FORMAT {
            return Err(user_error(SourceError("unsupported source index format")));
        }
        validate_source(
            db,
            SourceIndexSpec {
                name,
                table: &table,
                id: &id,
                text: &text,
            },
        )?;
        let count: i64 = db.query_row(
            "SELECT count(*) FROM main.sqlite_schema
             WHERE (type='trigger' AND tbl_name=?1 COLLATE NOCASE AND name IN (?2, ?3, ?4))
                OR (type='view' AND name=?5)
                OR (type='table' AND name=?6)",
            params![
                table,
                self.insert,
                self.update,
                self.delete,
                self.content,
                self.fts
            ],
            |row| row.get(0),
        )?;
        if count != 5 {
            return Err(user_error(SourceError("source index schema is incomplete")));
        }
        Ok(())
    }

    fn command(&self, db: &Connection, command: &str, rank: Option<i64>) -> Result<()> {
        let fts = &self.fts;
        db.execute(
            &format!("INSERT INTO main.{fts}({fts}, rank) VALUES(?1, ?2)"),
            params![command, rank],
        )?;
        Ok(())
    }
}

fn validate_source(db: &Connection, spec: SourceIndexSpec<'_>) -> Result<()> {
    if [spec.table, spec.id, spec.text]
        .iter()
        .any(|name| name.is_empty() || name.contains('\0'))
    {
        return Err(user_error(SourceError(
            "invalid source table or column identifier",
        )));
    }
    let valid: bool = db.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM pragma_table_list
            WHERE schema='main' AND name=?1 COLLATE NOCASE AND type='table' AND wr=0
         ) AND EXISTS(
            SELECT 1 FROM pragma_table_xinfo(?1,'main') WHERE name=?2 COLLATE NOCASE
                AND type='INTEGER' COLLATE NOCASE AND pk=1
         ) AND NOT EXISTS(
            SELECT 1 FROM pragma_index_list(?1,'main') WHERE origin='pk'
         ) AND EXISTS(
            SELECT 1 FROM pragma_table_xinfo(?1,'main') WHERE name=?3 COLLATE NOCASE
                AND type='TEXT' COLLATE NOCASE
         )",
        params![spec.table, spec.id, spec.text],
        |row| row.get(0),
    )?;
    if valid {
        Ok(())
    } else {
        Err(user_error(SourceError(
            "source requires a main-schema rowid table, INTEGER PRIMARY KEY alias and TEXT column",
        )))
    }
}

fn identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

#[derive(Debug)]
struct SourceError(&'static str);

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for SourceError {}
