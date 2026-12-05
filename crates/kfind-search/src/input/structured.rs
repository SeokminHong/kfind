use std::io::{self, Read};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use grep_matcher::{LineTerminator, Matcher as _};
use kfind_matcher::structured::{
    InputFormat, InputScope, InputView, ProjectedMatch, RawPrefixProgress, RootCodeFence,
    SearchEnumeration, SearchProgram, SearchProgress,
};
use kfind_matcher::{SearchDiagnostics, SearchStatus};

use super::{
    FileSearchResult, InputFormatSelection, InputOptions, InputSearchError, SearchLine,
    SearchLineKind, SearchRecord, SourceStore, Workspace,
};

mod decoder;
mod lines;
mod link;
mod literal;
mod raw;

use self::lines::{LineCheckpoints, LineOffsets};
pub(super) use self::literal::multiline_literal;
use crate::record_memory::projected_bytes;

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
    (workspace, cancelled): (Workspace, Option<&AtomicBool>),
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
    if let Some(needle) = multiline_literal(matcher, format) {
        return literal::search(
            matcher,
            needle,
            reader,
            options,
            workspace.decoder,
            emit,
            result,
        );
    }
    let (parser_space, verification_space) = if matcher.is_advanced() {
        workspace.advanced_regions()
    } else {
        (workspace.parser, 0)
    };
    let format = format
        .with_parser_workspace(parser_space)
        .with_verification_workspace(verification_space);
    let mut state = BatchState::default();
    let mut store = options.capture_records.then(SourceStore::default);
    let mut stopped = false;
    let prefix = if options.stop_after_first_match && !options.capture_records {
        format.complete_comments_in_prefix()
    } else {
        None
    };
    let stream_presentation = matches!(
        options.format,
        InputFormatSelection::Scope(InputScope::Auto | InputScope::Text | InputScope::Comments)
    );
    let stream_raw = format.uses_raw_source(matcher.standard().plan().explicit_literal)
        && matcher.standard().line_terminator() == Some(LineTerminator::byte(b'\n'));
    let raw_bytes = stream_raw && !matcher.is_advanced();
    let capture_raw = raw_bytes && options.capture_records;
    let capture_advanced_raw = stream_raw && matcher.is_advanced() && options.capture_records;
    let summary = !options.capture_records && (stream_raw || stream_presentation);
    let mut presentation = RootPresentation::default();
    let auto_root = options.format == InputFormatSelection::Scope(InputScope::Auto);
    let stream_root_presentation = format.has_root_markdown()
        && (auto_root || options.format == InputFormatSelection::Scope(InputScope::Text))
        && matcher.standard().line_terminator() == Some(LineTerminator::byte(b'\n'))
        && !stream_raw;
    let mut markdown_root = stream_root_presentation;
    let mut inline_restart = false;
    let mut deferred = None;
    let mut probe = |decoded: decoder::Prefix<'_>,
                     line_end: usize,
                     offset: usize,
                     store: Option<&mut SourceStore>,
                     reference_definitions_absent: bool| {
        let bytes = decoded.bytes();
        let format = if reference_definitions_absent {
            format.without_reference_definitions()
        } else {
            format
        };
        state.position.bytes = offset;
        let at = state.position.raw_start.saturating_sub(offset);
        if capture_raw {
            let (batch, discard, frontier) = if line_end != 0 {
                (&bytes[..line_end], line_end, line_end)
            } else if let Some(boundary) = matcher.standard_raw_frontier(bytes, at) {
                (bytes, boundary.start, boundary.end)
            } else {
                return PrefixAction::Keep;
            };
            let store = store.expect("record capture retains decoded source");
            let (finished, next_start) = raw::capture(
                matcher,
                batch,
                at..frontier,
                true,
                Capture {
                    options,
                    state: &mut state,
                    store,
                    emit: &mut emit,
                    result: &mut result,
                },
            );
            if !finished {
                stopped = true;
                return PrefixAction::Stop;
            }
            if line_end == 0 {
                state.position.raw_start = offset + next_start;
            } else {
                state.position.lines += memchr::memchr_iter(b'\n', batch).count();
                state.position.line_start = offset + discard;
                if let Err(error) = state.release_capture(store) {
                    return PrefixAction::Error(error.into());
                }
            }
            return PrefixAction::Discard(discard);
        }
        let source = match decoded
            .text()
            .map_or_else(|| std::str::from_utf8(bytes), Ok)
        {
            Ok(source) => source,
            Err(error) if error.error_len().is_none() => {
                std::str::from_utf8(&bytes[..error.valid_up_to()]).expect("valid UTF-8 prefix")
            }
            Err(_) if raw_bytes && line_end == 0 => {
                return match matcher.standard_raw_byte_progress(bytes, at) {
                    Some(RawPrefixProgress::Match) => {
                        if state.position.tail_line == OpenLine::Unmatched {
                            result.matching_lines += 1;
                        }
                        if options.stop_after_first_match {
                            result.progress.enumeration = SearchEnumeration::Limited;
                            stopped = true;
                            PrefixAction::Stop
                        } else {
                            state.position.tail_line = OpenLine::Counted;
                            PrefixAction::SkipLine
                        }
                    }
                    Some(RawPrefixProgress::Advance {
                        discard,
                        next_start,
                        ..
                    }) => {
                        state.position.raw_start = offset + next_start;
                        PrefixAction::Discard(discard)
                    }
                    _ => PrefixAction::Keep,
                };
            }
            Err(_) if raw_bytes => {
                let stop = raw::summarize_bytes(
                    matcher,
                    &bytes[..line_end],
                    &mut state.position,
                    options,
                    &mut result,
                );
                if stop {
                    stopped = true;
                    return PrefixAction::Stop;
                }
                return PrefixAction::Discard(line_end);
            }
            Err(error) => {
                return PrefixAction::Error(InputSearchError::Encoding(error.to_string()));
            }
        };
        let lines = &source[..line_end];
        if let Some(end) = format.html_comment_free_prefix(source) {
            let irrelevant = &source[..end];
            if !search_decoded(
                matcher,
                InputBatch {
                    source: irrelevant,
                    view: None,
                    more: true,
                    presentation: None,
                },
                options,
                &mut state,
                store.as_deref(),
                &mut emit,
                &mut result,
            ) {
                stopped = true;
                return PrefixAction::Stop;
            }
            if let Err(error) = state.advance_capture(irrelevant.as_bytes(), store) {
                return PrefixAction::Error(error.into());
            }
            return PrefixAction::Discard(end);
        }
        if deferred.is_none()
            && stream_root_presentation
            && markdown_root
            && !presentation.is_open()
            && bytes.len() == workspace.decoder
        {
            deferred = link::DeferredLink::begin(source, offset, format, store.is_some());
        }
        if let Some(link) = deferred.as_mut() {
            if !link.is_closed() {
                match link.advance(source, offset) {
                    Ok(consumed) if consumed != 0 => return PrefixAction::Discard(consumed),
                    Ok(_) => {}
                    Err(error) => return PrefixAction::Error(error.into()),
                }
            }
            let Some(end) = link::closed_paragraph(source) else {
                return PrefixAction::Keep;
            };
            let link = deferred.take().expect("deferred link is present");
            let suffix = &source[..end];
            match link.finish(
                suffix,
                format,
                matcher,
                LinkCapture {
                    state: &mut state,
                    options,
                    store: store.as_deref(),
                    emit: &mut emit,
                    result: &mut result,
                    workspace: parser_space,
                    auto: auto_root,
                    cancelled,
                },
                true,
            ) {
                Ok(true) => {}
                Ok(false) => {
                    stopped = true;
                    return PrefixAction::Stop;
                }
                Err(error) => return PrefixAction::Error(error.into()),
            }
            state.position.bytes = offset;
            if let Err(error) = state.advance_capture(suffix.as_bytes(), store) {
                return PrefixAction::Error(error.into());
            }
            return PrefixAction::Discard(end);
        }
        let mut scanned = presentation;
        if let Some((mut consumed, mut view)) = scanned.prefix(source, format, markdown_root, true)
        {
            if auto_root && view.is_none() {
                view = Some(InputFormat::Raw.into());
                let hidden = &source[..consumed];
                if let Some(end) = hidden.rfind('\n') {
                    consumed = end + 1;
                } else {
                    let action = if let Some(store) = store.as_deref() {
                        raw::capture_hidden_prefix(
                            matcher,
                            hidden,
                            at,
                            Capture {
                                options,
                                state: &mut state,
                                store,
                                emit: &mut emit,
                                result: &mut result,
                            },
                        )
                    } else {
                        raw::summarize_hidden_prefix(
                            matcher,
                            hidden,
                            at,
                            options,
                            &mut state.position,
                            &mut result,
                        )
                    };
                    if let PrefixAction::Discard(end) = action {
                        presentation.prefix(&source[..end], format, markdown_root, true);
                        markdown_root = !presentation.is_open();
                    } else if matches!(action, PrefixAction::Stop) {
                        stopped = true;
                    }
                    return action;
                }
                presentation.prefix(&source[..consumed], format, markdown_root, true);
            } else {
                presentation = scanned;
            }
            let batch = &source[..consumed];
            markdown_root = !presentation.is_open();
            if !search_decoded(
                matcher,
                InputBatch {
                    source: batch,
                    view,
                    more: true,
                    presentation: None,
                },
                options,
                &mut state,
                store.as_deref(),
                &mut emit,
                &mut result,
            ) {
                stopped = true;
                return PrefixAction::Stop;
            }
            if let Err(error) = state.advance_capture(batch.as_bytes(), store) {
                return PrefixAction::Error(error.into());
            }
            return PrefixAction::Discard(consumed);
        }
        if presentation.is_open() {
            return PrefixAction::Keep;
        }
        if auto_root && (markdown_root || state.position.presentation_start.is_some()) {
            let start = state.position.presentation_start.unwrap_or(offset) - offset;
            let complete_line = state
                .position
                .presentation_start
                .is_some()
                .then(|| source.find('\n').map(|at| at + 1))
                .flatten();
            let window = if let Some(end) = complete_line {
                Some((end, start..end, &source[..end]))
            } else if line_end == 0 {
                let bounds = if matcher.is_advanced() {
                    matcher.advanced_raw_frontier(source, at)
                } else {
                    matcher.standard_raw_frontier(source.as_bytes(), at)
                };
                bounds.and_then(|bounds| {
                    let prefix = source.get(start..bounds.end)?;
                    let Some(len) = matcher.independent_presentation_inline_prefix(prefix, format)
                    else {
                        // Plain continuation needs only the raw cursor until markup resumes.
                        return (state.position.presentation_start.is_some()
                            && format.permits_identity_progress(source.get(start..)?))
                        .then_some((bounds.start, bounds.end..bounds.end, source));
                    };
                    let end = start + len;
                    let discard =
                        source.floor_char_boundary(end.saturating_sub(bounds.end - bounds.start));
                    (discard > 0).then_some((discard, start..end, source))
                })
            } else {
                None
            };
            if let Some((discard, presentation, source)) = window {
                let end = presentation.end;
                if !search_decoded(
                    matcher,
                    InputBatch {
                        source,
                        view: Some(format),
                        more: true,
                        presentation: Some(presentation),
                    },
                    options,
                    &mut state,
                    store.as_deref(),
                    &mut emit,
                    &mut result,
                ) {
                    stopped = true;
                    return PrefixAction::Stop;
                }
                markdown_root = complete_line.is_some();
                state.position.presentation_start = complete_line.is_none().then_some(offset + end);
                if let Err(error) = state.advance_capture(&source.as_bytes()[..discard], store) {
                    return PrefixAction::Error(error.into());
                }
                return PrefixAction::Discard(discard);
            }
            if state.position.presentation_start.is_some() {
                return PrefixAction::Keep;
            }
        }
        if options.capture_records
            && line_end == 0
            && (capture_advanced_raw || format.permits_identity_progress(source))
        {
            let boundary = if matcher.is_advanced() {
                matcher.advanced_raw_frontier(source, at)
            } else {
                matcher.standard_raw_frontier(source.as_bytes(), at)
            };
            if let Some(boundary) = boundary {
                let capture = Capture {
                    options,
                    state: &mut state,
                    store: store.expect("record capture retains decoded source"),
                    emit: &mut emit,
                    result: &mut result,
                };
                let starts = at..boundary.end;
                let (finished, next_start) = if matcher.is_advanced() {
                    raw::capture_advanced_prefix(
                        matcher,
                        source,
                        InputFormat::Raw.into(),
                        starts,
                        capture,
                    )
                } else {
                    raw::capture(matcher, source.as_bytes(), starts, true, capture)
                };
                if !finished {
                    stopped = true;
                    return PrefixAction::Stop;
                }
                state.position.raw_start = offset + next_start;
                return PrefixAction::Discard(boundary.start);
            }
        }
        let mut confirmed = false;
        if summary
            && line_end == 0
            && state.position.tail_line != OpenLine::Covered
            && !state.position.prefix_probe_deferred
            && let Some(progress) = matcher.raw_prefix_progress(
                source,
                at,
                format,
                state.position.tail_line == OpenLine::Counted,
                options.stop_after_first_match,
            )
        {
            match progress {
                RawPrefixProgress::Match => confirmed = true,
                RawPrefixProgress::NeedsLaterBoundary => {
                    state.position.prefix_probe_deferred = true;
                }
                RawPrefixProgress::Advance {
                    discard,
                    next_start,
                    matched,
                    verification,
                } => {
                    state.position.pending_verification =
                        state.position.pending_verification.max(verification);
                    if matched && options.stop_after_first_match {
                        confirmed = true;
                    } else {
                        if matched && state.position.tail_line == OpenLine::Unmatched {
                            result.matching_lines += 1;
                            state.position.tail_line = OpenLine::Counted;
                        }
                        state.position.raw_start = offset + next_start;
                        markdown_root = false;
                        return PrefixAction::Discard(discard);
                    }
                }
            }
        }
        let independent = if stream_raw && line_end > 0 {
            Some((line_end, format))
        } else if stream_presentation {
            matcher.independent_presentation_prefix(lines, format)
        } else {
            None
        };
        let independent = independent.or_else(|| {
            if !confirmed
                && stream_presentation
                && !auto_root
                && (markdown_root || inline_restart)
                && let Some(end) = matcher.independent_presentation_inline_prefix(source, format)
            {
                inline_restart = true;
                return Some((end, format));
            }
            inline_restart = false;
            if !confirmed && (summary || stream_presentation) && line_end == 0 && !raw_bytes {
                matcher
                    .independent_summary_boundary(
                        source,
                        format,
                        state.position.tail_line != OpenLine::Unmatched,
                        at,
                    )
                    .map(|end| (end, format))
            } else {
                None
            }
        });
        if let Some((consumed, search_view)) = independent {
            state.position.prefix_probe_deferred = false;
            markdown_root = stream_root_presentation && source[..consumed].ends_with('\n');
            if markdown_root {
                inline_restart = false;
            }
            if line_end == 0
                && state.position.tail_line == OpenLine::Counted
                && !matcher.is_advanced()
            {
                // All matches in this independent prefix stay on the line
                // whose count is already settled.
                return PrefixAction::Discard(consumed);
            }
            let batch = &source[..consumed];
            if !search_decoded(
                matcher,
                InputBatch {
                    source: batch,
                    view: Some(search_view),
                    more: true,
                    presentation: None,
                },
                options,
                &mut state,
                store.as_deref(),
                &mut emit,
                &mut result,
            ) {
                stopped = true;
                return PrefixAction::Stop;
            }
            if let Err(error) = state.advance_capture(batch.as_bytes(), store) {
                return PrefixAction::Error(error.into());
            }
            return PrefixAction::Discard(consumed);
        }
        if !confirmed && summary && line_end == 0 && !raw_bytes && options.stop_after_first_match {
            confirmed = matcher.confirmed_match_in_prefix(source, format, at);
        }
        if confirmed {
            if options.stop_after_first_match {
                result.progress.enumeration = SearchEnumeration::Limited;
                result.matching_lines = 1;
                stopped = true;
                return PrefixAction::Stop;
            }
            result.matching_lines += 1;
            state.position.tail_line = OpenLine::Counted;
            return PrefixAction::SkipLine;
        }
        if stream_root_presentation
            && !reference_definitions_absent
            && bytes.len() == workspace.decoder
            && matcher
                .independent_presentation_prefix(lines, format.without_reference_definitions())
                .is_some()
        {
            return PrefixAction::CheckReferenceDefinitions;
        }
        let Some(comment_prefix) = prefix else {
            return PrefixAction::Keep;
        };
        let diagnostics = SearchDiagnostics::default();
        let (finished, status) =
            matcher.visit_spans(lines, comment_prefix, &diagnostics, |_| false);
        if !finished {
            result.progress.observe_verification(status, &diagnostics);
            result.progress.enumeration = SearchEnumeration::Limited;
            result.matching_lines = 1;
            stopped = true;
            PrefixAction::Stop
        } else {
            PrefixAction::Keep
        }
    };
    let decoder::Tail {
        bytes,
        binary_offset,
        offset,
        reference_definitions_absent,
    } = decoder::search(
        options.encoding,
        reader,
        decoder::Window {
            limit: workspace.decoder,
            incremental: stream_raw || stream_presentation,
            intra_line: summary || stream_presentation || capture_raw || capture_advanced_raw,
            probe_bytes: super::source::SOURCE_CHUNK_BYTES,
            markdown_replay: stream_root_presentation,
            cancelled,
        },
        store.as_mut(),
        &mut probe,
    )?;
    if stopped {
        state.check_record_workspace()?;
        return Ok(result);
    }
    let format = if reference_definitions_absent {
        format.without_reference_definitions()
    } else {
        format
    };
    state.position.bytes = offset;
    result.binary_byte_offset = binary_offset;
    if binary_offset.is_some() {
        result.progress.enumeration = SearchEnumeration::Stopped;
        if bytes.is_empty() {
            state.pending = None;
            state.position.line_start = offset;
            if state.position.tail_line == OpenLine::Counted {
                result.matching_lines -= 1;
            }
            state.position.pending_verification = Default::default();
        }
    }
    if capture_raw {
        raw::capture(
            matcher,
            &bytes,
            state.position.raw_start.saturating_sub(offset)..bytes.len(),
            false,
            Capture {
                options,
                state: &mut state,
                store: store
                    .as_ref()
                    .expect("record capture retains decoded source"),
                emit: &mut emit,
                result: &mut result,
            },
        );
        state.check_record_workspace()?;
        return Ok(result);
    }
    let mut source = match std::str::from_utf8(&bytes) {
        Ok(source) => source,
        Err(_) if raw_bytes => {
            raw::summarize_bytes(matcher, &bytes, &mut state.position, options, &mut result);
            return Ok(result);
        }
        Err(error) => return Err(InputSearchError::Encoding(error.to_string())),
    };
    if let Some(mut link) = deferred {
        if binary_offset.is_some() && source.is_empty() {
            state.check_record_workspace()?;
            return Ok(result);
        }
        if !link.is_closed() {
            let consumed = link.advance(source, offset)?;
            source = &source[consumed..];
        }
        link.finish(
            source,
            format,
            matcher,
            LinkCapture {
                state: &mut state,
                options,
                store: store.as_ref(),
                emit: &mut emit,
                result: &mut result,
                workspace: parser_space,
                auto: auto_root,
                cancelled,
            },
            false,
        )?;
        state.check_record_workspace()?;
        return Ok(result);
    }
    while let Some((consumed, view)) = presentation.prefix(source, format, markdown_root, false) {
        let (region, remaining) = source.split_at(consumed);
        if !search_decoded(
            matcher,
            InputBatch {
                source: region,
                view: view.or_else(|| auto_root.then_some(InputFormat::Raw.into())),
                more: !remaining.is_empty(),
                presentation: None,
            },
            options,
            &mut state,
            store.as_ref(),
            &mut emit,
            &mut result,
        ) || remaining.is_empty()
        {
            state.check_record_workspace()?;
            return Ok(result);
        }
        state.advance_capture(region.as_bytes(), store.as_mut())?;
        state.position.bytes += consumed;
        markdown_root = !presentation.is_open();
        source = remaining;
    }
    let window = state
        .position
        .presentation_start
        .map(|start| (start.saturating_sub(offset).min(source.len()))..source.len());
    search_decoded(
        matcher,
        InputBatch {
            source,
            view: Some(format),
            more: false,
            presentation: window,
        },
        options,
        &mut state,
        store.as_ref(),
        &mut emit,
        &mut result,
    );
    state.check_record_workspace()?;
    Ok(result)
}

