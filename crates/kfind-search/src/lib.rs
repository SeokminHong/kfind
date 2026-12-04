//! Parallel file traversal, decoding, and result collection.

mod executor;
mod input;
mod record_memory;
mod walker;

#[cfg(test)]
mod executor_tests;

pub use executor::{
    ExecutionOptions, ResultOrder, SearchConfig, SearchEvent, SearchIssue, SearchIssueKind,
    SearchRunError, SearchSummary, execute_search, execute_search_with_stdin,
};
pub use input::{
    FileMatchEvidence, FileSearchResult, InputEncoding, InputFormatSelection, InputOptions,
    InputSearchError, InputSearcher, RecordFile, RecordSource, SearchLine, SearchLineKind,
    SearchRecord, search_path, search_reader,
};
pub use kfind_matcher::structured::{InputFormat, InputScope, SearchProgram};
pub use walker::{WalkConfigError, WalkOptions, build_walker, resolve_search_paths};
