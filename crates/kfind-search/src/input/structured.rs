use std::cell::Cell;
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};

use grep_matcher::{Match, Matcher, NoCaptures, NoError};
use grep_searcher::{Searcher, Sink, SinkContext};
use kfind_matcher::SearchDiagnostics;
use kfind_matcher::structured::{
    InputFormat, InputView, ProjectedMatch, SearchEnumeration, SearchProgram, SearchProgress,
};

use super::{
    FileSearchResult, InputFormatSelection, InputOptions, InputSearchError, SearchLine,
    SearchLineKind, SearchRecord, decoding_searcher, line_matcher::MAX_MATCHES_PER_RECORD,
};

mod lines;

use self::lines::{LineCheckpoints, LineOffsets};

const COMMENT_PROBE_BYTES: usize = 64 * 1024;

impl InputFormatSelection {
    pub(super) fn resolve(self, path: &Path) -> InputView {
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        match self {
            Self::Explicit(format) => format.into(),
            Self::Auto => InputFormat::for_extension(extension).into(),
            Self::Scope(scope) => scope.for_extension(extension),
        }
    }
}

pub(super) struct StructuredSearcher {
    decoder: Searcher,
    options: InputOptions,
}

impl StructuredSearcher {
    pub(super) fn new(options: InputOptions) -> Result<Self, InputSearchError> {
        Ok(Self {
            decoder: decoding_searcher(options.encoding)?.passthru(true).build(),
            options,
        })
    }

    pub(super) fn search(
        &mut self,
        matcher: &SearchProgram,
        path: PathBuf,
        reader: impl Read,
        format: InputView,
        emit: impl FnMut(SearchRecord) -> bool,
    ) -> Result<FileSearchResult, InputSearchError> {
        let early_match = Cell::new(None);
        let initial = SearchProgress::new(
            SearchEnumeration::Complete,
            matcher.initial_status(),
            matcher.precision_profile(),
        );
        let prefix_progress = Cell::new(initial);
        let prefix = if self.options.stop_after_first_match && !self.options.capture_records {
            format.complete_comments_in_prefix()
        } else {
            None
        };
        let mut probe = |source: &str| {
            let Some(prefix) = prefix else {
                return PrefixAction::Keep;
            };
            let consumed = matcher.independent_comment_prefix(source, format);
            let (probe_source, probe_view) = if consumed > 0 {
                (&source[..consumed], format)
            } else {
                (source, prefix)
            };
            let diagnostics = SearchDiagnostics::default();
            let (finished, status) =
                matcher.visit_spans(probe_source, probe_view, &diagnostics, |_| false);
            let mut progress = prefix_progress.get();
            progress.observe_verification(status, &diagnostics);
            if !finished {
                progress.enumeration = SearchEnumeration::Limited;
                early_match.set(Some(progress));
                PrefixAction::Match
            } else if consumed > 0 {
                prefix_progress.set(progress);
                PrefixAction::Discard(consumed)
            } else {
                PrefixAction::Keep
            }
        };
        let probe: Option<&mut dyn FnMut(&str) -> PrefixAction> = if prefix.is_some() {
            Some(&mut probe)
        } else {
            None
        };
        let mut decoded = DecodedSource {
            bytes: Vec::new(),
            line_starts: self.options.capture_records.then(LineCheckpoints::default),
            binary_offset: None,
            probe,
        };
        self.decoder
            .search_reader(NeverMatch, reader, &mut decoded)?;
        let source = std::str::from_utf8(&decoded.bytes)
            .map_err(|error| InputSearchError::Encoding(error.to_string()))?;
        let diagnostics = SearchDiagnostics::default();
        let mut result = FileSearchResult {
            path,
            records: Vec::new(),
            matching_lines: 0,
            matched_spans: self.options.capture_records.then_some(0),
            binary_byte_offset: decoded.binary_offset,
            progress: prefix_progress.get(),
        };
        if let Some(progress) = early_match.get() {
            result.matching_lines = 1;
            result.progress = progress;
            return Ok(result);
        }
        if decoded.binary_offset.is_some() {
            result.progress.enumeration = SearchEnumeration::Stopped;
        }
        let Some(starts) = decoded.line_starts else {
            let mut result = result;
            let mut matched_line_end = 0;
            let observe = |span: Range<usize>| {
                if span.start >= matched_line_end {
                    result.matching_lines += 1;
                }
                if self.options.stop_after_first_match {
                    return false;
                }
                if span.end > matched_line_end {
                    // Include the line containing the last byte of the match.
                    let last = span.end - 1;
                    matched_line_end = source.as_bytes()[last..]
                        .iter()
                        .position(|byte| *byte == b'\n')
                        .map_or(source.len(), |offset| last + offset + 1);
                }
                true
            };
            let (finished, status) = matcher.visit_spans(source, format, &diagnostics, observe);
            result.progress.observe_verification(status, &diagnostics);
            if !finished {
                result.progress.enumeration = SearchEnumeration::Limited;
            }
            return Ok(result);
        };
        let mut records = Records {
            source: source.as_bytes(),
            starts: LineOffsets::new(source.as_bytes(), starts),
            options: self.options,
            emit,
            pending: None,
            last_match_end: None,
            next_line: 0,
            result,
        };
        let emit = |matched| records.push(matched);
        let (finished, status) = if self.options.capture_details {
            matcher.visit_source_matches(source, format, &diagnostics, true, emit)
        } else {
            matcher.visit_matches(source, format, &diagnostics, emit)
        };
        if !(finished && records.flush() && records.after_context(records.starts.len())) {
            records.result.progress.enumeration = SearchEnumeration::Stopped;
        }
        records
            .result
            .progress
            .observe_verification(status, &diagnostics);
        Ok(records.result)
    }
}

