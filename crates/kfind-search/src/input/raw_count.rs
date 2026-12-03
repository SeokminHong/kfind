use std::io::Read;
use std::path::PathBuf;

use grep_searcher::{Searcher, Sink, SinkContext, SinkMatch};
use kfind_matcher::structured::{InputFormat, SearchEnumeration, SearchProgram, SearchProgress};
use kfind_matcher::{SearchDiagnostics, SearchStatus};

use super::structured::NeverMatch;
use super::{FileSearchResult, InputEncoding, InputSearchError, decoding_searcher};

const BATCH_BYTES: usize = 1024 * 1024;

pub(super) fn search(
    encoding: InputEncoding,
    matcher: &SearchProgram,
    path: PathBuf,
    reader: impl Read,
) -> Result<FileSearchResult, InputSearchError> {
    let mut counter = RawCount {
        matcher,
        bytes: Vec::new(),
        diagnostics: SearchDiagnostics::default(),
        matching_lines: 0,
        binary_offset: None,
        status: matcher.initial_status(),
    };
    decoding_searcher(encoding)?
        .passthru(true)
        .build()
        .search_reader(NeverMatch, reader, &mut counter)?;
    counter.flush()?;
    let enumeration = if counter.binary_offset.is_some() {
        SearchEnumeration::Stopped
    } else {
        SearchEnumeration::Complete
    };
    let mut progress =
        SearchProgress::new(enumeration, counter.status, matcher.precision_profile());
    progress.observe_verification(counter.status, &counter.diagnostics);
    Ok(FileSearchResult {
        path,
        records: Vec::new(),
        matching_lines: counter.matching_lines,
        matched_spans: None,
        binary_byte_offset: counter.binary_offset,
        progress,
    })
}

struct RawCount<'a> {
    matcher: &'a SearchProgram,
    bytes: Vec<u8>,
    diagnostics: SearchDiagnostics,
    matching_lines: u64,
    binary_offset: Option<u64>,
    status: SearchStatus,
}

impl RawCount<'_> {
    fn flush(&mut self) -> Result<(), InputSearchError> {
        if self.bytes.is_empty() {
            return Ok(());
        }
        let text = std::str::from_utf8(&self.bytes)
            .map_err(|error| InputSearchError::Encoding(error.to_string()))?;
        let mut matched_line_end = 0;
        let (_, status) =
            self.matcher
                .visit_spans(text, InputFormat::Raw.into(), &self.diagnostics, |span| {
                    if span.start >= matched_line_end {
                        self.matching_lines += 1;
                        matched_line_end = self.bytes[span.end - 1..]
                            .iter()
                            .position(|&byte| byte == b'\n')
                            .map_or(self.bytes.len(), |offset| span.end + offset);
                    }
                    true
                });
        self.status = self.status.max(status);
        self.bytes.clear();
        Ok(())
    }
}

impl Sink for RawCount<'_> {
    type Error = InputSearchError;

    fn matched(&mut self, _: &Searcher, _: &SinkMatch<'_>) -> Result<bool, Self::Error> {
        unreachable!("the input decoder receives every physical line as context")
    }

    fn context(&mut self, _: &Searcher, context: &SinkContext<'_>) -> Result<bool, Self::Error> {
        if self.bytes.len() + context.bytes().len() > BATCH_BYTES {
            self.flush()?;
        }
        self.bytes.extend_from_slice(context.bytes());
        Ok(true)
    }

    fn binary_data(&mut self, _: &Searcher, offset: u64) -> Result<bool, Self::Error> {
        self.binary_offset = Some(offset);
        Ok(false)
    }
}
