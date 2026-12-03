use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use grep_matcher::{LineTerminator, Matcher};
use grep_searcher::{
    BinaryDetection, Encoding, Searcher, SearcherBuilder, Sink, SinkContext, SinkContextKind,
    SinkError, SinkMatch,
};
use kfind_matcher::structured::{
    AdvancedSearch, AtomFragments, InputFormat, InputScope, InputView,
};
use kfind_matcher::{MorphMatcher, SearchStatus};
use kfind_query::PhraseMatch;

use self::line_matcher::LineMatcher;

mod line_matcher;
mod raw_count;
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SearchLine {
    pub kind: SearchLineKind,
    pub line_number: Option<u64>,
    pub absolute_byte_offset: u64,
    pub bytes: Vec<u8>,
    pub matches: Vec<PhraseMatch>,
    pub query_atom_indices: Vec<Vec<usize>>,
    pub atom_fragments: Vec<Vec<AtomFragments>>,
    pub recovered_match_indices: Vec<usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SearchRecord {
    Line(SearchLine),
    ContextBreak,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileSearchResult {
    pub path: PathBuf,
    pub records: Vec<SearchRecord>,
    pub matching_lines: u64,
    pub matched_spans: Option<u64>,
    pub binary_byte_offset: Option<u64>,
    pub structural_verification_incomplete: bool,
    pub status: SearchStatus,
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
    searcher: Searcher,
    structured: Option<structured::StructuredSearcher>,
    options: InputOptions,
    advanced: Option<Arc<AdvancedSearch>>,
}

impl InputSearcher {
    pub fn new(options: InputOptions) -> Result<Self, InputSearchError> {
        Self::with_advanced(options, None)
    }

    pub(crate) fn with_advanced(
        options: InputOptions,
        advanced: Option<Arc<AdvancedSearch>>,
    ) -> Result<Self, InputSearchError> {
        Ok(Self {
            searcher: build_searcher(options)?,
            structured: None,
            options,
            advanced,
        })
    }

    pub fn search_path(
        &mut self,
        matcher: &MorphMatcher,
        path: &Path,
    ) -> Result<FileSearchResult, InputSearchError> {
        let mut records = Vec::new();
        let mut result = self.search_path_stream(matcher, path, |record| {
            records.push(record);
            true
        })?;
        result.records = records;
        Ok(result)
    }

    pub fn search_reader(
        &mut self,
        matcher: &MorphMatcher,
        display_path: PathBuf,
        reader: impl Read,
    ) -> Result<FileSearchResult, InputSearchError> {
        let mut records = Vec::new();
        let mut result = self.search_reader_stream(matcher, display_path, reader, |record| {
            records.push(record);
            true
        })?;
        result.records = records;
        Ok(result)
    }

    pub(crate) fn search_path_stream<F>(
        &mut self,
        matcher: &MorphMatcher,
        path: &Path,
        emit: F,
    ) -> Result<FileSearchResult, InputSearchError>
    where
        F: FnMut(SearchRecord) -> bool,
    {
        let format = self.options.format.resolve(path);
        if let Some(advanced) = self.raw_count(matcher, format) {
            return raw_count::search(
                self.options.encoding,
                advanced,
                path.to_path_buf(),
                std::fs::File::open(path)?,
            );
        }
        if self.requires_buffering(matcher, format) {
            let advanced = self.advanced.clone();
            return self.structured()?.search(
                matcher,
                advanced.as_deref(),
                path.to_path_buf(),
                std::fs::File::open(path)?,
                format,
                emit,
            );
        }
        let line_matcher = LineMatcher::new(
            matcher,
            self.advanced.as_deref(),
            self.options.capture_records,
        );
        let mut sink = MatchSink::new(
            path.to_path_buf(),
            &line_matcher,
            self.options.capture_records,
            emit,
        );
        self.searcher.search_path(&line_matcher, path, &mut sink)?;
        Ok(sink.finish())
    }

    pub(crate) fn search_reader_stream<F>(
        &mut self,
        matcher: &MorphMatcher,
        display_path: PathBuf,
        reader: impl Read,
        emit: F,
    ) -> Result<FileSearchResult, InputSearchError>
    where
        F: FnMut(SearchRecord) -> bool,
    {
        let format = self.options.format.resolve(&display_path);
        if let Some(advanced) = self.raw_count(matcher, format) {
            return raw_count::search(self.options.encoding, advanced, display_path, reader);
        }
        if self.requires_buffering(matcher, format) {
            let advanced = self.advanced.clone();
            return self.structured()?.search(
                matcher,
                advanced.as_deref(),
                display_path,
                reader,
                format,
                emit,
            );
        }
        let line_matcher = LineMatcher::new(
            matcher,
            self.advanced.as_deref(),
            self.options.capture_records,
        );
        let mut sink = MatchSink::new(
            display_path,
            &line_matcher,
            self.options.capture_records,
            emit,
        );
        self.searcher
            .search_reader(&line_matcher, reader, &mut sink)?;
        Ok(sink.finish())
    }

    fn requires_buffering(&self, matcher: &MorphMatcher, format: InputView) -> bool {
        !format.uses_raw_source(matcher.plan().explicit_literal)
            || self.advanced.is_some()
                && (self.options.capture_records
                    || !self.options.stop_after_first_match
                    || Matcher::line_terminator(matcher) != Some(LineTerminator::byte(b'\n')))
    }

    fn raw_count(&self, matcher: &MorphMatcher, format: InputView) -> Option<&AdvancedSearch> {
        if !self.options.capture_records
            && !self.options.stop_after_first_match
            && format.uses_raw_source(matcher.plan().explicit_literal)
            && Matcher::line_terminator(matcher) == Some(LineTerminator::byte(b'\n'))
        {
            self.advanced.as_deref()
        } else {
            None
        }
    }

    fn structured(&mut self) -> Result<&mut structured::StructuredSearcher, InputSearchError> {
        if self.structured.is_none() {
            self.structured = Some(structured::StructuredSearcher::new(self.options)?);
        }
        Ok(self
            .structured
            .as_mut()
            .expect("structured searcher is initialized"))
    }
}

pub fn search_path(
    matcher: &MorphMatcher,
    path: &Path,
    options: InputOptions,
) -> Result<FileSearchResult, InputSearchError> {
    InputSearcher::new(options)?.search_path(matcher, path)
}

pub fn search_reader(
    matcher: &MorphMatcher,
    display_path: PathBuf,
    reader: impl Read,
    options: InputOptions,
) -> Result<FileSearchResult, InputSearchError> {
    InputSearcher::new(options)?.search_reader(matcher, display_path, reader)
}

fn build_searcher(options: InputOptions) -> Result<Searcher, InputSearchError> {
    let mut builder = decoding_searcher(options.encoding)?;
    builder
        .line_number(true)
        .multi_line(true)
        .before_context(options.before_context)
        .after_context(options.after_context)
        .max_matches(options.stop_after_first_match.then_some(1));
    Ok(builder.build())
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
    capture_records: bool,
    emit: F,
}

impl<'a, F> MatchSink<'a, F>
where
    F: FnMut(SearchRecord) -> bool,
{
    fn new(path: PathBuf, matcher: &'a LineMatcher<'a>, capture_records: bool, emit: F) -> Self {
        Self {
            result: FileSearchResult {
                path,
                records: Vec::new(),
                matching_lines: 0,
                matched_spans: capture_records.then_some(0),
                binary_byte_offset: None,
                structural_verification_incomplete: false,
                status: SearchStatus::Complete,
            },
            matcher,
            capture_records,
            emit,
        }
    }

    fn finish(mut self) -> FileSearchResult {
        self.result.structural_verification_incomplete =
            self.matcher.structural_verification_incomplete();
        self.result.status = self.matcher.status();
        self.result
    }

    fn emit_context(&mut self, context: &SinkContext<'_>) -> bool {
        if !self.capture_records {
            return true;
        }
        let kind = match context.kind() {
            SinkContextKind::Before => SearchLineKind::BeforeContext,
            SinkContextKind::After => SearchLineKind::AfterContext,
            SinkContextKind::Other => SearchLineKind::OtherContext,
        };
        (self.emit)(SearchRecord::Line(SearchLine {
            kind,
            line_number: context.line_number(),
            absolute_byte_offset: context.absolute_byte_offset(),
            bytes: context.bytes().to_vec(),
            matches: Vec::new(),
            query_atom_indices: Vec::new(),
            atom_fragments: Vec::new(),
            recovered_match_indices: Vec::new(),
        }))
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
        if self.capture_records {
            let (matches, query_atom_indices) = self.matcher.take_line_matches(matched.bytes())?;
            if let Some(count) = &mut self.result.matched_spans {
                *count += matches.len() as u64;
            }
            return Ok((self.emit)(SearchRecord::Line(SearchLine {
                kind: SearchLineKind::Match,
                line_number: matched.line_number(),
                absolute_byte_offset: matched.absolute_byte_offset(),
                bytes: matched.bytes().to_vec(),
                matches,
                query_atom_indices,
                atom_fragments: Vec::new(),
                recovered_match_indices: Vec::new(),
            })));
        }
        Ok(true)
    }

    fn context(
        &mut self,
        _searcher: &Searcher,
        context: &SinkContext<'_>,
    ) -> Result<bool, Self::Error> {
        Ok(self.emit_context(context))
    }

    fn context_break(&mut self, _searcher: &Searcher) -> Result<bool, Self::Error> {
        if self.capture_records {
            return Ok((self.emit)(SearchRecord::ContextBreak));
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
        Ok(false)
    }
}

#[derive(Debug)]
pub enum InputSearchError {
    Encoding(String),
    MatchLimitExceeded { limit: usize },
    Io(io::Error),
}

impl Display for InputSearchError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Encoding(error) => write!(formatter, "invalid input encoding: {error}"),
            Self::MatchLimitExceeded { limit } => {
                write!(formatter, "matches per line exceed limit {limit}")
            }
            Self::Io(error) => Display::fmt(error, formatter),
        }
    }
}