pub(super) struct NeverMatch;

impl Matcher for NeverMatch {
    type Captures = NoCaptures;
    type Error = NoError;

    fn find_at(&self, _: &[u8], _: usize) -> Result<Option<Match>, NoError> {
        Ok(None)
    }

    fn new_captures(&self) -> Result<NoCaptures, NoError> {
        Ok(NoCaptures::new())
    }
}

struct DecodedSource<'a> {
    bytes: Vec<u8>,
    line_starts: Option<LineCheckpoints>,
    binary_offset: Option<u64>,
    probe: Option<&'a mut dyn FnMut(&str) -> PrefixAction>,
}

enum PrefixAction {
    Match,
    Discard(usize),
    Keep,
}

impl Sink for DecodedSource<'_> {
    type Error = InputSearchError;

    fn matched(
        &mut self,
        _: &Searcher,
        _: &grep_searcher::SinkMatch<'_>,
    ) -> Result<bool, Self::Error> {
        unreachable!("the input decoder receives every physical line as context")
    }

    fn context(&mut self, _: &Searcher, context: &SinkContext<'_>) -> Result<bool, Self::Error> {
        if let Some(starts) = &mut self.line_starts {
            starts.push(self.bytes.len());
        }
        self.bytes.extend_from_slice(context.bytes());
        if self.bytes.len() >= COMMENT_PROBE_BYTES
            && let Some(probe) = self.probe.take()
            && self.bytes.len() <= 2 * COMMENT_PROBE_BYTES
            && self.bytes.ends_with(b"\n")
        {
            let prefix = std::str::from_utf8(&self.bytes)
                .map_err(|error| InputSearchError::Encoding(error.to_string()))?;
            match probe(prefix) {
                PrefixAction::Match => return Ok(false),
                PrefixAction::Discard(consumed) => {
                    self.bytes.drain(..consumed);
                    self.probe = Some(probe);
                }
                PrefixAction::Keep => {}
            }
        }
        Ok(true)
    }

    fn binary_data(&mut self, _: &Searcher, offset: u64) -> Result<bool, Self::Error> {
        self.binary_offset = Some(offset);
        Ok(false)
    }
}

struct Pending {
    lines: Range<usize>,
    matches: Vec<ProjectedMatch>,
}

struct Records<'a, F> {
    source: &'a [u8],
    starts: LineOffsets<'a>,
    options: InputOptions,
    emit: F,
    pending: Option<Pending>,
    last_match_end: Option<usize>,
    next_line: usize,
    result: FileSearchResult,
}