#[derive(Default)]
struct BatchState {
    position: BatchPosition,
    context: ContextBuffer,
    pending: Option<Pending>,
    output_required: Option<usize>,
    context_error: Option<io::Error>,
}

struct LinkCapture<'a> {
    state: &'a mut BatchState,
    options: InputOptions,
    store: Option<&'a SourceStore>,
    emit: &'a mut dyn FnMut(SearchRecord) -> bool,
    result: &'a mut FileSearchResult,
    workspace: usize,
    auto: bool,
    cancelled: Option<&'a AtomicBool>,
}

impl BatchState {
    fn check_record_workspace(&mut self) -> Result<(), InputSearchError> {
        if let Some(error) = self.context_error.take() {
            return Err(error.into());
        }
        if let Some(required) = self.output_required {
            return Err(std::io::Error::other(format!(
                "one result requires {required} bytes before output conversion, exceeding the {MATCH_BATCH_BYTES}-byte worker record workspace"
            )).into());
        }
        Ok(())
    }
    fn advance_capture(
        &mut self,
        batch: &[u8],
        store: Option<&mut SourceStore>,
    ) -> std::io::Result<()> {
        if let Some(store) = store {
            self.position.lines += memchr::memchr_iter(b'\n', batch).count();
            if let Some(end) = memchr::memrchr(b'\n', batch) {
                self.position.line_start = self.position.bytes + end + 1;
                self.release_capture(store)?;
            }
        }
        Ok(())
    }

