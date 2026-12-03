use std::fmt;
use std::ops::ControlFlow;

use kfind::expert::MorphologyMatcher as Matcher;
use kfind::{RoutedMatch, SearchDiagnostics};
use rusqlite::functions::FunctionFlags;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension, Result, Rows, params, params_from_iter};

use crate::user_error;

use self::plan::SearchSql;

mod grams;
mod plan;
mod source;

pub use source::{CandidateIds, SourceIndex, SourceIndexSpec, register_source_index_writer};

const FORMAT_VERSION: i64 = 1;
const SCHEMA: &str = include_str!("index/schema.sql");

/// A caller-owned SQLite connection with an installed kfind document index.
///
/// Use the store's write methods to maintain the index. Each write participates
/// in the caller's SQLite transaction if one is open.
pub struct IndexedStore<'connection> {
    db: &'connection Connection,
}

/// Selects how a search obtains candidate documents.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SearchMode {
    #[default]
    Indexed,
    Scan,
}

/// Caller-selected search scope and result memory limit.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SearchOptions {
    pub mode: SearchMode,
    /// Skip IDs at or below this cursor. For a consistent multi-page snapshot,
    /// execute all pages in one read transaction.
    pub after_id: Option<i64>,
    /// Return an error if a document has more matches than this limit.
    pub max_matches_per_document: Option<usize>,
}

impl From<SearchMode> for SearchOptions {
    fn from(mode: SearchMode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }
}

/// A verified document and all of its routed matcher results.
#[derive(Debug, Eq, PartialEq)]
pub struct VerifiedDocument {
    pub id: i64,
    pub matches: Vec<RoutedMatch>,
}

/// Completion and verifier diagnostics for the executed search scope.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SearchStatus {
    pub exhausted: bool,
    pub structural_verification_incomplete: bool,
}

impl<'connection> IndexedStore<'connection> {
    /// Creates an empty index and document table in the connection's main database.
    pub fn create(db: &'connection mut Connection) -> Result<Self> {
        register_grams(db)?;
        let transaction = db.transaction()?;
        transaction.execute_batch(SCHEMA)?;
        transaction.execute(
            "INSERT INTO main.kfind_index_format(id, version) VALUES(1, ?1)",
            [FORMAT_VERSION],
        )?;
        transaction.commit()?;
        Ok(Self { db })
    }

    /// Opens the index and validates its format version and required schema objects.
    pub fn open(db: &'connection Connection) -> Result<Self> {
        let version: Option<i64> = db
            .query_row(
                "SELECT version FROM main.kfind_index_format WHERE id=1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if version != Some(FORMAT_VERSION) {
            return Err(user_error(IndexFormat { version }));
        }
        let schema_objects: i64 = db.query_row(
            "SELECT count(*) FROM main.sqlite_schema
             WHERE (type='trigger' AND tbl_name='kfind_documents' AND name IN (
                  'kfind_documents_insert', 'kfind_documents_update', 'kfind_documents_delete'))
                OR (type='table' AND name IN ('kfind_documents', 'kfind_grams'))
                OR (type='view' AND name='kfind_index_content')",
            [],
            |row| row.get(0),
        )?;
        if schema_objects != 6 {
            return Err(user_error(MissingIndexSchema));
        }
        register_grams(db)?;
        Ok(Self { db })
    }

    /// Adds or replaces a document and its gram postings in one statement.
    pub fn upsert(&self, id: i64, body: &str) -> Result<()> {
        self.db
            .prepare_cached(
                "INSERT INTO main.kfind_documents(id, body) VALUES(?1, ?2)
             ON CONFLICT(id) DO UPDATE SET body=excluded.body
             WHERE kfind_documents.body IS NOT excluded.body",
            )?
            .execute(params![id, body])?;
        Ok(())
    }

    /// Removes a document and its gram postings in one statement.
    pub fn delete(&self, id: i64) -> Result<bool> {
        self.db
            .prepare_cached("DELETE FROM main.kfind_documents WHERE id=?1")?
            .execute([id])
            .map(|count| count != 0)
    }