impl<F: FnMut(SearchRecord) -> bool> Records<'_, F> {
    fn push(&mut self, matched: ProjectedMatch) -> bool {
        let span = &matched.routed.matched.span;
        let first = self.starts.line_at(span.start);
        let end = self.starts.line_at(span.end - 1) + 1;
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.lines.end <= first)
            && !self.flush()
        {
            return false;
        }
        if self.options.stop_after_first_match && self.result.has_match() {
            self.after_context(first);
            return false;
        }
        let pending = self.pending.get_or_insert_with(|| Pending {
            lines: first..end,
            matches: Vec::new(),
        });
        pending.lines.end = pending.lines.end.max(end);
        if pending.matches.len() == MAX_MATCHES_PER_RECORD {
            if self.result.progress.enumeration == SearchEnumeration::Complete {
                self.result.progress.enumeration = SearchEnumeration::Limited;
            }
        } else {
            pending.matches.push(matched);
        }
        true
    }

    fn flush(&mut self) -> bool {
        let Some(pending) = self.pending.take() else {
            return true;
        };
        self.result.matching_lines += 1;
        let first = pending.lines.start;
        if !self.after_context(first) {
            return false;
        }
        let before = first
            .saturating_sub(self.options.before_context)
            .max(self.next_line);
        if self.last_match_end.is_some()
            && self.next_line < before
            && (self.options.before_context != 0 || self.options.after_context != 0)
            && !(self.emit)(SearchRecord::ContextBreak)
        {
            return false;
        }
        if !self.context(before..first, SearchLineKind::BeforeContext) {
            return false;
        }
        let start = self.starts.offset(first);
        let mut record = self.line(pending.lines.clone(), SearchLineKind::Match);
        for mut matched in pending.matches {
            if matched.recovered
                || !matched.precision.is_empty()
                || !matched.alternatives.is_empty()
            {
                for alternate in &mut matched.alternatives {
                    relative_atoms(&mut alternate.routed.matched, &mut alternate.atoms, start);
                    for span in &mut alternate.fragments {
                        relative(span, start);
                    }
                }
                record.evidence.push(super::FileMatchEvidence {
                    match_index: record.matches.len(),
                    recovered: matched.recovered,
                    edits: matched.recoveries,
                    precision: matched.precision,
                    alternatives: matched.alternatives,
                });
            }
            relative_atoms(&mut matched.routed.matched, &mut matched.atoms, start);
            record.matches.push(matched.routed.matched);
            record
                .query_atom_indices
                .push(matched.routed.query_atom_indices);
            record.atom_fragments.push(matched.atoms);
        }
        if let Some(total) = &mut self.result.matched_spans {
            *total += record.matches.len() as u64;
        }
        self.next_line = pending.lines.end;
        self.last_match_end = Some(self.next_line);
        (self.emit)(SearchRecord::Line(record))
    }

    fn after_context(&mut self, until: usize) -> bool {
        let Some(end) = self.last_match_end else {
            return true;
        };
        let end = end.saturating_add(self.options.after_context).min(until);
        if !self.context(self.next_line..end, SearchLineKind::AfterContext) {
            return false;
        }
        self.next_line = end;
        true
    }

    fn context(&mut self, lines: Range<usize>, kind: SearchLineKind) -> bool {
        lines.into_iter().all(|line| {
            let record = self.line(line..line + 1, kind);
            (self.emit)(SearchRecord::Line(record))
        })
    }

    fn line(&mut self, lines: Range<usize>, kind: SearchLineKind) -> SearchLine {
        let start = self.starts.offset(lines.start);
        let end = self.starts.offset(lines.end);
        SearchLine {
            kind,
            line_number: Some(lines.start as u64 + 1),
            absolute_byte_offset: start as u64,
            bytes: self.source[start..end].to_vec(),
            matches: Vec::new(),
            query_atom_indices: Vec::new(),
            atom_fragments: Vec::new(),
            evidence: Vec::new(),
        }
    }
}

fn relative_atoms(
    matched: &mut kfind_query::PhraseMatch,
    atoms: &mut [kfind_matcher::structured::AtomFragments],
    base: usize,
) {
    relative(&mut matched.span, base);
    for atom in &mut matched.atoms {
        relative(&mut atom.core, base);
        relative(&mut atom.token, base);
    }
    for span in atoms
        .iter_mut()
        .flat_map(|atom| atom.core.iter_mut().chain(&mut atom.token))
    {
        relative(span, base);
    }
}

fn relative(span: &mut Range<usize>, base: usize) {
    span.start -= base;
    span.end -= base;
}