    fn release_capture(&self, store: &mut SourceStore) -> io::Result<()> {
        let position = self.position.line_start;
        let pending = self.pending.as_ref().map_or(position, |p| p.bytes.start);
        let context = self
            .context
            .before
            .as_ref()
            .map_or(position, |p| p.bytes.start);
        store.release_before(position.min(pending).min(context))
    }
}

#[derive(Clone, Copy, Default)]
struct RootPresentation {
    html: RootHtmlComment,
    fence: Option<RootCodeFence>,
}

impl RootPresentation {
    fn is_open(&self) -> bool {
        self.html.is_open() || self.fence.is_some()
    }

    fn prefix(
        &mut self,
        source: &str,
        view: InputView,
        at_root: bool,
        more: bool,
    ) -> Option<(usize, Option<InputView>)> {
        if let Some(fence) = self.fence {
            let (body, close) = fence.body_prefix(source, more);
            if body != 0 {
                return Some((body, Some(view.fenced_code(fence))));
            }
            let end = close?;
            self.fence = None;
            return Some((end, None));
        }
        if let Some(end) = self.html.hidden_prefix(source, at_root, more) {
            return Some((end, None));
        }
        if at_root {
            let (end, fence) = RootCodeFence::opening_prefix(source, more)?;
            self.fence = Some(fence);
            return Some((end, None));
        }
        None
    }
}

