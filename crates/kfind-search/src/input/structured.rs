use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};

use grep_matcher::{Match, Matcher, NoCaptures, NoError};
use grep_searcher::{Searcher, Sink, SinkContext};
use kfind_matcher::SearchDiagnostics;
use kfind_matcher::structured::{
    InputFormat, InputScope, InputView, ProjectedMatch, SearchEnumeration, SearchProgram,
    SearchProgress,
};

use super::{
    FileSearchResult, InputFormatSelection, InputOptions, InputSearchError, SearchLine,
    SearchLineKind, SearchRecord, decoding_searcher, line_matcher::MAX_MATCHES_PER_RECORD,
};

mod lines;

use self::lines::{LineCheckpoints, LineOffsets};

const PROBE_BYTES: usize = 64 * 1024;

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

pub(super) fn search(
    matcher: &SearchProgram,
    path: PathBuf,
    reader: impl Read,
    format: InputView,
    options: InputOptions,
    mut emit: impl FnMut(SearchRecord) -> bool,
) -> Result<FileSearchResult, InputSearchError> {
    let mut result = FileSearchResult {
        path,
        records: Vec::new(),
        matching_lines: 0,
        matched_spans: options.capture_records.then_some(0),
        binary_byte_offset: None,
        progress: SearchProgress::new(
            SearchEnumeration::Complete,
            matcher.initial_status(),
            matcher.precision_profile(),
        ),
    };
    let mut position = BatchPosition::default();
    let mut stopped = false;
    let prefix = if options.stop_after_first_match && !options.capture_records {
        format.complete_comments_in_prefix()
    } else {
        None
    };
    let stream_auto = matches!(
        options.format,
        InputFormatSelection::Scope(InputScope::Auto)
    ) && options.before_context == 0
        && options.after_context == 0;
    let mut probe = |source: &str| {
        if stream_auto
            && let Some((consumed, search_view)) = matcher.independent_auto_prefix(source, format)
        {
            let batch = &source[..consumed];
            if !search_decoded(
                matcher,
                batch,
                search_view,
                options,
                position,
                &mut emit,
                &mut result,
            ) {
                stopped = true;
                return PrefixAction::Stop;
            }
            position.bytes += consumed;
            if options.capture_records {
                position.lines += batch.bytes().filter(|&byte| byte == b'\n').count();
            }
            return PrefixAction::Discard(consumed);
        }
        let Some(comment_prefix) = prefix else {
            return PrefixAction::Keep;
        };
        let consumed = matcher.independent_comment_prefix(source, format);
        let (probe_source, probe_view) = if consumed > 0 {
            (&source[..consumed], format)
        } else {
            (source, comment_prefix)
        };
        let diagnostics = SearchDiagnostics::default();
        let (finished, status) =
            matcher.visit_spans(probe_source, probe_view, &diagnostics, |_| false);
        if !finished {
            result.progress.observe_verification(status, &diagnostics);
            result.progress.enumeration = SearchEnumeration::Limited;
            result.matching_lines = 1;
            stopped = true;
            PrefixAction::Stop
        } else if consumed > 0 {
            result.progress.observe_verification(status, &diagnostics);
            PrefixAction::Discard(consumed)
        } else {
            PrefixAction::Keep
        }
    };
    let mut decoded = DecodedSource {
        bytes: Vec::new(),
        binary_offset: None,
        probe: &mut probe,
        probe_at: if stream_auto || prefix.is_some() {
            PROBE_BYTES
        } else {
            usize::MAX
        },
    };
    decoding_searcher(options.encoding)?
        .passthru(true)
        .build()
        .search_reader(NeverMatch, reader, &mut decoded)?;
    let DecodedSource {
        bytes,
        binary_offset,
        ..
    } = decoded;
    if stopped {
        return Ok(result);
    }
    let source = std::str::from_utf8(&bytes)
        .map_err(|error| InputSearchError::Encoding(error.to_string()))?;
    result.binary_byte_offset = binary_offset;
    if binary_offset.is_some() {
        result.progress.enumeration = SearchEnumeration::Stopped;
    }
    search_decoded(
        matcher,
        source,
        format,
        options,
        position,
        &mut emit,
        &mut result,
    );
    Ok(result)
}