impl Error for InputSearchError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Encoding(_) | Self::MatchLimitExceeded { .. } => None,
        }
    }
}

impl SinkError for InputSearchError {
    fn error_message<T: Display>(message: T) -> Self {
        let message = message.to_string();
        if let Some(limit) = message
            .strip_prefix("matches per line exceed limit ")
            .and_then(|limit| limit.parse().ok())
        {
            return Self::MatchLimitExceeded { limit };
        }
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

    use kfind_query::{
        BoundaryPolicy, CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query,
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

    fn matcher(query: &str) -> MorphMatcher {
        let lexicons = Arc::new(Lexicons::embedded().unwrap());
        let analyzer = LexiconQueryAnalyzer::new(lexicons);
        let options = CompileOptions {
            boundary: BoundaryPolicy::Token,
            ..CompileOptions::default()
        };
        let plan = compile_query(query, &options, &analyzer).unwrap();
        MorphMatcher::new(Arc::new(plan)).unwrap()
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
        assert_eq!(result.matched_spans, Some(1));
        let SearchRecord::Line(line) = &result.records[0] else {
            panic!("expected matching line")
        };
        assert_eq!(line.line_number, Some(1));
        assert_eq!(&line.bytes[line.matches[0].span.clone()], "걸어".as_bytes());
    }

    #[test]
    fn raw_recovery_stops_reading_after_the_first_match_for_quiet_search() {
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let plan = compile_query("adj:아니다", &CompileOptions::default(), &analyzer).unwrap();
        let matcher = Arc::new(MorphMatcher::new(Arc::new(plan)).unwrap());
        let advanced = Arc::new(AdvancedSearch::new(Arc::clone(&matcher), None, true, false));
        let input = "답이 아니다면 고친다.\n".repeat(8_192).into_bytes();
        for quiet in [true, false] {
            let mut searcher = InputSearcher::with_advanced(
                InputOptions {
                    capture_records: false,
                    stop_after_first_match: quiet,
                    ..InputOptions::default()
                },
                Some(Arc::clone(&advanced)),
            )
            .unwrap();
            let result = searcher.search_reader(
                &matcher,
                PathBuf::from("<memory>"),
                TailReadError(std::io::Cursor::new(input.clone())),
            );
            if quiet {
                assert_eq!(result.unwrap().matching_lines, 1);
            } else {
                assert!(
                    matches!(result, Err(InputSearchError::Io(error)) if error.to_string().contains("unexpected read beyond the test prefix"))
                );
            }
        }
    }

    #[test]
    fn quiet_comment_search_only_stops_on_a_closed_region() {
        let code = "let value = 0;\n".repeat(8192);
        let continued = "/// 아직 끝나지 않은 주석이다.\n".repeat(8192);
        for (input, closes_before_tail) in [
            (format!("// 다시 **걸었다**.\n{code}"), true),
            (format!("/** 다시 **걸었다**. */\n{code}"), true),
            (format!("/* 다시 걸었다.\n{code}"), false),
            (format!("/// 다시 걸었다.\n{continued}"), false),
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
                assert_eq!(result.unwrap().matching_lines, 1);
            } else {
                assert!(
                    matches!(result, Err(InputSearchError::Io(error)) if error.to_string().contains("unexpected read beyond the test prefix"))
                );
            }
        }
    }

    #[test]
    fn raw_advanced_count_matches_the_record_path_across_decode_batches() {
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let plan = compile_query("adj:아니다", &CompileOptions::default(), &analyzer).unwrap();
        let matcher = Arc::new(MorphMatcher::new(Arc::new(plan)).unwrap());
        let advanced = Arc::new(AdvancedSearch::new(Arc::clone(&matcher), None, true, false));
        let text = format!(
            "{}답이 아니다면 고친다. 답이 아니라면 고친다.\r\n{}답이 아니라면 고친다.",
            "alphabetic filler without matches.\r\n".repeat(28_342),
            "x".repeat(1_100_000) + "\n",
        );
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        let run = |capture_records| {
            InputSearcher::with_advanced(
                InputOptions {
                    capture_records,
                    ..InputOptions::default()
                },
                Some(Arc::clone(&advanced)),
            )
            .unwrap()
            .search_reader(&matcher, PathBuf::from("<memory>"), bytes.as_slice())
            .unwrap()
        };
        let records = run(true);
        let count = run(false);
        assert_eq!(records.matching_lines, 2);
        assert_eq!(count.matching_lines, records.matching_lines);
        assert_eq!(count.status, records.status);
        assert_eq!(
            count.structural_verification_incomplete,
            records.structural_verification_incomplete
        );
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
            &line.bytes[line.matches[0].span.clone()],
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
            &line.bytes[line.matches[0].span.clone()],
            "권한\n검증".as_bytes()
        );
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
    fn line_match_metadata_stops_at_the_configured_limit() {
        let matcher = matcher("권한");
        let error = line_matcher::collect_line_matches(&matcher, "권한 권한 권한".as_bytes(), 2)
            .unwrap_err();

        assert!(matches!(
            error,
            InputSearchError::MatchLimitExceeded { limit: 2 }
        ));
    }

    #[test]
    fn line_match_metadata_handoff_is_one_shot_without_panicking() {
        let matcher = matcher("권한");
        let line_matcher = LineMatcher::new(&matcher, None, true);
        let found = grep_matcher::Matcher::find_at(&line_matcher, "권한".as_bytes(), 0)
            .expect("line evaluation must succeed");
        assert_eq!(
            found.map(|matched| matched.start()..matched.end()),
            Some(0..6)
        );

        let matches = line_matcher
            .take_line_matches("권한\n".as_bytes())
            .expect("sink must consume the pending line evaluation");
        assert_eq!(matches.0.len(), 1);

        let error = line_matcher
            .take_line_matches("권한\n".as_bytes())
            .unwrap_err();
        assert!(matches!(error, InputSearchError::Io(_)));
    }
}