    /// Rebuilds the gram index from the current document table.
    pub fn rebuild(&self) -> Result<()> {
        self.db.execute(
            "INSERT INTO main.kfind_grams(kfind_grams) VALUES('rebuild')",
            [],
        )?;
        Ok(())
    }

    /// Asks FTS5 to verify the index contents against the document table.
    pub fn check_integrity(&self) -> Result<()> {
        self.db.execute(
            "INSERT INTO main.kfind_grams(kfind_grams, rank) VALUES('integrity-check', 1)",
            [],
        )?;
        Ok(())
    }

    /// Verifies candidates in ascending document ID order in one SQLite snapshot.
    ///
    /// The visitor runs after verification. Breaking stops the search and sets
    /// `exhausted` to false. SQLite interruption and query errors return `Err`.
    pub fn search(
        &self,
        matcher: &Matcher,
        options: impl Into<SearchOptions>,
        visit: impl FnMut(VerifiedDocument) -> ControlFlow<()>,
    ) -> Result<SearchStatus> {
        let options = options.into();
        let plan = match options.mode {
            SearchMode::Indexed => {
                SearchSql::indexed(self.db, &matcher.candidate_plan(), options.after_id)?
            }
            SearchMode::Scan => SearchSql::scan(options.after_id),
        };
        let mut stmt = self.db.prepare_cached(&plan.statement)?;
        let mut rows = stmt.query(params_from_iter(&plan.parameters))?;
        verify_selected(
            &mut rows,
            matcher,
            options.max_matches_per_document,
            false,
            visit,
        )
    }
}

/// Verifies rows selected by caller-owned SQL.
///
/// Columns 0 and 1 must contain the integer ID and original TEXT. NULL
/// originals are skipped. The caller owns deduplication, order and snapshot.
pub fn verify_rows(
    rows: &mut Rows<'_>,
    matcher: &Matcher,
    max_matches_per_document: Option<usize>,
    visit: impl FnMut(VerifiedDocument) -> ControlFlow<()>,
) -> Result<SearchStatus> {
    verify_selected(rows, matcher, max_matches_per_document, true, visit)
}

fn verify_selected(
    rows: &mut Rows<'_>,
    matcher: &Matcher,
    max_matches: Option<usize>,
    nullable: bool,
    mut visit: impl FnMut(VerifiedDocument) -> ControlFlow<()>,
) -> Result<SearchStatus> {
    let diagnostics = SearchDiagnostics::default();
    let mut exhausted = true;
    while let Some(row) = rows.next()? {
        let body = row.get_ref(1)?;
        if nullable && body == ValueRef::Null {
            continue;
        }
        let body = body.as_str().map_err(user_error)?;
        let matches = matcher
            .find_all_with_routes_limit_and_diagnostics(
                body.as_bytes(),
                max_matches.unwrap_or(usize::MAX),
                &diagnostics,
            )
            .map_err(user_error)?;
        if !matches.is_empty()
            && visit(VerifiedDocument {
                id: row.get(0)?,
                matches,
            })
            .is_break()
        {
            exhausted = false;
            break;
        }
    }
    Ok(SearchStatus {
        exhausted,
        structural_verification_incomplete: diagnostics.structural_verification_incomplete(),
    })
}

fn register_grams(db: &Connection) -> Result<()> {
    db.create_scalar_function(
        "kfind_gram_terms",
        1,
        FunctionFlags::SQLITE_UTF8
            | FunctionFlags::SQLITE_DETERMINISTIC
            | FunctionFlags::SQLITE_INNOCUOUS,
        |context| {
            let raw = context.get_raw(0);
            if raw == ValueRef::Null {
                return Ok(String::new());
            }
            raw.as_str().map(grams::terms).map_err(user_error)
        },
    )
}

#[derive(Debug)]
struct IndexFormat {
    version: Option<i64>,
}

impl fmt::Display for IndexFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "kfind index format {:?}, expected {FORMAT_VERSION}",
            self.version
        )
    }
}

impl std::error::Error for IndexFormat {}

#[derive(Debug)]
struct MissingIndexSchema;

impl fmt::Display for MissingIndexSchema {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("kfind index schema is incomplete")
    }
}

impl std::error::Error for MissingIndexSchema {}
