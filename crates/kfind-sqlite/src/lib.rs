//! Application-level SQLite integration for kfind.

mod index;

pub use index::{
    CandidateIds, IndexedStore, SearchMode, SearchOptions, SearchStatus, SourceIndex,
    SourceIndexSpec, VerifiedDocument, register_source_index_writer, verify_rows,
};

use std::error::Error;
use std::fmt;
use std::sync::Arc;

use kfind::expert::{EngineExt, MorphologyMatcher as Matcher};
use kfind::{CompileOptions, Engine, ResourceBundle, RoutedMatch, SearchDiagnostics};
use rusqlite::functions::{Context, FunctionFlags};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, Error as SqlError, Result};
use serde_json::{Value, json};

/// Registers `kfind_match(body, query)` and `kfind_matches(body, query)`.
///
/// Resources and compile options are fixed for this registration. Both arguments
/// are UTF-8 SQL TEXT. Either argument being NULL returns NULL.
pub fn register_functions(
    connection: &Connection,
    resources: ResourceBundle<'_>,
    options: CompileOptions,
) -> Result<()> {
    let engine = Arc::new(Engine::with_resources(resources).map_err(user_error)?);
    let flags = FunctionFlags::SQLITE_UTF8
        | FunctionFlags::SQLITE_DETERMINISTIC
        | FunctionFlags::SQLITE_DIRECTONLY;
    let boolean_engine = Arc::clone(&engine);
    let boolean_options = options.clone();
    connection.create_scalar_function("kfind_match", 2, flags, move |context| {
        evaluate(
            context,
            &boolean_engine,
            &boolean_options,
            |matcher, body| {
                let diagnostics = SearchDiagnostics::default();
                let found = matcher
                    .find_all_with_routes_limit_and_diagnostics(body, 0, &diagnostics)
                    .is_err();
                if diagnostics.structural_verification_incomplete() {
                    return Err(user_error(IncompleteVerification));
                }
                Ok(found)
            },
        )
    })?;
    connection.create_scalar_function("kfind_matches", 2, flags, move |context| {
        evaluate(context, &engine, &options, |matcher, body| {
            let diagnostics = SearchDiagnostics::default();
            let matches = matcher.find_all_with_routes_with_diagnostics(body, &diagnostics);
            Ok(json!({
                "matches": matches.iter().map(match_json).collect::<Vec<_>>(),
                "structuralVerificationIncomplete": diagnostics.structural_verification_incomplete(),
            })
            .to_string())
        })
    })
}

fn evaluate<T>(
    context: &Context<'_>,
    engine: &Engine,
    options: &CompileOptions,
    search: impl FnOnce(&Matcher, &[u8]) -> Result<T>,
) -> Result<Option<T>> {
    let body = context.get_raw(0);
    let query = context.get_raw(1);
    if body == ValueRef::Null || query == ValueRef::Null {
        return Ok(None);
    }
    let body = body.as_str().map_err(user_error)?;
    let query = query.as_str().map_err(user_error)?;
    let matcher = context.get_or_create_aux(1, |_| engine.compile_morphology(query, options))?;
    search(&matcher, body.as_bytes()).map(Some)
}

fn match_json(route: &RoutedMatch) -> Value {
    let matched = &route.matched;
    let atoms = matched
        .atoms
        .iter()
        .map(|atom| {
            let origins = atom.origins.iter().map(|origin| {
            json!({
                "analysisIndex": origin.analysis_index,
                "rulePath": origin.rule_path.iter().map(|rule| rule.as_str()).collect::<Vec<_>>(),
            })
        }).collect::<Vec<_>>();
            json!({
                "core": {"start": atom.core.start, "end": atom.core.end},
                "token": {"start": atom.token.start, "end": atom.token.end},
                "origins": origins,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "start": matched.span.start,
        "end": matched.span.end,
        "atoms": atoms,
        "queryAtomIndices": route.query_atom_indices,
    })
}

fn user_error(error: impl Error + Send + Sync + 'static) -> SqlError {
    SqlError::UserFunctionError(Box::new(error))
}

#[derive(Debug)]
struct IncompleteVerification;

impl fmt::Display for IncompleteVerification {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("kfind structural verification was incomplete")
    }
}

impl Error for IncompleteVerification {}
