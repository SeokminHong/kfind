use grep_matcher::{LineTerminator, Matcher};
use grep_searcher::{
    BinaryDetection, Encoding, Searcher, SearcherBuilder, Sink, SinkContext, SinkContextKind,
    SinkError, SinkMatch,
};
use kfind_matcher::SearchStatus;
use kfind_matcher::structured::{
    AtomFragments, InputFormat, InputScope, InputView, ProjectedAnalysis, ProjectedPrecision,
    ProjectedRecovery, SearchEnumeration, SearchProgram, SearchProgress,
};
use kfind_query::PhraseMatch;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use self::line_matcher::LineMatcher;
use self::source::SourceStore;
pub use self::source::{RecordFile, RecordSource};

mod line_matcher;
mod source;
mod structured;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputFormatSelection {
    Explicit(InputFormat),
    Auto,
    Scope(InputScope),
}

impl Default for InputFormatSelection {
    fn default() -> Self {
        Self::Explicit(InputFormat::Raw)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InputEncoding {
    #[default]
    Auto,
    Utf8,
    Utf16Le,
    Utf16Be,
    EucKr,
}

impl InputEncoding {
    fn label(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Utf8 => Some("utf-8"),
            Self::Utf16Le => Some("utf-16le"),
            Self::Utf16Be => Some("utf-16be"),
            Self::EucKr => Some("euc-kr"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InputOptions {
    pub encoding: InputEncoding,
    pub format: InputFormatSelection,
    pub before_context: usize,
    pub after_context: usize,
    pub capture_records: bool,
    pub capture_details: bool,
    pub stop_after_first_match: bool,
}

impl Default for InputOptions {
    fn default() -> Self {
        Self {
            encoding: InputEncoding::Auto,
            format: InputFormatSelection::default(),
            before_context: 0,
            after_context: 0,
            capture_records: true,
            capture_details: false,
            stop_after_first_match: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchLineKind {
    Match,
    BeforeContext,
    AfterContext,
    OtherContext,
}

#[derive(Clone, Debug)]
#[cfg_attr(test, derive(Eq, PartialEq))]
pub struct SearchLine {
    pub kind: SearchLineKind,
    pub line_number: Option<u64>,
    pub absolute_byte_offset: u64,
    pub source: RecordSource,
    pub matches: Vec<PhraseMatch>,
    pub query_atom_indices: Vec<Vec<usize>>,
    pub atom_fragments: Vec<Vec<AtomFragments>>,
    pub evidence: Vec<FileMatchEvidence>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileMatchEvidence {
    pub match_index: usize,
    pub recovered: bool,
    pub edits: Vec<ProjectedRecovery>,
    pub precision: Vec<ProjectedPrecision>,
    pub alternatives: Vec<ProjectedAnalysis>,
}

#[derive(Clone, Debug)]
#[cfg_attr(test, derive(Eq, PartialEq))]
pub enum SearchRecord {
    Line(SearchLine),
    /// Confirmed analyses with readable source coordinates in the open line.
    /// The closing `Line` record carries the full physical range.
    MatchBatch(SearchLine),
    ContextBreak,
}

#[derive(Clone, Debug)]
#[cfg_attr(test, derive(Eq, PartialEq))]
pub struct FileSearchResult {
    pub path: PathBuf,
    pub records: Vec<SearchRecord>,
    pub matching_lines: u64,
    pub matched_spans: Option<u64>,
    pub binary_byte_offset: Option<u64>,
    pub progress: SearchProgress,
}

impl FileSearchResult {
    #[must_use]
    pub const fn has_match(&self) -> bool {
        self.matching_lines > 0
    }
}

/// Reusable, single-threaded file search state.
///
/// Create one value per traversal worker so that `grep-searcher` can reuse its
/// scratch buffers without sharing mutable state between workers.
pub struct InputSearcher {
    searcher: Option<Searcher>,
    options: InputOptions,
    cancelled: Option<Arc<AtomicBool>>,
    workspace: Workspace,
}

#[derive(Clone, Copy)]
pub(crate) struct Workspace {
    pub(crate) decoder: usize,
    pub(crate) parser: usize,
}

impl Workspace {
    pub(crate) fn partition(bytes: usize) -> Self {
        // Leave room for the incoming chunk while preserving the regional
        // decoding and spill boundary independently of the execution budget.
        const DECODE_REGION: usize = 16 * 1024 * 1024 - source::SOURCE_CHUNK_BYTES;
        let decoder = (bytes / 4).clamp(source::SOURCE_CHUNK_BYTES, DECODE_REGION);
        Self {
            decoder,
            parser: bytes - decoder,
        }
    }

    fn advanced_regions(self) -> (usize, usize) {
        let verification = self.parser / 2;
        (self.parser - verification, verification)
    }
}

impl InputSearcher {
    pub fn new(options: InputOptions) -> Result<Self, InputSearchError> {
        Ok(Self {
            searcher: None,
            options,
            cancelled: None,
            workspace: Workspace::partition(48 * 1024 * 1024),
        })
    }

    pub(crate) fn cancellable(
        options: InputOptions,
        cancelled: Arc<AtomicBool>,
        workspace: Workspace,
    ) -> Result<Self, InputSearchError> {
        let mut searcher = Self::new(options)?;
        searcher.cancelled = Some(cancelled);
        searcher.workspace = workspace;
        Ok(searcher)
    }

    pub fn search_path(
        &mut self,
        matcher: &SearchProgram,
        path: &Path,
    ) -> Result<FileSearchResult, InputSearchError> {
        let mut collected = CollectedRecords::default();
        let mut result = self.search_path_stream(matcher, path, |record| collected.push(record))?;
        result.records = collected.records;
        Ok(result)
    }

    pub fn search_reader(
        &mut self,
        matcher: &SearchProgram,
        display_path: PathBuf,
        reader: impl Read,
    ) -> Result<FileSearchResult, InputSearchError> {
        let mut collected = CollectedRecords::default();
        let mut result = self.search_reader_stream(matcher, display_path, reader, |record| {
            collected.push(record)
        })?;
        result.records = collected.records;
        Ok(result)
    }

    pub(crate) fn search_path_stream<F>(
        &mut self,
        matcher: &SearchProgram,
        path: &Path,
        emit: F,
    ) -> Result<FileSearchResult, InputSearchError>
    where
        F: FnMut(SearchRecord) -> bool,
    {
        let format = self.options.format.resolve(path);
        if self.cancelled.is_some() || self.requires_buffering(matcher, format) {
            return self.search_reader_stream(matcher, path.to_path_buf(), File::open(path)?, emit);
        }
        let line_matcher = LineMatcher::new(matcher, self.options);
        let mut sink = MatchSink::new(path.to_path_buf(), &line_matcher, self.options, emit);
        multiline_searcher(&mut self.searcher, self.options, self.workspace.decoder)?.search_path(
            &line_matcher,
            path,
            &mut sink,
        )?;
        Ok(sink.finish())
    }

    pub(crate) fn search_reader_stream<F>(
        &mut self,
        matcher: &SearchProgram,
        display_path: PathBuf,
        reader: impl Read,
        emit: F,
    ) -> Result<FileSearchResult, InputSearchError>
    where
        F: FnMut(SearchRecord) -> bool,
    {
        let format = self.options.format.resolve(&display_path);
        let reader = CancelledReader {
            reader,
            cancelled: self.cancelled.as_deref(),
        };
        if self.requires_buffering(matcher, format) {
            return structured::search(
                matcher,
                display_path,
                reader,
                format,
                self.options,
                (self.workspace, self.cancelled.as_deref()),
                emit,
            );
        }
        let line_matcher = LineMatcher::new(matcher, self.options);
        let mut sink = MatchSink::new(display_path, &line_matcher, self.options, emit);
        multiline_searcher(&mut self.searcher, self.options, self.workspace.decoder)?
            .search_reader(&line_matcher, reader, &mut sink)?;
        Ok(sink.finish())
    }

    fn requires_buffering(&self, matcher: &SearchProgram, format: InputView) -> bool {
        !format.uses_raw_source(matcher.standard().plan().explicit_literal)
            || Matcher::line_terminator(matcher.standard()) == Some(LineTerminator::byte(b'\n'))
            || matcher.is_advanced()
            || structured::multiline_literal(matcher, format).is_some()
    }
}

#[derive(Default)]
struct CollectedRecords {
    records: Vec<SearchRecord>,
    open_line: Option<SearchLine>,
}

impl CollectedRecords {
    fn push(&mut self, record: SearchRecord) -> bool {
        match record {
            SearchRecord::MatchBatch(batch) => match &mut self.open_line {
                Some(line) => Self::append(line, batch),
                None => self.open_line = Some(batch),
            },
            SearchRecord::Line(line) if line.kind == SearchLineKind::Match => {
                let line = if let Some(mut accumulated) = self.open_line.take() {
                    Self::append(&mut accumulated, line);
                    accumulated
                } else {
                    line
                };
                self.records.push(SearchRecord::Line(line));
            }
            other => self.records.push(other),
        }
        true
    }

    fn append(line: &mut SearchLine, next: SearchLine) {
        let preceding = line.matches.len();
        line.source = next.source;
        line.matches.extend(next.matches);
        line.query_atom_indices.extend(next.query_atom_indices);
        line.atom_fragments.extend(next.atom_fragments);
        line.evidence
            .extend(next.evidence.into_iter().map(|mut evidence| {
                evidence.match_index += preceding;
                evidence
            }));
    }
}

struct CancelledReader<'a, R> {
    reader: R,
    cancelled: Option<&'a AtomicBool>,
}

impl<R: Read> Read for CancelledReader<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        check_cancelled(self.cancelled)?;
        self.reader.read(buffer)
    }
}

fn check_cancelled(cancelled: Option<&AtomicBool>) -> io::Result<()> {
    if cancelled.is_some_and(|cancelled| cancelled.load(Ordering::Acquire)) {
        // Interrupted would cause the decoder to retry the read.
        return Err(io::Error::new(
            io::ErrorKind::ConnectionAborted,
            "search cancelled",
        ));
    }
    Ok(())
}

pub fn search_path(
    matcher: &SearchProgram,
    path: &Path,
    options: InputOptions,
) -> Result<FileSearchResult, InputSearchError> {
    InputSearcher::new(options)?.search_path(matcher, path)
}

pub fn search_reader(
    matcher: &SearchProgram,
    display_path: PathBuf,
    reader: impl Read,
    options: InputOptions,
) -> Result<FileSearchResult, InputSearchError> {
    InputSearcher::new(options)?.search_reader(matcher, display_path, reader)
}

fn multiline_searcher(
    slot: &mut Option<Searcher>,
    options: InputOptions,
    decoder_bytes: usize,
) -> Result<&mut Searcher, InputSearchError> {
    if let Some(searcher) = slot {
        return Ok(searcher);
    }
    let mut builder = decoding_searcher(options.encoding)?;
    builder
        .line_number(true)
        .multi_line(true)
        .heap_limit(Some(decoder_bytes))
        .before_context(options.before_context)
        .after_context(options.after_context)
        .max_matches(options.stop_after_first_match.then_some(1));
    Ok(slot.insert(builder.build()))
}

fn decoding_searcher(encoding: InputEncoding) -> Result<SearcherBuilder, InputSearchError> {
    let explicit = encoding
        .label()
        .map(Encoding::new)
        .transpose()
        .map_err(|error| InputSearchError::Encoding(error.to_string()))?;
    let mut builder = SearcherBuilder::new();
    builder
        .binary_detection(BinaryDetection::quit(b'\0'))
        .encoding(explicit)
        .bom_sniffing(encoding == InputEncoding::Auto);
    Ok(builder)
}

struct MatchSink<'a, F> {
    result: FileSearchResult,
    matcher: &'a LineMatcher<'a>,
    options: InputOptions,
    source: SourceStore,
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

#[derive(Debug)]
pub enum InputSearchError {
    Encoding(String),
    Io(io::Error),
}

impl Display for InputSearchError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Encoding(error) => write!(formatter, "invalid input encoding: {error}"),
            Self::Io(error) => Display::fmt(error, formatter),
        }
    }
}

impl Error for InputSearchError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Encoding(_) => None,
        }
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
        Self::Io(error)
    }
}

