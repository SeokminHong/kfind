use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};

use grep_matcher::{LineTerminator, Matcher as _};
use kfind_matcher::SearchDiagnostics;
use kfind_matcher::structured::{
    InputFormat, InputScope, InputView, ProjectedMatch, SearchEnumeration, SearchProgram,
    SearchProgress,
};

use super::{
    FileSearchResult, InputFormatSelection, InputOptions, InputSearchError, SearchLine,
    SearchLineKind, SearchRecord, line_matcher::MAX_MATCHES_PER_RECORD,
};

mod decoder;
mod lines;

use self::lines::{LineCheckpoints, LineOffsets};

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
    let stream_raw = !options.capture_records
        && format.uses_raw_source(matcher.standard().plan().explicit_literal)
        && matcher.standard().line_terminator() == Some(LineTerminator::byte(b'\n'));
    let raw_bytes = stream_raw && !matcher.is_advanced();
    let summary = !options.capture_records && (stream_raw || stream_auto);
    let mut probe = |source: &str, line_end: usize| {
        let lines = &source[..line_end];
        let independent = if stream_raw && line_end > 0 {
            Some((line_end, format))
        } else if stream_auto {
            matcher.independent_auto_prefix(lines, format)
        } else {
            None
        };
        let independent = independent.or_else(|| {
            if summary && line_end == 0 {
                matcher
                    .independent_summary_boundary(source, format)
                    .map(|end| (end, format))
            } else {
                None
            }
        });
        if let Some((consumed, search_view)) = independent {
            let batch = &source[..consumed];
            if !search_decoded(
                matcher,
                batch,
                search_view,
                options,
                &mut position,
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
        let consumed = matcher.independent_comment_prefix(lines, format);
        let (probe_source, probe_view) = if consumed > 0 {
            (&lines[..consumed], format)
        } else {
            (lines, comment_prefix)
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
    let decoder::Tail {
        bytes,
        binary_offset,
    } = decoder::search(
        options.encoding,
        reader,
        stream_raw || stream_auto || prefix.is_some(),
        summary,
        raw_bytes,
        &mut probe,
    )?;
    if stopped {
        return Ok(result);
    }
    result.binary_byte_offset = binary_offset;
    if binary_offset.is_some() {
        result.progress.enumeration = SearchEnumeration::Stopped;
        if bytes.is_empty() && position.tail_line == OpenLine::Counted {
            result.matching_lines -= 1;
        }
    }
    let source = match std::str::from_utf8(&bytes) {
        Ok(source) => source,
        Err(_) if raw_bytes => {
            let diagnostics = SearchDiagnostics::default();
            for (index, line) in bytes.split_inclusive(|&byte| byte == b'\n').enumerate() {
                if (index > 0 || position.tail_line == OpenLine::Unmatched)
                    && matcher
                        .standard()
                        .find_span_at_with_diagnostics(line, 0, &diagnostics)
                        .is_some()
                {
                    result.matching_lines += 1;
                    if options.stop_after_first_match {
                        result.progress.enumeration = SearchEnumeration::Limited;
                        break;
                    }
                }
            }
            result
                .progress
                .observe_verification(matcher.initial_status(), &diagnostics);
            return Ok(result);
        }
        Err(error) => return Err(InputSearchError::Encoding(error.to_string())),
    };
    search_decoded(
        matcher,
        source,
        format,
        options,
        &mut position,
        &mut emit,
        &mut result,
    );
    Ok(result)
}

#[derive(Clone, Copy, Default)]
struct BatchPosition {
    bytes: usize,
    lines: usize,
    tail_line: OpenLine,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum OpenLine {
    #[default]
    Unmatched,
    Covered,
    Counted,
}

fn search_decoded(
    matcher: &SearchProgram,
    source: &str,
    format: InputView,
    options: InputOptions,
    position: &mut BatchPosition,
    emit: &mut dyn FnMut(SearchRecord) -> bool,
    result: &mut FileSearchResult,
) -> bool {
    let diagnostics = SearchDiagnostics::default();
    let format = format.at(position.bytes);
    if !options.capture_records {
        let mut matched_line_end = if position.tail_line != OpenLine::Unmatched {
            source.find('\n').map_or(source.len(), |offset| offset + 1)
        } else {
            0
        };
        let tail_start = source.rfind('\n').map_or(0, |offset| offset + 1);
        let mut tail_counted = tail_start == 0 && position.tail_line == OpenLine::Counted;
        let observe = |span: Range<usize>| {
            if span.start - position.bytes >= matched_line_end {
                result.matching_lines += 1;
                tail_counted = span.start - position.bytes >= tail_start;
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
        position.tail_line =
            if source.is_empty() || source.ends_with('\n') || matched_line_end != source.len() {
                OpenLine::Unmatched
            } else if tail_counted {
                OpenLine::Counted
            } else {
                OpenLine::Covered
            };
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
        position: *position,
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

enum PrefixAction {
    Stop,
    Discard(usize),
    Keep,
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