#[derive(Clone, Copy, Default)]
struct BatchPosition {
    bytes: usize,
    lines: usize,
}

fn search_decoded(
    matcher: &SearchProgram,
    source: &str,
    format: InputView,
    options: InputOptions,
    position: BatchPosition,
    emit: &mut dyn FnMut(SearchRecord) -> bool,
    result: &mut FileSearchResult,
) -> bool {
    let diagnostics = SearchDiagnostics::default();
    let format = format.at(position.bytes);
    if !options.capture_records {
        let mut matched_line_end = 0;
        let observe = |span: Range<usize>| {
            if span.start - position.bytes >= matched_line_end {
                result.matching_lines += 1;
            }
            if options.stop_after_first_match {
                return false;
            }
            if span.end - position.bytes > matched_line_end {
                // Include the line containing the last byte of the match.
                let last = span.end - position.bytes - 1;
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
        return finished;
    }
    let mut starts = LineCheckpoints::default();
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        starts.push(offset);
        offset += line.len();
    }
    let mut records = Records {
        source: source.as_bytes(),
        starts: LineOffsets::new(source.as_bytes(), starts),
        options,
        position,
        emit,
        pending: None,
        last_match_end: None,
        next_line: 0,
        result,
    };
    let emit = |matched| records.push(matched);
    let (finished, status) = if options.capture_details {
        matcher.visit_source_matches(source, format, &diagnostics, true, emit)
    } else {
        matcher.visit_matches(source, format, &diagnostics, emit)
    };
    let finished = finished && records.flush() && records.after_context(records.starts.len());
    if !finished {
        records.result.progress.enumeration = SearchEnumeration::Stopped;
    }
    records
        .result
        .progress
        .observe_verification(status, &diagnostics);
    finished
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
    binary_offset: Option<u64>,
    probe: &'a mut dyn FnMut(&str) -> PrefixAction,
    probe_at: usize,
}

enum PrefixAction {
    Stop,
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
        let line = context.bytes();
        let borrowed = self.bytes.is_empty();
        let available = if borrowed {
            line
        } else {
            self.bytes.extend_from_slice(line);
            &self.bytes
        };
        let mut discarded = 0;
        if available.len() >= self.probe_at && available.ends_with(b"\n") {
            let prefix = std::str::from_utf8(available)
                .map_err(|error| InputSearchError::Encoding(error.to_string()))?;
            match (self.probe)(prefix) {
                PrefixAction::Stop => return Ok(false),
                PrefixAction::Discard(consumed) => {
                    discarded = consumed;
                    self.probe_at = PROBE_BYTES;
                }
                PrefixAction::Keep => {
                    // A pending block may span arbitrarily many reads. Double the
                    // checkpoint to keep the total cost of reconsidering it linear.
                    self.probe_at = available.len().saturating_mul(2);
                }
            }
        }
        if borrowed {
            self.bytes.extend_from_slice(&line[discarded..]);
        } else if discarded > 0 {
            self.bytes.drain(..discarded);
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

struct Records<'a> {
    source: &'a [u8],
    starts: LineOffsets<'a>,
    options: InputOptions,
    emit: &'a mut dyn FnMut(SearchRecord) -> bool,
    pending: Option<Pending>,
    last_match_end: Option<usize>,
    next_line: usize,
    result: &'a mut FileSearchResult,
    position: BatchPosition,
}

impl Records<'_> {
    fn push(&mut self, matched: ProjectedMatch) -> bool {
        let span = &matched.routed.matched.span;
        let first = self.starts.line_at(span.start - self.position.bytes);
        let end = self.starts.line_at(span.end - self.position.bytes - 1) + 1;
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
        let start = self.position.bytes + self.starts.offset(first);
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
            line_number: Some((self.position.lines + lines.start) as u64 + 1),
            absolute_byte_offset: (self.position.bytes + start) as u64,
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