impl From<io::Error> for InputSearchError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kfind_matcher::{
        MorphMatcher,
        structured::{RawPrefixProgress, SearchFeatures},
    };
    use kfind_query::{
        BoundaryPolicy, CompileOptions, LexiconQueryAnalyzer, Lexicons, NormalizationMode,
        compile_query,
    };

    use super::*;

    struct TailReadError(std::io::Cursor<Vec<u8>>);

    impl Read for TailReadError {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let read = self.0.read(buffer)?;
            if read == 0 {
                return Err(io::Error::other("unexpected read beyond the test prefix"));
            }
            Ok(read)
        }
    }

    #[test]
    fn cancellation_releases_in_progress_raw_and_structured_readers() {
        let matcher = matcher("걷다");
        let prefix = "새소리가 들렸다.\n".repeat(8_192);
        for format in [
            InputFormatSelection::Explicit(InputFormat::Raw),
            InputFormatSelection::Scope(InputScope::Auto),
        ] {
            let cancelled = Arc::new(AtomicBool::new(false));
            let mut searcher = InputSearcher::cancellable(
                InputOptions {
                    format,
                    ..InputOptions::default()
                },
                Arc::clone(&cancelled),
                Workspace::partition(8 * 1024 * 1024),
            )
            .unwrap();
            let tail_bytes = 256 * 1024 * 1024;
            let mut reader = ReadThenCancel {
                prefix: prefix.as_bytes(),
                tail: io::repeat(b' ').take(tail_bytes),
                cancelled: &cancelled,
            };
            let error = searcher
                .search_reader_stream(&matcher, PathBuf::from("-"), &mut reader, |_| {
                    panic!("the nonmatching prefix must produce no records")
                })
                .unwrap_err();
            assert!(matches!(error, InputSearchError::Io(error)
                if error.kind() == io::ErrorKind::ConnectionAborted));
            assert!(reader.prefix.is_empty());
            assert_eq!(reader.tail.limit(), tail_bytes);
        }
    }

    struct ReadThenCancel<'a> {
        prefix: &'a [u8],
        tail: io::Take<io::Repeat>,
        cancelled: &'a AtomicBool,
    }

    impl Read for ReadThenCancel<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.prefix.is_empty() {
                return self.tail.read(buffer);
            }
            let read = self.prefix.read(buffer)?;
            if self.prefix.is_empty() {
                self.cancelled.store(true, Ordering::Release);
            }
            Ok(read)
        }
    }

    fn matcher(query: &str) -> SearchProgram {
        let lexicons = Arc::new(Lexicons::embedded().unwrap());
        let analyzer = LexiconQueryAnalyzer::new(lexicons);
        let options = CompileOptions {
            boundary: BoundaryPolicy::Token,
            ..CompileOptions::default()
        };
        let plan = compile_query(query, &options, &analyzer).unwrap();
        Arc::new(MorphMatcher::new(Arc::new(plan)).unwrap()).into()
    }

    fn recovery_matcher() -> SearchProgram {
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let options = CompileOptions::default();
        let plan = compile_query("adj:아니다", &options, &analyzer).unwrap();
        let features =
            SearchFeatures::validate(options.boundary, options.normalization, true, false).unwrap();
        SearchProgram::compile(Arc::new(plan), None, features, None).unwrap()
    }

    #[test]
    fn reader_reports_lines_and_morphology_metadata() {
        let result = search_reader(
            &matcher("걷다"),
            PathBuf::from("<memory>"),
            "길을 걸어 갔다.\n멈췄다.\n".as_bytes(),
            InputOptions::default(),
        )
        .unwrap();

        assert_eq!(result.matching_lines, 1);
        assert_eq!(result.progress.enumeration, SearchEnumeration::Complete);
        assert_eq!(result.matched_spans, Some(1));
        let SearchRecord::Line(line) = &result.records[0] else {
            panic!("expected matching line")
        };
        assert_eq!(line.line_number, Some(1));
        assert_eq!(
            line.source
                .read(line.matches[0].span.clone())
                .unwrap()
                .as_ref(),
            "걸어".as_bytes()
        );
    }

    #[test]
    fn raw_recovery_stops_reading_after_the_first_match_for_quiet_search() {
        let matcher = recovery_matcher();
        let input = "답이 아니다면 고친다.\n".repeat(8_192).into_bytes();
        for quiet in [true, false] {
            let mut searcher = InputSearcher::new(InputOptions {
                capture_records: false,
                stop_after_first_match: quiet,
                ..InputOptions::default()
            })
            .unwrap();
            let result = searcher.search_reader(
                &matcher,
                PathBuf::from("<memory>"),
                TailReadError(std::io::Cursor::new(input.clone())),
            );
            if quiet {
                let result = result.unwrap();
                assert_eq!(result.matching_lines, 1);
                assert_eq!(result.progress.enumeration, SearchEnumeration::Limited);
            } else {
                assert!(
                    matches!(result, Err(InputSearchError::Io(error)) if error.to_string().contains("unexpected read beyond the test prefix"))
                );
            }
        }
    }

    #[test]
    fn quiet_comment_search_stops_after_closed_regions_or_verified_sentences() {
        let code = "let value = 0;\n".repeat(8192);
        let continued = "/// 아직 끝나지 않은 주석이다.\n".repeat(8192);
        for (input, closes_before_tail) in [
            (format!("// 다시 **걸었다**.\n{code}"), true),
            (format!("/** 다시 **걸었다**. */\n{code}"), true),
            (format!("/* 다시 걸었다.\n{code}"), false),
            (format!("/// 다시 걸었다.\n{continued}"), true),
            (
                format!("{continued}/// 다시 **걸었다**.\n{continued}"),
                true,
            ),
            (format!("/// 다시 **걸었다\n{continued}"), false),
            (format!("let text = r#\"// 다시 걸었다.\"#;\n{code}"), false),
        ] {
            let result = search_reader(
                &matcher("걷다"),
                PathBuf::from("source.rs"),
                TailReadError(std::io::Cursor::new(input.into_bytes())),
                InputOptions {
                    format: InputFormatSelection::Scope(InputScope::Comments),
                    capture_records: false,
                    stop_after_first_match: true,
                    ..InputOptions::default()
                },
            );
            if closes_before_tail {
                let result = result.unwrap();
                assert_eq!(result.matching_lines, 1);
                assert_eq!(result.progress.enumeration, SearchEnumeration::Limited);
            } else {
                assert!(
                    matches!(result, Err(InputSearchError::Io(error)) if error.to_string().contains("unexpected read beyond the test prefix"))
                );
            }
        }
    }

    #[test]
    fn auto_reader_stops_at_a_verified_middle_match_with_absolute_coordinates() {
        let matcher = matcher("걷다");
        for (path, filler, hit) in [
            (
                "<stdin>",
                "아직 일치하는 결과가 없습니다.\n",
                "다시 걸었다.\n",
            ),
            (
                "source.md",
                "아직 일치하는 결과가 없습니다.\n",
                "다시 **걸**었다.\n",
            ),
            (
                "source.rs",
                "/// 아직 결과가 없습니다.\n",
                "/// 다시 **걸**었다.\n",
            ),
        ] {
            let preceding = 5_000;
            let prefix = filler.repeat(preceding);
            let source = format!("{prefix}{hit}{}{hit}", filler.repeat(5_000));
            let early = TailReadError(std::io::Cursor::new(source.as_bytes().to_owned()));
            let options = InputOptions {
                format: InputFormatSelection::Scope(InputScope::Auto),
                ..InputOptions::default()
            };
            let quiet = search_reader(
                &matcher,
                PathBuf::from(path),
                early,
                InputOptions {
                    capture_records: false,
                    stop_after_first_match: true,
                    ..options
                },
            )
            .unwrap();
            assert_eq!(quiet.matching_lines, 1, "{path}");
            assert_eq!(quiet.progress.enumeration, SearchEnumeration::Limited);
            let mut records = Vec::new();
            let stopped = InputSearcher::new(options)
                .unwrap()
                .search_reader_stream(
                    &matcher,
                    PathBuf::from(path),
                    TailReadError(std::io::Cursor::new(source.as_bytes().to_owned())),
                    |record| {
                        records.push(record);
                        false
                    },
                )
                .unwrap();
            assert_eq!(stopped.progress.enumeration, SearchEnumeration::Stopped);
            let [SearchRecord::Line(record)] = records.as_slice() else {
                panic!("{records:?}");
            };
            assert_eq!(record.line_number, Some(preceding as u64 + 1), "{path}");
            assert_eq!(record.absolute_byte_offset, prefix.len() as u64, "{path}");
            let all =
                search_reader(&matcher, PathBuf::from(path), source.as_bytes(), options).unwrap();
            assert_eq!(all.matching_lines, 2, "{path}");
            assert_eq!(all.records[0], records[0], "{path}");
            let diagnostics = kfind_matcher::SearchDiagnostics::default();
            let extension = Path::new(path)
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or("");
            let view = InputScope::Auto.for_extension(extension);
            let mut spans = Vec::new();
            matcher.visit_spans(&source, view, &diagnostics, |span| {
                spans.push(span);
                true
            });
            let read_spans = all
                .records
                .iter()
                .flat_map(|record| match record {
                    SearchRecord::Line(line) => line
                        .matches
                        .iter()
                        .map(|matched| {
                            matched.span.start + line.absolute_byte_offset as usize
                                ..matched.span.end + line.absolute_byte_offset as usize
                        })
                        .collect::<Vec<_>>(),
                    SearchRecord::ContextBreak => Vec::new(),
                    SearchRecord::MatchBatch(_) => {
                        unreachable!("collected input returns complete records")
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(read_spans, spans, "{path}");
        }
    }

    #[test]
    fn markdown_auto_reader_keeps_logical_gap_at_arbitrary_read_boundaries() {
        struct SplitReads<'a> {
            source: &'a [u8],
            state: u32,
        }

        impl Read for SplitReads<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                self.state = self
                    .state
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223);
                let len = buffer.len().min(1 + (self.state >> 22) as usize);
                self.source.read(&mut buffer[..len])
            }
        }

        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let mut options = CompileOptions {
            boundary: BoundaryPolicy::Token,
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        };
        options.phrase.max_gap = 1;
        let plan = compile_query("n:사용자 v:검증하다", &options, &analyzer).unwrap();
        let program = SearchProgram::from(Arc::new(MorphMatcher::new(Arc::new(plan)).unwrap()));
        let path = PathBuf::from("source.md");
        let input_options = InputOptions {
            format: InputFormatSelection::Scope(InputScope::Auto),
            capture_details: true,
            ..InputOptions::default()
        };
        for (seed, hit) in [
            "사용자        검증했다",
            "사용자\t\t검증했다",
            "사용자\u{00a0} 검증했다",
            "사용자 검증했다",
            "사용자        검증했다",
        ]
        .into_iter()
        .enumerate()
        {
            let source = format!(
                "{hit}.\n{}{hit}.\r\n\n**별도 문단**\n",
                "다른 문장이다.\n".repeat(5_000 + seed * 31),
            );
            let diagnostics = kfind_matcher::SearchDiagnostics::default();
            let mut expected = Vec::new();
            program.visit_source_matches(
                &source,
                InputScope::Auto.for_extension("md"),
                &diagnostics,
                true,
                |projected| {
                    expected.push(projected.routed.matched.span);
                    true
                },
            );
            let last = source.rfind(hit).unwrap();
            assert_eq!(expected, [0..hit.len(), last..last + hit.len()]);
            for boundary_seed in 1..=12 {
                let result = search_reader(
                    &program,
                    path.clone(),
                    SplitReads {
                        source: source.as_bytes(),
                        state: boundary_seed,
                    },
                    input_options,
                )
                .unwrap();
                let actual = result
                    .records
                    .iter()
                    .flat_map(|record| match record {
                        SearchRecord::Line(line) => line
                            .matches
                            .iter()
                            .map(move |hit| {
                                let offset = line.absolute_byte_offset as usize;
                                hit.span.start + offset..hit.span.end + offset
                            })
                            .collect::<Vec<_>>(),
                        SearchRecord::ContextBreak => Vec::new(),
                        SearchRecord::MatchBatch(_) => {
                            unreachable!("collected input returns complete records")
                        }
                    })
                    .collect::<Vec<_>>();
                assert_eq!(actual, expected, "match {hit:?}, seed {boundary_seed}");
                assert_eq!(result.progress.enumeration, SearchEnumeration::Complete);
            }
        }
    }

    #[test]
    fn markdown_auto_reader_rechecks_the_prefix_when_a_sentence_ends_later() {
        let unfinished = "아직 이어지는 문단의 일부\n".repeat(3_400);
        let tail = "별개의 문장입니다.\n".repeat(15_000);
        let source = format!("{unfinished}이 문장이 끝났다.\n다시 **걸**었다.\n{tail}");
        let length = source.len() as u64;
        let mut reader = TailReadError(std::io::Cursor::new(source.into_bytes()));
        let result = search_reader(
            &matcher("걷다"),
            PathBuf::from("source.md"),
            &mut reader,
            InputOptions {
                format: InputFormatSelection::Scope(InputScope::Auto),
                capture_records: false,
                stop_after_first_match: true,
                ..InputOptions::default()
            },
        )
        .unwrap();
        assert_eq!(result.matching_lines, 1);
        assert_eq!(result.progress.enumeration, SearchEnumeration::Limited);
        assert!(reader.0.position() < length);
    }

    #[test]
    fn markdown_auto_advances_through_plain_text_after_an_inline_checkpoint() {
        let leading = "앞부분 ".repeat(1024);
        let continuation = "평문 ".repeat(source::SOURCE_CHUNK_BYTES / 2);
        let source = format!("{leading}다시 **걸**었다. {continuation}다시 걸었다\n");
        let path = PathBuf::from("source.md");
        let program = matcher("걷다");
        let options = InputOptions {
            format: InputFormatSelection::Scope(InputScope::Auto),
            ..InputOptions::default()
        };
        let expected = search_reader(&program, path.clone(), source.as_bytes(), options).unwrap();
        let mut searcher = InputSearcher::new(options).unwrap();
        searcher.workspace = Workspace {
            decoder: source::SOURCE_CHUNK_BYTES * 2,
            parser: searcher.workspace.parser,
        };
        let actual = searcher
            .search_reader(&program, path, source.as_bytes())
            .unwrap();
        assert_eq!(actual, expected);
        assert_eq!(actual.matching_lines, 1);
        assert_eq!(actual.matched_spans, Some(2));
        assert_eq!(actual.progress.enumeration, SearchEnumeration::Complete);
    }

    #[test]
    fn structured_context_keeps_physical_lines_across_both_region_edges() {
        let filler = "독립 문장입니다.\r\n";
        let hit = "다시 **걸**었다.\r\n";
        let lines = 64 * 1024 / filler.len();
        let source = format!(
            "{}{hit}{}{hit}{}",
            filler.repeat(lines - 1),
            filler.repeat(lines),
            filler.repeat(lines * 3),
        );
        let program = matcher("걷다");
        let mut options = InputOptions {
            encoding: InputEncoding::Utf8,
            format: InputFormatSelection::Explicit(InputFormat::Markdown),
            before_context: 8,
            after_context: 8,
            capture_details: true,
            ..InputOptions::default()
        };
        let path = PathBuf::from("source.md");
        let whole = search_reader(&program, path.clone(), source.as_bytes(), options).unwrap();
        options.format = InputFormatSelection::Scope(InputScope::Auto);
        let streamed = search_reader(&program, path.clone(), source.as_bytes(), options).unwrap();
        assert_eq!(streamed, whole);
        assert_eq!(streamed.matching_lines, 2);
        assert_eq!(streamed.records.len(), 35);

        let mut input = io::Cursor::new(source.as_bytes());
        let mut records = 0;
        let result = InputSearcher::new(options)
            .unwrap()
            .search_reader_stream(&program, path, &mut input, |_| {
                records += 1;
                records < 17
            })
            .unwrap();
        assert_eq!(records, 17);
        assert_eq!(result.progress.enumeration, SearchEnumeration::Stopped);
        assert!(input.position() < (source.len() / 2) as u64);

        let mut input = io::Cursor::new(source.as_bytes());
        let first = search_reader(
            &program,
            PathBuf::from("source.md"),
            &mut input,
            InputOptions {
                stop_after_first_match: true,
                ..options
            },
        )
        .unwrap();
        assert_eq!(first.records, whole.records[..17]);
        assert_eq!(first.progress.enumeration, SearchEnumeration::Limited);
        assert!(input.position() < (source.len() / 2) as u64);
    }

    #[test]
    fn raw_advanced_count_matches_the_record_path_across_decode_batches() {
        let matcher = recovery_matcher();
        let text = format!(
            "{}답이 아니다면 고친다. 답이 아니라면 고친다.\r\n{}답이 아니라면 고친다.",
            "alphabetic filler without matches.\r\n".repeat(28_342),
            "x".repeat(1_100_000) + "\n",
        );
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        let run = |capture_records| {
            InputSearcher::new(InputOptions {
                capture_records,
                ..InputOptions::default()
            })
            .unwrap()
            .search_reader(&matcher, PathBuf::from("<memory>"), bytes.as_slice())
            .unwrap()
        };
        let records = run(true);
        let count = run(false);
        assert_eq!(records.matching_lines, 2);
        assert_eq!(count.matching_lines, records.matching_lines);
        assert_eq!(count.progress, records.progress);
    }

    #[test]
    fn advanced_raw_windows_preserve_selected_ranges_and_recovery_evidence() {
        let text = "답이 아니다면 고친다. 답이 아니라면 고친다. 아니라면 아니라면 아니라면 ";
        let mut source = String::new();
        for offset in [59_000, 64_510, 126_000, 198_000] {
            source.extend(std::iter::repeat_n("filler ", (offset - source.len()) / 7));
            source.push_str(text);
        }
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let compile = CompileOptions::default();
        for query in ["adj:아니다", "adj:아니다 v:고치다", "adj:아니다 adj:아니다"] {
            for (fuzzy, precise) in [(true, false), (false, true), (true, true)] {
                let plan = compile_query(query, &compile, &analyzer).unwrap();
                let features = SearchFeatures::validate(
                    compile.boundary,
                    compile.normalization,
                    fuzzy,
                    precise,
                )
                .unwrap();
                let program = SearchProgram::compile(Arc::new(plan), None, features, None).unwrap();
                let diagnostics = kfind_matcher::SearchDiagnostics::default();
                let mut expected = Vec::new();
                let (finished, status) = program.visit_source_matches(
                    &source,
                    InputFormat::Raw.into(),
                    &diagnostics,
                    true,
                    |hit| {
                        expected.push(hit);
                        true
                    },
                );
                assert!(finished);
                let result = search_reader(
                    &program,
                    PathBuf::from("sample.txt"),
                    source.as_bytes(),
                    InputOptions {
                        capture_details: true,
                        ..InputOptions::default()
                    },
                )
                .unwrap();
                assert_eq!(
                    result.progress.verification, status,
                    "{query} {fuzzy}/{precise}"
                );
                let [SearchRecord::Line(line)] = result.records.as_slice() else {
                    panic!("expected the matched physical line for {query}");
                };
                assert_eq!(
                    line.matches.len(),
                    expected.len(),
                    "{query} {fuzzy}/{precise}"
                );
                for (index, (actual, projected)) in line.matches.iter().zip(expected).enumerate() {
                    assert_eq!(*actual, projected.routed.matched);
                    if let Some(evidence) =
                        line.evidence.iter().find(|item| item.match_index == index)
                    {
                        assert_eq!(evidence.recovered, projected.recovered);
                        assert_eq!(evidence.edits, projected.recoveries);
                        assert_eq!(evidence.precision, projected.precision);
                        assert_eq!(evidence.alternatives, projected.alternatives);
                    } else {
                        assert!(
                            !projected.recovered
                                && projected.precision.is_empty()
                                && projected.alternatives.is_empty()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn recovery_summary_defers_a_prefix_when_verification_resources_are_missing() {
        let program = recovery_matcher();
        let padding = "x아니다문서 ".repeat(9_000);
        let diagnostics = kfind_matcher::SearchDiagnostics::default();
        let (_, status) = program.visit_spans(
            &padding,
            InputScope::Raw.for_extension(""),
            &diagnostics,
            |_| true,
        );
        assert_eq!(status, kfind_matcher::SearchStatus::MissingResource);
        assert!(matches!(
            program.raw_prefix_progress(
                &padding,
                0,
                InputScope::Raw.for_extension(""),
                false,
                true
            ),
            Some(RawPrefixProgress::NeedsLaterBoundary),
        ));
        for (tail, expected) in [
            ("", 0),
            ("답이 아니라면 고친다.", 1),
            ("답이 아니다면 고친다.\n답이 아니라면 고친다.", 2),
        ] {
            let source = format!("{padding}{tail}");
            let path = PathBuf::from("<stdin>");
            let records = search_reader(
                &program,
                path.clone(),
                source.as_bytes(),
                InputOptions::default(),
            )
            .unwrap();
            assert_eq!(records.matching_lines, expected);
            let count = search_reader(
                &program,
                path,
                source.as_bytes(),
                InputOptions {
                    capture_records: false,
                    ..InputOptions::default()
                },
            )
            .unwrap();
            assert_eq!(count.matching_lines, records.matching_lines);
            assert_eq!(count.progress, records.progress);
        }
    }

    #[test]
    fn summaries_search_inside_a_physical_line_and_count_it_once() {
        let filler = "independent words ".repeat(9_000);
        let long_token = "z".repeat(140_000);
        let hit = "답이 아니다면 고친다. 길을 걸었다.";
        let text = format!("{filler}{hit} {long_token} {hit} {filler}\r\n{hit}\n");
        let mut utf16 = vec![0xff, 0xfe];
        utf16.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        for program in [matcher("v:걷다"), recovery_matcher()] {
            for scope in [InputScope::Auto, InputScope::Raw] {
                for bytes in [text.as_bytes(), utf16.as_slice()] {
                    let options = InputOptions {
                        format: InputFormatSelection::Scope(scope),
                        ..InputOptions::default()
                    };
                    let path = PathBuf::from("<stdin>");
                    let records = search_reader(&program, path.clone(), bytes, options).unwrap();
                    let summary = search_reader(
                        &program,
                        path.clone(),
                        bytes,
                        InputOptions {
                            capture_records: false,
                            ..options
                        },
                    )
                    .unwrap();
                    assert_eq!(
                        records.matching_lines,
                        2,
                        "{scope:?}, {}",
                        program.standard().plan().raw_query
                    );
                    assert_eq!(summary.matching_lines, records.matching_lines);
                    assert_eq!(summary.progress, records.progress);

                    let mut input = io::Cursor::new(bytes);
                    let early = search_reader(
                        &program,
                        path,
                        &mut input,
                        InputOptions {
                            capture_records: false,
                            stop_after_first_match: true,
                            ..options
                        },
                    )
                    .unwrap();
                    assert_eq!(early.matching_lines, 1);
                    assert_eq!(early.progress.enumeration, SearchEnumeration::Limited);
                    assert!(input.position() < (bytes.len() / 2) as u64);
                }
            }
        }
    }

    #[test]
    fn raw_byte_summaries_keep_valid_matches_and_discard_a_binary_line() {
        let program = matcher("걷다");
        let options = InputOptions {
            capture_records: false,
            ..InputOptions::default()
        };
        let path = PathBuf::from("<stdin>");
        let mut invalid = b"\xff ".to_vec();
        invalid.extend("걸었다.\n".bytes());
        let result = search_reader(&program, path.clone(), invalid.as_slice(), options).unwrap();
        assert_eq!(result.matching_lines, 1);
        assert_eq!(result.progress.enumeration, SearchEnumeration::Complete);

        let input = format!("걸었다. {}\0\n", "words ".repeat(30_000));
        let result = search_reader(&program, path, input.as_bytes(), options).unwrap();
        assert_eq!(result.matching_lines, 0);
        assert_eq!(result.binary_byte_offset, Some((input.len() - 2) as u64));

        let mut invalid = b"\xff ".to_vec();
        invalid.extend("걸었다. ".bytes());
        invalid.extend(std::iter::repeat_n(b'x', 256 * 1024));
        let mut reader = io::Cursor::new(invalid.as_slice());
        let quiet = search_reader(
            &program,
            PathBuf::from("<stdin>"),
            &mut reader,
            InputOptions {
                stop_after_first_match: true,
                ..options
            },
        )
        .unwrap();
        assert_eq!(quiet.matching_lines, 1);
        assert_eq!(quiet.progress.enumeration, SearchEnumeration::Limited);
        assert!(reader.position() < (invalid.len() / 2) as u64);
    }

    #[test]
    fn visitor_receives_a_sparse_match_before_the_physical_line_closes() {
        let program = matcher("v:검증하다");
        let hit = "검증했다";
        let mut source = format!("{hit} ");
        source.push_str(&"padding ".repeat(64 * 1024));
        let newline = source.len();
        source.push('\n');

        for scope in [InputScope::Raw, InputScope::Auto] {
            let options = InputOptions {
                format: InputFormatSelection::Scope(scope),
                capture_details: true,
                ..InputOptions::default()
            };
            let mut reader = io::Cursor::new(source.as_bytes());
            let mut searcher = InputSearcher::new(options).unwrap();
            let mut batch = None;
            let result = searcher
                .search_reader_stream(&program, PathBuf::from("-"), &mut reader, |record| {
                    batch = Some(record);
                    false
                })
                .unwrap();
            let Some(SearchRecord::MatchBatch(batch)) = batch else {
                panic!("expected a confirmed match before the line ends: {scope:?}");
            };
            assert!(reader.position() < newline as u64, "{scope:?}");
            assert_eq!(batch.line_number, Some(1));
            assert_eq!(batch.absolute_byte_offset, 0);
            assert_eq!(batch.matches.len(), 1);
            assert_eq!(batch.matches[0].span, 0..hit.len());
            assert_eq!(result.progress.enumeration, SearchEnumeration::Stopped);
        }
    }

    #[test]
    fn raw_open_line_keeps_exact_compound_hits_after_each_retained_prefix() {
        let hit = "사용자가 입력을 검증했다";
        let nfd = "사용자가 입력을 검증했다";
        let mut input = Vec::new();
        let mut expected = Vec::new();
        for (offset, text) in [(65_534, hit), (131_071, nfd), (262_143, hit)] {
            input.resize(offset - 2, b'z');
            input.extend_from_slice(b"\xff ");
            input.extend_from_slice(text.as_bytes());
            input.push(b' ');
            expected.push(offset..offset + text.len());
        }
        input.push(b'\n');
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let compile = CompileOptions {
            normalization: NormalizationMode::Canonical,
            boundary: BoundaryPolicy::Token,
            ..CompileOptions::default()
        };
        let plan = compile_query("n:사용자 v:검증하다", &compile, &analyzer).unwrap();
        let program = SearchProgram::from(Arc::new(MorphMatcher::new(Arc::new(plan)).unwrap()));
        let result = search_reader(
            &program,
            PathBuf::from("<stdin>"),
            input.as_slice(),
            InputOptions {
                capture_details: true,
                ..InputOptions::default()
            },
        )
        .unwrap();
        let [SearchRecord::Line(record)] = result.records.as_slice() else {
            panic!("expected the complete physical line");
        };
        assert_eq!(
            record
                .matches
                .iter()
                .map(|matched| matched.span.clone())
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(record.source.read(0..record.source.len()).unwrap(), input);
        assert_eq!(result.progress.enumeration, SearchEnumeration::Complete);
    }

    #[test]
    fn presentation_summaries_stream_plain_sentences_and_keep_later_wrapped_matches() {
        let program = matcher("n:사용자 v:검증하다");
        let padding = "기록이다.”\u{a0} ".repeat(8_000);
        let source = format!(
            "사용자 검증했다. {padding}사용자.\t검증했다. {padding}본문이다.\r\n\r\n**사용자**\r\n*검증*했다."
        );
        for scope in [InputScope::Auto, InputScope::Text] {
            let options = InputOptions {
                format: InputFormatSelection::Scope(scope),
                ..InputOptions::default()
            };
            let path = PathBuf::from("<stdin>");
            let expected =
                search_reader(&program, path.clone(), source.as_bytes(), options).unwrap();
            assert_eq!(expected.matching_lines, 2);
            assert_eq!(expected.progress.enumeration, SearchEnumeration::Complete);
            assert!(!expected.progress.presentation_limited);
            let summary = search_reader(
                &program,
                path,
                source.as_bytes(),
                InputOptions {
                    capture_records: false,
                    ..options
                },
            )
            .unwrap();
            assert_eq!(summary.matching_lines, expected.matching_lines);
            assert_eq!(summary.progress, expected.progress);
        }
    }

    #[test]
    fn text_streams_root_html_comments_and_keeps_their_context_bytes() {
        let program = matcher("n:사용자");
        let size = 5 * 1024 * 1024;
        let opening = "\r\n  <!-- 사용자 ";
        let closing = "--> 사용자\r\n";
        let visible = "**사용자**가 검증했다.\r\n";
        let format = InputFormatSelection::Scope(InputScope::Text);
        for overlap in 0..=2 {
            let hidden = format!(
                "{opening}{}{closing}",
                "a".repeat(size - opening.len() - overlap),
            );
            let source = format!("{hidden}{visible}");
            let search = |capture_records| {
                search_reader(
                    &program,
                    PathBuf::from("<stdin>"),
                    source.as_bytes(),
                    InputOptions {
                        format,
                        before_context: 1,
                        capture_details: capture_records,
                        capture_records,
                        ..InputOptions::default()
                    },
                )
                .unwrap()
            };
            let output = search(true);
            let count = search(false);
            assert_eq!(output.matching_lines, 1);
            assert_eq!(count.matching_lines, 1);
            assert_eq!(count.progress, output.progress);
            assert!(!output.progress.presentation_limited);
            let [SearchRecord::Line(context), SearchRecord::Line(hit)] = output.records.as_slice()
            else {
                panic!("expected a context line and a matching line");
            };
            assert_eq!(context.kind, SearchLineKind::BeforeContext);
            assert_eq!(context.line_number, Some(2));
            let mut position = 2;
            context
                .source
                .visit(0..context.source.len(), |bytes| {
                    assert_eq!(bytes, &hidden.as_bytes()[position..position + bytes.len()]);
                    position += bytes.len();
                    Ok(())
                })
                .unwrap();
            assert_eq!(position, hidden.len());
            assert_eq!(hit.line_number, Some(3));
            assert_eq!(hit.absolute_byte_offset, hidden.len() as u64);
            assert_eq!(hit.matches[0].atoms[0].core, 2..11);
            assert_eq!(
                hit.source.read(0..hit.source.len()).unwrap(),
                visible.as_bytes()
            );
        }
    }

    #[test]
    fn text_root_html_comment_boundaries_match_markdown_projection() {
        let program = matcher("n:사용자");
        let view = InputScope::Text.for_extension("md");
        for source in [
            "<!-- 사용자\n사용자",
            "<!-->\n사용자\n",
            "<!--->\n사용자\n",
            "<!-- -->\r사용자\n",
            "<!-- 사용자 --> 사용자\n사용자\n",
            "    <!-- 사용자\n사용자",
            "\t<!-- 사용자\n사용자",
            "`<!-- 사용자`\n사용자",
            "> <!-- 사용자\n사용자",
        ] {
            let mut expected = Vec::new();
            program.visit_spans(
                source,
                view,
                &kfind_matcher::SearchDiagnostics::default(),
                |span| {
                    expected.push(span);
                    true
                },
            );
            let result = search_reader(
                &program,
                PathBuf::from("input.md"),
                source.as_bytes(),
                InputOptions {
                    format: InputFormatSelection::Scope(InputScope::Text),
                    ..InputOptions::default()
                },
            )
            .unwrap();
            let actual = result.records.iter().flat_map(|record| match record {
                SearchRecord::Line(line) => line.matches.iter().map(|hit| {
                    let offset = line.absolute_byte_offset as usize;
                    offset + hit.span.start..offset + hit.span.end
                }),
                _ => panic!("unexpected search record"),
            });
            assert_eq!(actual.collect::<Vec<_>>(), expected, "{source:?}");
        }
    }

    #[test]
    fn auto_commits_raw_hits_in_an_open_root_comment() {
        let program = matcher("n:사용자");
        let path = PathBuf::from("comment.md");
        let opening = "<!-- 사용자가 검증했다. ";
        let visible = "**사용자**가 검증했다.\n";
        let hidden = format!("{opening}{} 사용자 -->\n", "a".repeat(3 * 65_536));
        let source = format!("{hidden}{visible}");
        let options = InputOptions {
            format: InputFormatSelection::Scope(InputScope::Auto),
            ..InputOptions::default()
        };
        let mut reader = io::Cursor::new(source.as_bytes());
        let mut first = None;
        let mut searcher = InputSearcher::new(options).unwrap();
        let result = searcher
            .search_reader_stream(&program, path.clone(), &mut reader, |record| {
                first = Some(record);
                false
            })
            .unwrap();
        assert_eq!(result.progress.enumeration, SearchEnumeration::Stopped);
        assert!(reader.position() < hidden.len() as u64);
        assert!(matches!(first, Some(SearchRecord::MatchBatch(line)) if line.matches.len() == 1));
        let full = search_reader(&program, path, source.as_bytes(), options).unwrap();
        assert_eq!(full.matching_lines, 2);
        let mut expected = Vec::new();
        program.visit_spans(
            &source,
            InputScope::Auto.for_extension("md"),
            &kfind_matcher::SearchDiagnostics::default(),
            |span| {
                expected.push(span);
                true
            },
        );
        let actual = full.records.iter().flat_map(|record| match record {
            SearchRecord::Line(line) => line.matches.iter().map(|hit| {
                let offset = line.absolute_byte_offset as usize;
                offset + hit.span.start..offset + hit.span.end
            }),
            _ => panic!("expected final matching lines"),
        });
        assert_eq!(actual.collect::<Vec<_>>(), expected);
        assert!(!full.progress.presentation_limited);
    }

    #[test]
    fn text_streams_root_fences_with_the_same_physical_results_as_memory() {
        let program = matcher("n:사용자 v:검증하다");
        let view = InputScope::Text.for_extension("md");
        let body = "  사용자가 `입력`을 검증했다.\r\n";
        let padding = "  검색 대상이 없는 일반 코드입니다.\r\n".repeat(2_000);
        for ending in ["", "  ~~~~~ \r\n**사용자**가 검증했다.\r\n"] {
            let source = format!("  ~~~~markdown\r\n{body}{padding}{body}{ending}");
            let mut expected = Vec::new();
            let (finished, status) = program.visit_matches(
                &source,
                view,
                &kfind_matcher::SearchDiagnostics::default(),
                |hit| {
                    expected.push(hit.routed.matched.span);
                    true
                },
            );
            assert!(finished);
            let result = search_reader(
                &program,
                PathBuf::from("fence.md"),
                source.as_bytes(),
                InputOptions {
                    format: InputFormatSelection::Scope(InputScope::Text),
                    ..InputOptions::default()
                },
            )
            .unwrap();
            let spans = result
                .records
                .iter()
                .flat_map(|record| match record {
                    SearchRecord::Line(line) => line.matches.iter().map(|hit| {
                        let offset = line.absolute_byte_offset as usize;
                        offset + hit.span.start..offset + hit.span.end
                    }),
                    _ => panic!("expected a final line record"),
                })
                .collect::<Vec<_>>();
            assert_eq!(spans, expected);
            assert_eq!(result.progress.verification, status);
            assert!(!result.progress.presentation_limited);
        }
    }

    #[test]
    fn text_keeps_a_long_inline_link_destination_out_of_search() {
        let program = matcher("n:권한");
        let source = format!(
            "[소개 {}](https://example.com/권한)\n권한이 필요하다.\n",
            "일반 문장 ".repeat(220_000)
        );
        let result = search_reader(
            &program,
            PathBuf::from("link.md"),
            source.as_bytes(),
            InputOptions {
                format: InputFormatSelection::Scope(InputScope::Text),
                ..InputOptions::default()
            },
        )
        .unwrap();
        let [SearchRecord::Line(line)] = result.records.as_slice() else {
            panic!("only the visible occurrence may match");
        };
        assert_eq!(line.line_number, Some(2));
        assert!(!result.progress.presentation_limited);
    }

    #[test]
    fn small_presentation_workspace_reports_unresolved_markup_without_matching_link_destinations() {
        let program = matcher("n:권한");
        let source = format!(
            "[소개 {}](https://example.com/권한)",
            "일반 문장 ".repeat(2_000)
        );
        let view = InputScope::Text
            .for_extension("md")
            .with_parser_workspace(4 * 1024);
        let diagnostics = kfind_matcher::SearchDiagnostics::default();
        let (finished, status) = program.visit_spans(&source, view, &diagnostics, |_| {
            panic!("the destination must not become searchable text at an unresolved boundary");
        });
        assert!(finished);
        let mut progress =
            SearchProgress::new(SearchEnumeration::Complete, SearchStatus::Complete, None);
        progress.observe_verification(status, &diagnostics);
        assert!(progress.presentation_limited);
    }

    #[test]
    fn compound_candidate_workspace_retries_dense_regions_in_order() {
        let query = "adj:아니다 v:고치다";
        let dense = "답이 아니다면 고친다. 답이 아니라면 고친다. ".repeat(72);
        let text = format!("{dense}{}{dense}", "padding ".repeat(3_000));
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let compile = CompileOptions::default();
        let plan = compile_query(query, &compile, &analyzer).unwrap();
        let features =
            SearchFeatures::validate(compile.boundary, compile.normalization, true, false).unwrap();
        let program = SearchProgram::compile(Arc::new(plan), None, features, None).unwrap();
        let run = |workspace| {
            let diagnostics = kfind_matcher::SearchDiagnostics::default();
            let mut hits = Vec::new();
            let state = program.visit_source_matches(
                &text,
                InputView::from(InputFormat::Raw).with_verification_workspace(workspace),
                &diagnostics,
                true,
                |hit| {
                    hits.push(hit);
                    true
                },
            );
            (hits, state, diagnostics.candidate_workspace_observation())
        };
        let (before, before_state, _) = run(16 * 1024 * 1024);
        let workspace = 240 * 1024;
        let (after, after_state, (peak, retries)) = run(workspace);
        assert!(retries > 0, "canonical retained peak: {peak}");
        assert!(peak > 0 && peak <= workspace / 2);
        assert_eq!(before_state, after_state);
        assert_eq!(before.len(), after.len());
        assert!(
            before == after,
            "candidate batching changed ranges or evidence"
        );
    }

    #[test]
    fn text_replays_a_deferred_inline_destination_with_physical_coordinates() {
        let destination = format!(
            "https://example.org/{}(a\\)b)/권한",
            "x".repeat(source::SOURCE_CHUNK_BYTES * 5)
        );
        for target in [destination.clone(), format!("<{}>", destination)] {
            let input = format!("[사용자]({target}) 저장했다.\r\n\n사용자\n");
            let run = |scope, query, capture_records| {
                let mut searcher = InputSearcher::new(InputOptions {
                    format: InputFormatSelection::Scope(scope),
                    capture_records,
                    ..InputOptions::default()
                })
                .unwrap();
                searcher.workspace = Workspace::partition(source::SOURCE_CHUNK_BYTES * 4);
                let mut lines = Vec::new();
                let result = searcher
                    .search_reader_stream(
                        &matcher(query),
                        PathBuf::from("input.md"),
                        input.as_bytes(),
                        |record| {
                            if let SearchRecord::Line(line) = record {
                                lines.push(line);
                            }
                            true
                        },
                    )
                    .unwrap();
                (result, lines)
            };
            assert_eq!(run(InputScope::Text, "n:권한", false).0.matching_lines, 0);
            assert_eq!(run(InputScope::Text, "n:사용자", false).0.matching_lines, 2);
            let (result, lines) = run(InputScope::Text, "n:사용자", true);
            assert!(!result.progress.presentation_limited);
            assert_eq!(result.matching_lines, 2);
            assert_eq!(lines[0].matches[0].span, 1..1 + "사용자".len());
            assert_eq!(lines[0].source.len(), input.find('\n').unwrap() + 1);
            let (result, lines) = run(InputScope::Text, "v:저장하다", true);
            assert_eq!(result.matching_lines, 1);
            let start = input.find("저장했다").unwrap();
            assert_eq!(lines[0].matches[0].span, start..start + "저장했다".len());
            let (result, lines) = run(InputScope::Auto, "(n:사용자|n:권한)", true);
            assert_eq!(result.matching_lines, 2);
            assert!(!result.progress.presentation_limited);
            let hidden = input.find("권한").unwrap();
            assert_eq!(
                lines[0]
                    .matches
                    .iter()
                    .map(|hit| hit.span.clone())
                    .collect::<Vec<_>>(),
                [1..1 + "사용자".len(), hidden..hidden + "권한".len()],
            );
        }
    }

    #[test]
    fn html_comments_discard_long_non_comment_prefixes() {
        let input = format!(
            "[사용자](https://example.org/{}/권한)\n<!-- 권한 -->\n",
            "a".repeat(source::SOURCE_CHUNK_BYTES * 5)
        );
        let mut searcher = InputSearcher::new(InputOptions {
            format: InputFormatSelection::Scope(InputScope::Comments),
            before_context: 1,
            ..InputOptions::default()
        })
        .unwrap();
        searcher.workspace = Workspace::partition(source::SOURCE_CHUNK_BYTES * 4);
        let result = searcher
            .search_reader(
                &matcher("n:권한"),
                PathBuf::from("input.md"),
                input.as_bytes(),
            )
            .unwrap();
        assert_eq!(result.matching_lines, 1);
        let [SearchRecord::Line(before), SearchRecord::Line(hit)] = result.records.as_slice()
        else {
            panic!("expected one context line and one match");
        };
        assert_eq!(before.kind, SearchLineKind::BeforeContext);
        assert_eq!(before.line_number, Some(1));
        assert_eq!(hit.line_number, Some(2));
        assert_eq!(
            hit.absolute_byte_offset,
            (input.find('\n').unwrap() + 1) as u64
        );
    }

    #[test]
    fn cancellation_at_end_of_input_stops_deferred_link_replay() {
        struct CancelOnEof<'a> {
            input: &'a [u8],
            cancelled: &'a AtomicBool,
        }
        impl Read for CancelOnEof<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                let bytes = self.input.read(buffer)?;
                if bytes == 0 {
                    self.cancelled.store(true, Ordering::Release);
                }
                Ok(bytes)
            }
        }
        let input = format!(
            "[사용자](https://example.org/{}/권한)",
            "a".repeat(source::SOURCE_CHUNK_BYTES * 5)
        );
        let cancelled = Arc::new(AtomicBool::new(false));
        let mut searcher = InputSearcher::cancellable(
            InputOptions {
                format: InputFormatSelection::Scope(InputScope::Auto),
                ..InputOptions::default()
            },
            Arc::clone(&cancelled),
            Workspace::partition(source::SOURCE_CHUNK_BYTES * 4),
        )
        .unwrap();
        let error = searcher
            .search_reader_stream(
                &matcher("n:권한"),
                PathBuf::from("input.md"),
                CancelOnEof {
                    input: input.as_bytes(),
                    cancelled: &cancelled,
                },
                |_| panic!("a cancelled search must not publish replay results"),
            )
            .unwrap_err();
        assert!(
            matches!(error, InputSearchError::Io(error) if error.kind() == io::ErrorKind::ConnectionAborted)
        );
    }

    #[test]
    fn auto_replays_raw_hits_when_a_deferred_link_remains_unclosed() {
        let input = format!(
            "[사용자](https://example.org/{}/권한",
            "x".repeat(source::SOURCE_CHUNK_BYTES * 5)
        );
        for scope in [InputScope::Auto, InputScope::Text] {
            let mut searcher = InputSearcher::new(InputOptions {
                format: InputFormatSelection::Scope(scope),
                capture_records: false,
                ..InputOptions::default()
            })
            .unwrap();
            searcher.workspace = Workspace::partition(source::SOURCE_CHUNK_BYTES * 4);
            let result = searcher
                .search_reader(
                    &matcher("n:권한"),
                    PathBuf::from("input.md"),
                    input.as_bytes(),
                )
                .unwrap();
            assert!(result.progress.presentation_limited);
            assert_eq!(result.matching_lines, u64::from(scope == InputScope::Auto));
        }
    }

    #[test]
    fn leading_context_is_read_from_the_source_store_one_line_at_a_time() {
        let rows = 48_000;
        let before = 30_000;
        let source = format!("{}사용자\r\n뒤\r\n", "앞줄입니다\r\n".repeat(rows));
        let line_bytes = "앞줄입니다\r\n".len();
        let mut searcher = InputSearcher::new(InputOptions {
            format: InputFormatSelection::Scope(InputScope::Raw),
            before_context: before,
            after_context: 1,
            ..InputOptions::default()
        })
        .unwrap();
        let mut output_lines = 0;
        searcher
            .search_reader_stream(
                &matcher("n:사용자"),
                PathBuf::from("-"),
                source.as_bytes(),
                |record| {
                    let SearchRecord::Line(line) = record else {
                        return true;
                    };
                    let index = rows - before + output_lines;
                    assert_eq!(line.line_number, Some(index as u64 + 1));
                    if index < rows {
                        assert_eq!(line.kind, SearchLineKind::BeforeContext);
                        assert_eq!(line.absolute_byte_offset, (index * line_bytes) as u64);
                        assert_eq!(
                            line.source.read(0..line.source.len()).unwrap().as_ref(),
                            "앞줄입니다\r\n".as_bytes(),
                        );
                    }
                    output_lines += 1;
                    true
                },
            )
            .unwrap();
        assert_eq!(output_lines, before + 2);
    }

    #[test]
    fn comment_workspace_keeps_searching_after_an_unresolved_group() {
        let program = matcher("n:권한");
        let source = format!("{}\n// 권한.\n", "// 일반 문장\n".repeat(256));
        let view = InputScope::Comments
            .for_extension("rs")
            .with_parser_workspace(4 * 1024);
        let diagnostics = kfind_matcher::SearchDiagnostics::default();
        let mut starts = Vec::new();
        let (finished, status) = program.visit_spans(&source, view, &diagnostics, |hit| {
            starts.push(hit.start);
            true
        });
        assert!(finished);
        assert_eq!(starts, [source.rfind("권한").unwrap()]);
        let mut progress =
            SearchProgress::new(SearchEnumeration::Complete, SearchStatus::Complete, None);
        progress.observe_verification(status, &diagnostics);
        assert!(progress.presentation_limited);
    }

    #[test]
    fn projected_prefixes_keep_one_physical_record_and_its_adjacent_context() {
        let program = matcher("n:사용자");
        let padding = "padding ".repeat(310_000);
        let first = "앞줄입니다.\r\n";
        let hit = "사용자";
        let complete_line = format!("{padding}{hit} {padding}{hit}\r\n");
        let source = format!("{first}{complete_line}뒤줄\n");
        let options = InputOptions {
            format: InputFormatSelection::Scope(InputScope::Auto),
            before_context: 1,
            after_context: 1,
            ..InputOptions::default()
        };
        let search = |source: &str, options| {
            search_reader(
                &program,
                PathBuf::from("input.txt"),
                source.as_bytes(),
                options,
            )
            .unwrap()
        };
        let records = search(&source, options);
        let summary = search(
            &source,
            InputOptions {
                capture_records: false,
                ..options
            },
        );
        assert_eq!(records.progress, summary.progress);
        assert!(!records.progress.presentation_limited);
        assert_eq!(records.matching_lines, 1);
        assert_eq!(records.matched_spans, Some(2));
        let [
            SearchRecord::Line(before),
            SearchRecord::Line(line),
            SearchRecord::Line(after),
        ] = records.records.as_slice()
        else {
            panic!("expected one physical record and two context lines");
        };
        assert_eq!(before.kind, SearchLineKind::BeforeContext);
        assert_eq!(line.line_number, Some(2));
        assert_eq!(line.absolute_byte_offset, first.len() as u64);
        assert_eq!(
            line.source.read(0..line.source.len()).unwrap(),
            complete_line.as_bytes()
        );
        let expected = [padding.len(), padding.len() * 2 + hit.len() + 1];
        assert_eq!(
            line.matches
                .iter()
                .map(|hit| hit.span.start)
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(after.kind, SearchLineKind::AfterContext);
        assert_eq!(after.line_number, Some(3));

        let binary = format!("{first}{padding}{hit} {padding}\0");
        let records = search(&binary, options);
        assert!(records.records.is_empty());
        assert_eq!(
            records.binary_byte_offset,
            binary.find('\0').map(|offset| offset as u64)
        );
    }

    #[test]
    fn auto_keeps_unsettled_raw_candidates_and_open_presentation_at_sentence_cuts() {
        let program = matcher("n:사용자 v:검증하다");
        let prose = "다른 사용자. ".repeat(11_000);
        let source = format!("{prose}검증했다.");
        let auto = InputScope::Auto.for_extension("rs");
        let text = InputScope::Text.for_extension("md");
        assert_eq!(
            program.independent_summary_boundary(&source, auto, false, 0),
            None
        );
        assert!(
            program
                .independent_summary_boundary(&source, text, false, 0)
                .is_some()
        );
        let summary = search_reader(
            &program,
            PathBuf::from("source.rs"),
            source.as_bytes(),
            InputOptions {
                format: InputFormatSelection::Scope(InputScope::Auto),
                capture_records: false,
                ..InputOptions::default()
            },
        )
        .unwrap();
        assert_eq!(summary.matching_lines, 1);
        assert_eq!(summary.progress.enumeration, SearchEnumeration::Complete);

        for opening in ["본문에 r\"", "본문에 /* "] {
            let source = format!("{opening}{prose}");
            assert_eq!(
                program.independent_summary_boundary(&source, auto, true, 0),
                None,
                "{opening}",
            );
        }
    }

    #[test]
    fn presentation_summaries_advance_rejected_plain_starts_before_markup() {
        let program = matcher("(n:사용자 v:검증하다) | (n:관리자 v:확인하다)");
        let padding = "x사용자문서 x관리자문서 ".repeat(9_000);
        for scope in [InputScope::Auto, InputScope::Text] {
            let view = scope.for_extension("md");
            let Some(RawPrefixProgress::Advance {
                discard,
                next_start,
                matched: false,
                ..
            }) = program.raw_prefix_progress(&padding, 0, view, false, false)
            else {
                panic!("the checked {scope:?} identity prefix should advance");
            };
            assert!(discard > padding.len() / 2 && discard < next_start);
            let options = InputOptions {
                format: InputFormatSelection::Scope(scope),
                ..InputOptions::default()
            };
            for (tail, lines) in [
                ("", 0),
                ("관리자가 입력을 확인했다.", 1),
                ("**사용자**가 입력을 검증**했다**.\r\n관리자가 확인했다.", 2),
                ("\r\n\r\n**관리자**가\r\n입력을 확인**했다**.", 1),
            ] {
                let source = format!("{padding}{tail}");
                let records = search_reader(
                    &program,
                    PathBuf::from("input.md"),
                    source.as_bytes(),
                    options,
                )
                .unwrap();
                let summary = search_reader(
                    &program,
                    PathBuf::from("input.md"),
                    source.as_bytes(),
                    InputOptions {
                        capture_records: false,
                        ..options
                    },
                )
                .unwrap();
                assert_eq!(records.matching_lines, lines, "{scope:?}, {tail:?}");
                assert_eq!(summary.matching_lines, records.matching_lines);
                assert_eq!(summary.progress, records.progress);
            }
            let binary = format!("관리자가 입력을 확인했다 {padding}\0");
            let result = search_reader(
                &program,
                PathBuf::from("input.md"),
                binary.as_bytes(),
                InputOptions {
                    capture_records: false,
                    ..options
                },
            )
            .unwrap();
            assert_eq!(result.matching_lines, 0, "{scope:?}");
            assert_eq!(result.binary_byte_offset, Some((binary.len() - 1) as u64));
            assert_eq!(result.progress.enumeration, SearchEnumeration::Stopped);
        }
    }

    #[test]
    fn summaries_keep_compound_gaps_and_morphology_inside_long_unicode_lines() {
        let token = "본문".repeat(35_000);
        let actual = "사용자가 입력을 검증했다.";
        let line = format!("{token} {actual} {token}");
        let program = matcher("n:사용자 v:검증하다");
        for scope in [InputScope::Auto, InputScope::Raw] {
            let mut input = io::Cursor::new(line.as_bytes());
            let result = search_reader(
                &program,
                PathBuf::from("<stdin>"),
                &mut input,
                InputOptions {
                    format: InputFormatSelection::Scope(scope),
                    capture_records: false,
                    stop_after_first_match: true,
                    ..InputOptions::default()
                },
            )
            .unwrap();
            assert_eq!(result.matching_lines, 1, "{scope:?}");
            assert_eq!(result.progress.enumeration, SearchEnumeration::Limited);
            assert!(input.position() < line.len() as u64, "{scope:?}");
        }

        let quoted = matcher("\"alpha beta\" n:사용자");
        let candidates = "alpha   beta ".repeat(9_000);
        let raw = InputScope::Raw.for_extension("");
        let auto = InputScope::Auto.for_extension("");
        assert_eq!(
            quoted.independent_summary_boundary(&candidates, raw, false, 0),
            quoted.independent_summary_boundary(&candidates, auto, false, 0),
        );
        let text = format!("{candidates}사용자.");
        let result = search_reader(
            &quoted,
            PathBuf::from("<stdin>"),
            text.as_bytes(),
            InputOptions {
                format: InputFormatSelection::Scope(InputScope::Auto),
                capture_records: false,
                ..InputOptions::default()
            },
        )
        .unwrap();
        assert_eq!(result.matching_lines, 0);
    }

    #[test]
    fn auto_encoding_detects_utf16_bom() {
        let text = "길을 걸어 갔다.\n";
        let mut encoded = vec![0xff, 0xfe];
        encoded.extend(text.encode_utf16().flat_map(u16::to_le_bytes));

        let result = search_reader(
            &matcher("걷다"),
            PathBuf::from("utf16.txt"),
            encoded.as_slice(),
            InputOptions::default(),
        )
        .unwrap();
        assert_eq!(result.matching_lines, 1);
    }

    #[test]
    fn quiet_confirms_dense_early_matches_and_waits_at_a_cut_token() {
        let input = "길을 걸었다. ".repeat(12_000);
        for scope in [InputScope::Auto, InputScope::Raw, InputScope::Text] {
            let options = InputOptions {
                encoding: InputEncoding::Utf8,
                format: InputFormatSelection::Scope(scope),
                capture_records: false,
                stop_after_first_match: true,
                ..InputOptions::default()
            };
            let mut reader = io::Cursor::new(input.as_bytes());
            let result = search_reader(
                &matcher("v:걷다"),
                PathBuf::from("<stdin>"),
                &mut reader,
                options,
            )
            .unwrap();
            assert_eq!(result.matching_lines, 1, "{scope:?}");
            assert_eq!(result.progress.enumeration, SearchEnumeration::Limited);
            assert!(
                reader.position() < (input.len() / 2) as u64,
                "{scope:?} read {} bytes",
                reader.position()
            );

            let token = "사용자";
            let source = format!(
                "{} {token}문서 {}",
                "z".repeat(65_535 - token.len()),
                "z".repeat(80_000)
            );
            let result = search_reader(
                &matcher("n:사용자"),
                PathBuf::from("<stdin>"),
                source.as_bytes(),
                options,
            )
            .unwrap();
            assert_eq!(result.matching_lines, 0, "{scope:?}");
            assert_eq!(result.progress.enumeration, SearchEnumeration::Complete);
        }
    }

    #[test]
    fn raw_count_skips_verified_dense_lines_until_a_newline_or_nul() {
        let options = InputOptions {
            capture_records: false,
            ..InputOptions::default()
        };
        let first = "사용자가 입력을 검증했다. ".repeat(12_000);
        let program = matcher("n:사용자 v:검증하다");
        for (suffix, expected) in [
            ("", 1),
            ("\n사용자가 입력을 검증했다.\n", 2),
            ("\0\n", 0),
            ("\n\0", 1),
        ] {
            let input = format!("{first}{suffix}");
            let result = search_reader(
                &program,
                PathBuf::from("<stdin>"),
                input.as_bytes(),
                options,
            )
            .unwrap();
            assert_eq!(result.matching_lines, expected, "{suffix:?}");
            if suffix.contains('\0') {
                assert_eq!(
                    result.binary_byte_offset,
                    input.find('\0').map(|offset| offset as u64)
                );
                assert_eq!(result.progress.enumeration, SearchEnumeration::Stopped);
            } else {
                assert_eq!(result.progress.enumeration, SearchEnumeration::Complete);
            }
        }
    }

    #[test]
    fn raw_summaries_resume_after_dense_rejected_anchors() {
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let compile = CompileOptions {
            normalization: NormalizationMode::Canonical,
            boundary: BoundaryPolicy::Token,
            ..CompileOptions::default()
        };
        let plan = compile_query("n:사용자 v:검증하다", &compile, &analyzer).unwrap();
        let program = SearchProgram::from(Arc::new(MorphMatcher::new(Arc::new(plan)).unwrap()));
        let padding = "x사용자문서 ".repeat(9_001);
        let Some(RawPrefixProgress::Advance {
            discard,
            next_start,
            matched: false,
            ..
        }) = program.raw_prefix_progress(
            &padding,
            0,
            InputScope::Raw.for_extension(""),
            false,
            false,
        )
        else {
            panic!("rejected anchors must allow the checked prefix to advance");
        };
        assert!(discard > padding.len() / 2 && discard < next_start);
        let path = PathBuf::from("<stdin>");
        let options = InputOptions {
            capture_records: false,
            ..InputOptions::default()
        };
        let no_match = search_reader(&program, path.clone(), padding.as_bytes(), options).unwrap();
        assert_eq!(no_match.matching_lines, 0);
        assert_eq!(no_match.progress.enumeration, SearchEnumeration::Complete);

        for hit in ["사용자가 입력을 검증했다.", "사용자가 입력을 검증했다."]
        {
            let source = format!("{padding}{hit}\n{hit}");
            let records = search_reader(
                &program,
                path.clone(),
                source.as_bytes(),
                InputOptions::default(),
            )
            .unwrap();
            let summary =
                search_reader(&program, path.clone(), source.as_bytes(), options).unwrap();
            assert_eq!(records.matching_lines, 2, "{hit}");
            assert_eq!(summary.matching_lines, records.matching_lines);
            assert_eq!(summary.progress, records.progress);
        }
    }

    #[test]
    fn raw_reader_preserves_alternate_routes_with_details() {
        let matcher = matcher("(n:길 v:걷다) | (lit:길을 v:걷다)");
        let search = |capture_details| {
            search_reader(
                &matcher,
                PathBuf::from("<stdin>"),
                "🙂 길을 걸었다.\n길도 걸었다.".as_bytes(),
                InputOptions {
                    format: InputFormatSelection::Explicit(InputFormat::Raw),
                    capture_details,
                    ..InputOptions::default()
                },
            )
            .unwrap()
        };
        let basic = search(false);
        let detailed = search(true);
        assert_eq!(basic.progress, detailed.progress);
        assert_eq!(detailed.records.len(), 2);
        for (basic, detailed) in basic.records.iter().zip(&detailed.records) {
            let (SearchRecord::Line(basic), SearchRecord::Line(detailed)) = (basic, detailed)
            else {
                panic!("expected matching lines")
            };
            assert_eq!(basic.matches, detailed.matches);
            assert_eq!(basic.query_atom_indices, detailed.query_atom_indices);
            assert!(basic.evidence.is_empty());
            if detailed.line_number == Some(1) {
                let [evidence] = detailed.evidence.as_slice() else {
                    panic!("expected evidence for the first match")
                };
                assert_eq!(evidence.match_index, 0);
                let [alternative] = evidence.alternatives.as_slice() else {
                    panic!("expected one alternate route")
                };
                assert_eq!(alternative.routed.query_atom_indices, [2, 3]);
                assert_eq!(alternative.routed.matched.span, detailed.matches[0].span);
            } else {
                assert!(detailed.evidence.is_empty());
            }
        }
    }

    #[test]
    fn raw_anchor_candidates_are_verified_within_their_line() {
        let result = search_reader(
            &matcher("권한"),
            PathBuf::from("candidates.txt"),
            "사용자권한\n권한은 있다.\n".as_bytes(),
            InputOptions::default(),
        )
        .unwrap();

        assert_eq!(result.matching_lines, 1);
        let SearchRecord::Line(line) = &result.records[0] else {
            panic!("expected matching line")
        };
        assert_eq!(line.line_number, Some(2));
        assert_eq!(
            line.source
                .read(line.matches[0].span.clone())
                .unwrap()
                .as_ref(),
            "권한은".as_bytes()
        );
    }

    #[test]
    fn quoted_literal_can_match_across_lines() {
        let result = search_reader(
            &matcher("\"권한\n검증\""),
            PathBuf::from("multiline.txt"),
            "앞\n권한\n검증\n뒤\n".as_bytes(),
            InputOptions::default(),
        )
        .unwrap();

        assert_eq!(result.matching_lines, 1);
        let SearchRecord::Line(line) = &result.records[0] else {
            panic!("expected multiline match")
        };
        assert_eq!(line.line_number, Some(2));
        assert_eq!(
            line.source
                .read(line.matches[0].span.clone())
                .unwrap()
                .as_ref(),
            "권한\n검증".as_bytes()
        );
    }

    #[test]
    fn multiline_literal_preserves_output_groups_across_decode_boundaries() {
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let plan = kfind_query::compile_literal_query("권한\r\n검증", &analyzer).unwrap();
        let program = SearchProgram::from(Arc::new(MorphMatcher::new(Arc::new(plan)).unwrap()));
        assert!(structured::multiline_literal(&program, InputFormat::Raw.into()).is_some());
        let path = PathBuf::from("multiline.txt");
        let options = InputOptions {
            before_context: 2,
            after_context: 2,
            capture_details: true,
            ..InputOptions::default()
        };
        let mut bytes = format!(
            "멀리\n앞\n{}권한\r\n검증\n권한\r\n검증\n뒤\n둘\n셋\n넷\n권한\r\n검증\n끝\n",
            "x".repeat(65_520),
        )
        .into_bytes();
        bytes.splice(0..0, [0xff, b'\n']);
        let line_matcher = LineMatcher::new(&program, options);
        let mut collected = CollectedRecords::default();
        let mut sink = MatchSink::new(path.clone(), &line_matcher, options, |record| {
            collected.push(record)
        });
        multiline_searcher(&mut None, options, 8 * 1024 * 1024)
            .unwrap()
            .search_reader(&line_matcher, bytes.as_slice(), &mut sink)
            .unwrap();
        let mut expected = sink.finish();
        expected.records = collected.records;
        struct LimitedRead<'a> {
            bytes: &'a [u8],
            read_size: usize,
        }
        impl Read for LimitedRead<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                let limit = buffer.len().min(self.read_size);
                self.bytes.read(&mut buffer[..limit])
            }
        }
        for read_size in [1, 137, 65_536] {
            let reader = LimitedRead {
                bytes: &bytes,
                read_size,
            };
            let actual = search_reader(&program, path.clone(), reader, options).unwrap();
            assert_eq!(actual, expected, "read size {read_size}");
        }
        let count = search_reader(
            &program,
            path.clone(),
            bytes.as_slice(),
            InputOptions {
                capture_records: false,
                ..InputOptions::default()
            },
        )
        .unwrap();
        assert_eq!(count.matching_lines, expected.matching_lines);
        let quiet = search_reader(
            &program,
            path,
            TailReadError(std::io::Cursor::new(bytes)),
            InputOptions {
                capture_records: false,
                stop_after_first_match: true,
                ..InputOptions::default()
            },
        )
        .unwrap();
        assert_eq!(quiet.matching_lines, 1);
        assert_eq!(quiet.progress.enumeration, SearchEnumeration::Limited);
    }

    #[test]
    fn binary_input_stops_at_nul() {
        let result = search_reader(
            &matcher("걷다"),
            PathBuf::from("binary"),
            b"\0\x01\x02\xea\xb1\xb8\xec\x96\xb4".as_slice(),
            InputOptions::default(),
        )
        .unwrap();

        assert!(!result.has_match());
        assert_eq!(result.binary_byte_offset, Some(0));
        assert_eq!(result.progress.enumeration, SearchEnumeration::Stopped);
    }

    #[test]
    fn record_visitors_report_stopped_for_raw_and_projected_search() {
        let plan = matcher("걷다");
        for scope in [InputScope::Raw, InputScope::Text] {
            let mut searcher = InputSearcher::new(InputOptions {
                format: InputFormatSelection::Scope(scope),
                ..InputOptions::default()
            })
            .unwrap();
            let mut received = Vec::new();
            let result = searcher
                .search_reader_stream(
                    &plan,
                    PathBuf::from("source.md"),
                    "길을 걸었다.\n\n다시 걸었다.".as_bytes(),
                    |record| {
                        received.push(record);
                        false
                    },
                )
                .unwrap();
            assert_eq!(received.len(), 1);
            assert_eq!(result.progress.enumeration, SearchEnumeration::Stopped);
            assert_eq!(result.progress.verification, SearchStatus::Complete);
        }
    }

    #[test]
    fn context_is_reported_without_counting_as_a_match() {
        let result = search_reader(
            &matcher("걷다"),
            PathBuf::from("context.txt"),
            "앞줄\n길을 걸어 갔다.\n뒷줄\n".as_bytes(),
            InputOptions {
                before_context: 1,
                after_context: 1,
                ..InputOptions::default()
            },
        )
        .unwrap();

        assert_eq!(result.matching_lines, 1);
        assert_eq!(result.records.len(), 3);
        assert!(matches!(
            &result.records[0],
            SearchRecord::Line(SearchLine {
                kind: SearchLineKind::BeforeContext,
                ..
            })
        ));
        assert!(matches!(
            &result.records[2],
            SearchRecord::Line(SearchLine {
                kind: SearchLineKind::AfterContext,
                ..
            })
        ));
    }

    #[test]
    fn dense_records_preserve_verified_matches_and_continue_searching() {
        let plan = matcher("권한");
        let count = 65_537;
        for scope in [InputScope::Raw, InputScope::Auto] {
            let input = format!("{}권한.\n\n권한.\n", "권한 ".repeat(count - 1));
            let result = search_reader(
                &plan,
                PathBuf::from("long.md"),
                input.as_bytes(),
                InputOptions {
                    format: InputFormatSelection::Scope(scope),
                    ..InputOptions::default()
                },
            )
            .unwrap();
            assert_eq!(result.progress.enumeration, SearchEnumeration::Complete);
            assert_eq!(result.progress.verification, SearchStatus::Complete);
            assert_eq!(result.matched_spans, Some(count as u64 + 1));
            assert_eq!(result.matching_lines, 2);
            let SearchRecord::Line(line) = &result.records[0] else {
                panic!("expected the dense line");
            };
            assert_eq!(line.matches.len(), count);
            for (index, hit) in line.matches.iter().enumerate() {
                let start = index * "권한 ".len();
                assert_eq!(hit.span, start..start + "권한".len());
            }
        }
    }
}