#[derive(Clone, Copy, Default)]
enum RootHtmlComment {
    #[default]
    Outside,
    Body,
    ClosingLine,
}

impl RootHtmlComment {
    fn is_open(&self) -> bool {
        !matches!(self, Self::Outside)
    }

    fn hidden_prefix(&mut self, source: &str, at_root: bool, more: bool) -> Option<usize> {
        let scan_from = if matches!(self, Self::Outside) {
            if !at_root {
                return None;
            }
            let opener = source.trim_start_matches([' ', '\t', '\r', '\n']);
            let start = source.len() - opener.len();
            let indent = source[..start].rsplit('\n').next().unwrap_or_default();
            if indent.len() > 3 || indent.contains(['\t', '\r']) || !opener.starts_with("<!--") {
                return None;
            }
            *self = Self::Body;
            start
        } else {
            0
        };
        let after_close = if matches!(self, Self::ClosingLine) {
            Some(0)
        } else {
            source[scan_from..].find("-->").map(|at| scan_from + at + 3)
        };
        if let Some(at) = after_close {
            if let Some(end) = source[at..].find('\n') {
                *self = Self::Outside;
                return Some(at + end + 1);
            }
            *self = Self::ClosingLine;
            return Some(source.len());
        }
        if more {
            // A partial end marker can straddle decoded input chunks.
            let suffix = source
                .as_bytes()
                .iter()
                .rev()
                .take(2)
                .take_while(|&&byte| byte == b'-')
                .count();
            Some(source.len() - suffix)
        } else {
            Some(source.len())
        }
    }
}

