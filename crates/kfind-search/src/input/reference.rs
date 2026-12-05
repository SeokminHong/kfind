use std::cell::Cell;
use std::fmt::Display;
use std::io;
use std::path::PathBuf;

use grep_searcher::{
    BinaryDetection, Searcher, SearcherBuilder, Sink, SinkContext, SinkContextKind, SinkError,
    SinkMatch,
};
use kfind_matcher::SearchStatus;
use kfind_matcher::structured::{SearchEnumeration, SearchProgress};

use super::{
    CollectedRecords, FileMatchEvidence, FileSearchResult, InputOptions, InputSearchError,
    SearchLine, SearchLineKind, SearchRecord, SourceStore, encoding,
};

mod line_matcher;
use line_matcher::LineMatcher;

pub(super) fn search(
    matcher: &kfind_matcher::structured::SearchProgram,
    path: PathBuf,
    bytes: &[u8],
    options: InputOptions,
) -> Result<FileSearchResult, InputSearchError> {
    let line_matcher = LineMatcher::new(matcher, options);
    let mut collected = CollectedRecords::default();
    let mut sink = MatchSink::new(path, &line_matcher, options, |record| {
        collected.push(record)
    });
    let selected = Cell::new(None);
    sink.input_encoding = Some(&selected);
    multiline_searcher(&mut None, options, 8 * 1024 * 1024)?.search_reader(
        &line_matcher,
        encoding::DecodedReader::new(bytes, options.encoding, &selected),
        &mut sink,
    )?;
    let mut result = sink.finish();
    result.records = collected.records;
    Ok(result)
}

fn multiline_searcher(
    slot: &mut Option<Searcher>,
    options: InputOptions,
    decoder_bytes: usize,
) -> Result<&mut Searcher, InputSearchError> {
    if let Some(searcher) = slot {
        return Ok(searcher);
    }
    let mut builder = SearcherBuilder::new();
    builder
        .binary_detection(BinaryDetection::quit(b'\0'))
        .bom_sniffing(false)
        .line_number(true)
        .multi_line(true)
        .heap_limit(Some(decoder_bytes))
        .before_context(options.before_context)
        .after_context(options.after_context)
        .max_matches(options.stop_after_first_match.then_some(1));
    Ok(slot.insert(builder.build()))
}

struct MatchSink<'a, F> {
    result: FileSearchResult,
    matcher: &'a LineMatcher<'a>,
    options: InputOptions,
    source: SourceStore,
    input_encoding: Option<&'a Cell<Option<&'static str>>>,
    emit: F,
}

impl<'a, F> MatchSink<'a, F>
where
    F: FnMut(SearchRecord) -> bool,
{
    fn new(path: PathBuf, matcher: &'a LineMatcher<'a>, options: InputOptions, emit: F) -> Self {
        Self {
            result: FileSearchResult {
                path,
                records: Vec::new(),
                matching_lines: 0,
                matched_spans: options.capture_records.then_some(0),
                binary_byte_offset: None,
                progress: SearchProgress::new(
                    SearchEnumeration::Complete,
                    SearchStatus::Complete,
                    matcher.precision_profile(),
                ),
            },
            matcher,
            options,
            source: SourceStore::default(),
            input_encoding: None,
            emit,
        }
    }

    fn finish(mut self) -> FileSearchResult {
        self.matcher.finish_progress(&mut self.result.progress);
        self.result
    }

    fn send(&mut self, record: SearchRecord) -> bool {
        let proceed = (self.emit)(record);
        if !proceed {
            self.result.progress.enumeration = SearchEnumeration::Stopped;
        }
        proceed
    }

    fn emit_context(&mut self, context: &SinkContext<'_>) -> Result<bool, InputSearchError> {
        if !self.options.capture_records {
            return Ok(true);
        }
        let kind = match context.kind() {
            SinkContextKind::Before => SearchLineKind::BeforeContext,
            SinkContextKind::After => SearchLineKind::AfterContext,
            SinkContextKind::Other => SearchLineKind::OtherContext,
        };
        if let Some(encoding) = self.input_encoding {
            self.source.set_encoding(encoding.get());
        }
        let source = self.source.capture(context.bytes())?;
        Ok(self.send(SearchRecord::Line(SearchLine {
            kind,
            line_number: context.line_number(),
            absolute_byte_offset: context.absolute_byte_offset(),
            source,
            matches: Vec::new(),
            query_atom_indices: Vec::new(),
            atom_fragments: Vec::new(),
            evidence: Vec::new(),
        })))
    }
}

impl<F> Sink for MatchSink<'_, F>
where
    F: FnMut(SearchRecord) -> bool,
{
    type Error = InputSearchError;

    fn matched(
        &mut self,
        _searcher: &Searcher,
        matched: &SinkMatch<'_>,
    ) -> Result<bool, Self::Error> {
        self.result.matching_lines += 1;
        if self.options.stop_after_first_match {
            self.result.progress.enumeration = SearchEnumeration::Limited;
        }
        if self.options.capture_records {
            let evaluation = self.matcher.evaluate(matched.bytes());
            if let Some(count) = &mut self.result.matched_spans {
                *count += evaluation.matches.len() as u64;
            }
            if let Some(encoding) = self.input_encoding {
                self.source.set_encoding(encoding.get());
            }
            let source = self.source.capture(matched.bytes())?;
            return Ok(self.send(SearchRecord::Line(SearchLine {
                kind: SearchLineKind::Match,
                line_number: matched.line_number(),
                absolute_byte_offset: matched.absolute_byte_offset(),
                source,
                matches: evaluation.matches,
                query_atom_indices: evaluation.routes,
                atom_fragments: Vec::new(),
                evidence: evaluation.evidence,
            })));
        }
        Ok(true)
    }

    fn context(
        &mut self,
        _searcher: &Searcher,
        context: &SinkContext<'_>,
    ) -> Result<bool, Self::Error> {
        self.emit_context(context)
    }

    fn context_break(&mut self, _searcher: &Searcher) -> Result<bool, Self::Error> {
        if self.options.capture_records {
            return Ok(self.send(SearchRecord::ContextBreak));
        }
        Ok(true)
    }

    fn binary_data(
        &mut self,
        _searcher: &Searcher,
        binary_byte_offset: u64,
    ) -> Result<bool, Self::Error> {
        self.result
            .binary_byte_offset
            .get_or_insert(binary_byte_offset);
        self.result.progress.enumeration = SearchEnumeration::Stopped;
        Ok(false)
    }
}

impl SinkError for InputSearchError {
    fn error_message<T: Display>(message: T) -> Self {
        let message = message.to_string();
        if let Some(error) = message.strip_prefix("invalid input encoding: ") {
            return Self::Encoding(error.to_owned());
        }
        Self::Io(io::Error::other(message))
    }

    fn error_io(error: io::Error) -> Self {
        error.into()
    }
}