#[derive(Clone, Copy, Default)]
struct BatchPosition {
    bytes: usize,
    lines: usize,
    line_start: usize,
    tail_line: OpenLine,
    raw_start: usize,
    presentation_start: Option<usize>,
    prefix_probe_deferred: bool,
    pending_verification: kfind_matcher::SearchStatus,
}

#[derive(Default)]
struct ContextBuffer {
    before: Option<ContextRange>,
    next_line: usize,
    last_match_end: Option<usize>,
}

struct ContextRange {
    lines: Range<usize>,
    bytes: Range<usize>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum OpenLine {
    #[default]
    Unmatched,
    Covered,
    Counted,
}

struct InputBatch<'source> {
    source: &'source str,
    view: Option<InputView>,
    more: bool,
    presentation: Option<Range<usize>>,
}

fn search_decoded(
    matcher: &SearchProgram,
    batch: InputBatch<'_>,
    options: InputOptions,
    state: &mut BatchState,
    store: Option<&SourceStore>,
    emit: &mut dyn FnMut(SearchRecord) -> bool,
    result: &mut FileSearchResult,
) -> bool {
    let InputBatch {
        source,
        view,
        more,
        presentation,
    } = batch;
    let position = &mut state.position;
    let format = view.map(|view| {
        view.at(position.bytes)
            .with_raw_match_start(position.raw_start)
    });
    let group_adjacent = !matcher.is_advanced()
        && matcher.standard().line_terminator() != Some(LineTerminator::byte(b'\n'))
        && view
            .is_some_and(|view| view.uses_raw_source(matcher.standard().plan().explicit_literal));
    let diagnostics = if presentation.is_none() && position.raw_start > position.bytes {
        SearchDiagnostics::with_verification_starts(position.raw_start..usize::MAX)
    } else {
        SearchDiagnostics::default()
    };
    if !options.capture_records {
        let mut matched_line_end = if position.tail_line != OpenLine::Unmatched {
            source.find('\n').map_or(source.len(), |offset| offset + 1)
        } else {
            0
        };
        let tail_start = source.rfind('\n').map_or(0, |offset| offset + 1);
        let mut tail_counted = tail_start == 0 && position.tail_line == OpenLine::Counted;
        let mut observe = |span: Range<usize>| {
            if presentation.is_none() && span.start < position.raw_start {
                return true;
            }
            let start = span.start - position.bytes;
            if start >= matched_line_end
                && (!group_adjacent || matched_line_end == 0 || start > matched_line_end)
            {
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
        let (finished, status) = if let Some(format) = format {
            if let Some(window) = presentation.clone() {
                let (finished, status, next) =
                    matcher.visit_auto_window(source, format, window, &diagnostics, None, |hit| {
                        observe(hit.routed.matched.span)
                    });
                position.raw_start = next;
                (finished, status)
            } else if position.raw_start > position.bytes
                && format.uses_raw_source(matcher.standard().plan().explicit_literal)
                && !matcher.is_advanced()
            {
                let finished = matcher.visit_standard_raw_spans_from(
                    source.as_bytes(),
                    position.raw_start - position.bytes,
                    &diagnostics,
                    |span| observe(position.bytes + span.start..position.bytes + span.end),
                );
                (finished, matcher.initial_status())
            } else {
                matcher.visit_spans(source, format, &diagnostics, observe)
            }
        } else {
            (true, SearchStatus::Complete)
        };
        position.tail_line =
            if source.is_empty() || source.ends_with('\n') || matched_line_end != source.len() {
                OpenLine::Unmatched
            } else if tail_counted {
                OpenLine::Counted
            } else {
                OpenLine::Covered
            };
        let status = if !more || source.contains('\n') {
            status.max(std::mem::take(&mut position.pending_verification))
        } else {
            status
        };
        result.progress.observe_verification(status, &diagnostics);
        if !finished {
            result.progress.enumeration = SearchEnumeration::Limited;
        }
        return finished;
    }
    let mut next_raw = None;
    let finished = Capture {
        options,
        state,
        store: store.expect("record capture retains decoded source"),
        emit,
        result,
    }
    .matches_grouped(
        source.as_bytes(),
        more,
        group_adjacent,
        &diagnostics,
        |records| {
            let emit = |matched| records.push(matched);
            let Some(format) = format else {
                return (true, SearchStatus::Complete);
            };
            if let Some(window) = presentation {
                let (finished, status, next) = matcher.visit_auto_window(
                    source,
                    format,
                    window,
                    &diagnostics,
                    Some(options.capture_details),
                    emit,
                );
                next_raw = Some(next);
                (finished, status)
            } else if options.capture_details {
                matcher.visit_source_matches(source, format, &diagnostics, true, emit)
            } else {
                matcher.visit_matches(source, format, &diagnostics, emit)
            }
        },
    );
    if let Some(next) = next_raw {
        state.position.raw_start = next;
    }
    finished
}

struct Capture<'a> {
    options: InputOptions,
    state: &'a mut BatchState,
    store: &'a SourceStore,
    emit: &'a mut dyn FnMut(SearchRecord) -> bool,
    result: &'a mut FileSearchResult,
}

impl Capture<'_> {
    fn matches(
        self,
        source: &[u8],
        more: bool,
        diagnostics: &SearchDiagnostics,
        visit: impl FnOnce(&mut Records<'_>) -> (bool, kfind_matcher::SearchStatus),
    ) -> bool {
        self.matches_grouped(source, more, false, diagnostics, visit)
    }

    fn matches_grouped(
        self,
        source: &[u8],
        more: bool,
        group_adjacent: bool,
        diagnostics: &SearchDiagnostics,
        visit: impl FnOnce(&mut Records<'_>) -> (bool, kfind_matcher::SearchStatus),
    ) -> bool {
        let mut starts = LineCheckpoints::default();
        let mut offset = 0;
        for line in source.split_inclusive(|&byte| byte == b'\n') {
            starts.push(offset);
            offset += line.len();
        }
        if source.is_empty() && self.state.position.line_start < self.state.position.bytes {
            starts.push(0);
        }
        let starts = LineOffsets::new(source, starts);
        let open_line = more && !source.ends_with(b"\n");
        let closed_lines = starts.len().saturating_sub(usize::from(open_line));
        self.matches_indexed(
            (starts, closed_lines),
            more,
            group_adjacent,
            diagnostics,
            visit,
        )
    }

    fn matches_indexed(
        self,
        (starts, closed_lines): (LineOffsets<'_>, usize),
        more: bool,
        group_adjacent: bool,
        diagnostics: &SearchDiagnostics,
        visit: impl FnOnce(&mut Records<'_>) -> (bool, SearchStatus),
    ) -> bool {
        let Self {
            options,
            state,
            store,
            emit,
            result,
        } = self;
        let position = &state.position;
        let mut records = Records {
            store,
            starts,
            closed_lines,
            options,
            position: *position,
            emit,
            pending: &mut state.pending,
            first_match_limit: false,
            context: &mut state.context,
            result,
            group_adjacent,
            output_required: &mut state.output_required,
            context_error: &mut state.context_error,
        };
        let (finished, status) = visit(&mut records);
        let finished = finished && records.finish(more);
        if !finished {
            records.result.progress.enumeration = if records.first_match_limit {
                SearchEnumeration::Limited
            } else {
                SearchEnumeration::Stopped
            };
        }
        let status = if !more || closed_lines > 0 {
            status.max(std::mem::take(&mut state.position.pending_verification))
        } else {
            state.position.pending_verification = state.position.pending_verification.max(status);
            SearchStatus::Complete
        };
        records
            .result
            .progress
            .observe_verification(status, diagnostics);
        if finished
            && more
            && options.stop_after_first_match
            && records.context.last_match_end.is_some_and(|end| {
                end.saturating_add(options.after_context) <= records.context.next_line
            })
        {
            records.result.progress.enumeration = SearchEnumeration::Limited;
            return false;
        }
        finished
    }
}

enum PrefixAction {
    Error(InputSearchError),
    Stop,
    Discard(usize),
    SkipLine,
    CheckReferenceDefinitions,
    Keep,
}

struct Pending {
    /// Absolute physical line indices and decoded bytes for the output group.
    lines: Range<usize>,
    bytes: Range<usize>,
    matches: Vec<ProjectedMatch>,
    total: usize,
    retained: usize,
}

const MATCH_BATCH_BYTES: usize = 256 * 1024;

struct Records<'a> {
    store: &'a SourceStore,
    starts: LineOffsets<'a>,
    closed_lines: usize,
    options: InputOptions,
    emit: &'a mut dyn FnMut(SearchRecord) -> bool,
    pending: &'a mut Option<Pending>,
    first_match_limit: bool,
    context: &'a mut ContextBuffer,
    result: &'a mut FileSearchResult,
    position: BatchPosition,
    group_adjacent: bool,
    output_required: &'a mut Option<usize>,
    context_error: &'a mut Option<io::Error>,
}

impl Records<'_> {
    fn push(&mut self, matched: ProjectedMatch) -> bool {
        self.extend_pending_source();
        let span = &matched.routed.matched.span;
        let first = self.starts.line_at(span.start - self.position.bytes);
        let end = self.starts.line_at(span.end - self.position.bytes - 1) + 1;
        let first_line = self.position.lines + first;
        let end_line = self.position.lines + end;
        let first_byte = self.line_start(first);
        let end_byte = self.position.bytes + self.starts.offset(end);
        if self.pending.as_ref().is_some_and(|pending| {
            self.options.stop_after_first_match && first_line >= pending.lines.end
                || pending.lines.end < first_line
                || !self.group_adjacent && pending.lines.end == first_line
        }) && !self.flush()
        {
            return false;
        }
        if self.options.stop_after_first_match && self.result.has_match() {
            self.first_match_limit = self.after_context(self.position.lines + self.closed_lines);
            return false;
        }
        // A growing batch can retain spare capacity for one slot per live entry.
        let bytes = projected_bytes(&matched).saturating_add(size_of::<ProjectedMatch>());
        if bytes > MATCH_BATCH_BYTES {
            *self.output_required = Some(bytes);
            return false;
        }
        if self.pending.as_ref().is_some_and(|pending| {
            !pending.matches.is_empty() && pending.retained + bytes > MATCH_BATCH_BYTES
        }) && !self.send_match_batch()
        {
            return false;
        }
        let pending = self.pending.get_or_insert_with(|| Pending {
            lines: first_line..end_line,
            bytes: first_byte..end_byte,
            matches: Vec::new(),
            total: 0,
            retained: 0,
        });
        pending.lines.end = pending.lines.end.max(end_line);
        pending.bytes.end = pending.bytes.end.max(end_byte);
        pending.matches.push(matched);
        pending.total += 1;
        pending.retained += bytes;
        pending.retained < MATCH_BATCH_BYTES || self.send_match_batch()
    }

    fn send_match_batch(&mut self) -> bool {
        let pending = self
            .pending
            .as_mut()
            .expect("match batch requires an open line");
        let lines = pending.lines.clone();
        let bytes = pending.bytes.clone();
        let matches = std::mem::take(&mut pending.matches);
        pending.retained = 0;
        let batch = self.match_line(lines.start, bytes, matches);
        (self.emit)(SearchRecord::MatchBatch(batch))
    }

    fn flush(&mut self) -> bool {
        let Some(pending) = self.pending.take() else {
            return true;
        };
        self.result.matching_lines += 1;
        if self.options.stop_after_first_match {
            self.result.progress.enumeration = SearchEnumeration::Limited;
        }
        let first_line = pending.lines.start;
        if !self.after_context(first_line) {
            return false;
        }
        let before = first_line
            .saturating_sub(self.options.before_context)
            .max(self.context.next_line);
        if self.context.last_match_end.is_some()
            && self.context.next_line < before
            && (self.options.before_context != 0 || self.options.after_context != 0)
            && !(self.emit)(SearchRecord::ContextBreak)
        {
            return false;
        }
        if !self.before_context(before, first_line) {
            return false;
        }
        let record = self.match_line(first_line, pending.bytes, pending.matches);
        if let Some(total) = &mut self.result.matched_spans {
            *total += pending.total as u64;
        }
        self.context.next_line = pending.lines.end;
        self.context.last_match_end = Some(self.context.next_line);
        (self.emit)(SearchRecord::Line(record))
    }

    fn match_line(
        &mut self,
        line: usize,
        bytes: Range<usize>,
        matches: Vec<ProjectedMatch>,
    ) -> SearchLine {
        let mut record = self.record(line, bytes, SearchLineKind::Match);
        let start = record.absolute_byte_offset as usize;
        for mut matched in matches {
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
            if !self.group_adjacent || !matched.routed.query_atom_indices.is_empty() {
                record
                    .query_atom_indices
                    .push(matched.routed.query_atom_indices);
                record.atom_fragments.push(matched.atoms);
            }
        }
        record
    }

    fn after_context(&mut self, until: usize) -> bool {
        let Some(end) = self.context.last_match_end else {
            return true;
        };
        let end = end.saturating_add(self.options.after_context).min(until);
        let start = self.context.next_line.max(self.position.lines);
        if start >= end {
            return true;
        }
        if !self.context_lines(start..end, SearchLineKind::AfterContext) {
            return false;
        }
        self.context.next_line = end;
        true
    }

    fn before_context(&mut self, start: usize, end: usize) -> bool {
        if let Some(history) = self.context.before.take()
            && history.lines.end > start
        {
            let mut byte = history.bytes.start;
            let mut line = history.lines.start;
            let outcome = self.store.line_endings(history.bytes, |boundary| {
                let emit = if start <= line && line < end {
                    let record = self.record(line, byte..boundary, SearchLineKind::BeforeContext);
                    (self.emit)(SearchRecord::Line(record))
                } else {
                    line < end
                };
                byte = boundary;
                line += 1;
                emit
            });
            match outcome {
                Ok(true) => {}
                Ok(false) => return false,
                Err(error) => {
                    *self.context_error = Some(error);
                    return false;
                }
            }
        }
        self.context_lines(
            start.max(self.position.lines)..end,
            SearchLineKind::BeforeContext,
        )
    }

    fn finish(&mut self, more: bool) -> bool {
        let end = self.position.lines + self.closed_lines;
        self.extend_pending_source();
        if let Some(pending) = self.pending.as_mut() {
            if !more || pending.lines.end < end || !self.group_adjacent && pending.lines.end == end
            {
                if !self.flush() {
                    return false;
                }
            } else if !pending.matches.is_empty() && !self.send_match_batch() {
                return false;
            }
        }
        let available_context = self
            .pending
            .as_ref()
            .map_or(end, |pending| pending.lines.start);
        if !self.after_context(available_context) {
            return false;
        }
        if !more {
            return true;
        }
        let keep_from = available_context
            .saturating_sub(self.options.before_context)
            .max(self.context.next_line);
        let mut earlier = self
            .context
            .before
            .take()
            .filter(|history| keep_from < history.lines.end);
        if let Some(history) = earlier.as_mut()
            && history.lines.start < keep_from
        {
            let mut line = history.lines.start;
            let outcome = self.store.line_endings(history.bytes.clone(), |boundary| {
                line += 1;
                history.bytes.start = boundary;
                line < keep_from
            });
            if let Err(error) = outcome {
                *self.context_error = Some(error);
                return false;
            }
            history.lines.start = keep_from;
        }
        let first = keep_from.max(self.position.lines);
        if first < available_context {
            let start = self.line_start(first - self.position.lines);
            let end =
                self.position.bytes + self.starts.offset(available_context - self.position.lines);
            if let Some(history) = earlier.as_mut() {
                debug_assert_eq!(history.lines.end, first);
                debug_assert_eq!(history.bytes.end, start);
                history.lines.end = available_context;
                history.bytes.end = end;
            } else {
                earlier = Some(ContextRange {
                    lines: first..available_context,
                    bytes: start..end,
                });
            }
        }
        self.context.before = earlier;
        true
    }

    fn extend_pending_source(&mut self) {
        if let Some(pending) = &mut self.pending
            && let Some(line) = pending.lines.end.checked_sub(self.position.lines)
            && (1..=self.starts.len()).contains(&line)
        {
            pending.bytes.end = self.position.bytes + self.starts.offset(line);
        }
    }

    fn context_lines(&mut self, lines: Range<usize>, kind: SearchLineKind) -> bool {
        let first = self.position.lines;
        lines.map(|line| line - first).all(|line| {
            let record = self.line(line..line + 1, kind);
            (self.emit)(SearchRecord::Line(record))
        })
    }

    fn line(&mut self, lines: Range<usize>, kind: SearchLineKind) -> SearchLine {
        let start = self.line_start(lines.start);
        let end = self.position.bytes + self.starts.offset(lines.end);
        self.record(self.position.lines + lines.start, start..end, kind)
    }

    fn record(&self, line: usize, bytes: Range<usize>, kind: SearchLineKind) -> SearchLine {
        SearchLine {
            kind,
            line_number: Some(line as u64 + 1),
            absolute_byte_offset: bytes.start as u64,
            source: self.store.range(bytes),
            matches: Vec::new(),
            query_atom_indices: Vec::new(),
            atom_fragments: Vec::new(),
            evidence: Vec::new(),
        }
    }

    fn line_start(&mut self, line: usize) -> usize {
        if line == 0 {
            self.position.line_start
        } else {
            self.position.bytes + self.starts.offset(line)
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
