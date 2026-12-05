use std::io;

use super::lines::LineOffsets;
use super::{Capture, InputOptions, SourceStore};
use crate::input::source::SOURCE_CHUNK_BYTES;
use kfind_matcher::SearchDiagnostics;
use kfind_matcher::structured::{InputView, SearchEnumeration, SearchProgram};

/// A rooted inline link whose destination is larger than the decoded window.
/// The original bytes belong to the capture store or a private spill for count.
pub(super) struct DeferredLink {
    origin: usize,
    placeholder: usize,
    first_body: usize,
    suffix: Option<usize>,
    frontier: usize,
    valid: bool,
    destination: Destination,
    spill: Option<SourceStore>,
}

struct Destination {
    angled: bool,
    escaped: bool,
    parens: usize,
}

impl DeferredLink {
    pub(super) fn begin(
        source: &str,
        origin: usize,
        view: InputView,
        capture: bool,
    ) -> Option<Self> {
        // The label and any opening indentation must fit in a small parser region.
        // The destination itself is consumed without buffering its lexical contents.
        let head = &source[..source.floor_char_boundary(source.len().min(8 * 1024))];
        let label = head.trim_start_matches(' ');
        let indent = head.len() - label.len();
        if indent > 3 {
            return None;
        }
        let open = if label.starts_with("![") {
            2
        } else if label.starts_with('[') {
            1
        } else {
            return None;
        };
        let mut depth = 1;
        let mut escaped = false;
        for (index, byte) in label.bytes().enumerate().skip(open) {
            if escaped && byte.is_ascii_punctuation() {
                escaped = false;
                continue;
            }
            escaped = byte == b'\\';
            match byte {
                b'\r' | b'\n' => return None,
                b'[' => depth += 1,
                b']' => depth -= 1,
                _ => {}
            }
            if depth != 0 {
                continue;
            }
            let after = indent + index + 1;
            let body = source.get(after..)?.strip_prefix('(')?;
            let angled = body.starts_with('<');
            if body.is_empty() || !angled && (body.as_bytes()[0] <= b' ' || body.starts_with(')')) {
                return None;
            }
            let placeholder = after + 1 + usize::from(angled);
            let mut packed = String::from(&source[..placeholder]);
            packed.push_str(if angled { "x>)" } else { "x)" });
            if !view.accepts_inline_destination(&packed, placeholder) {
                return None;
            }
            return Some(Self {
                origin,
                placeholder,
                first_body: placeholder,
                suffix: None,
                frontier: origin,
                valid: true,
                destination: Destination {
                    angled,
                    escaped: false,
                    parens: 0,
                },
                spill: (!capture).then(SourceStore::default),
            });
        }
        None
    }

    pub(super) fn is_closed(&self) -> bool {
        self.suffix.is_some()
    }

    pub(super) fn advance(&mut self, source: &str, offset: usize) -> io::Result<usize> {
        let start = std::mem::take(&mut self.first_body);
        let mut consumed = source.len();
        for (index, byte) in source.bytes().enumerate().skip(start) {
            if self.destination.escaped && byte.is_ascii_punctuation() {
                self.destination.escaped = false;
                continue;
            }
            self.destination.escaped = byte == b'\\';
            match byte {
                b'>' if self.destination.angled => {
                    consumed = index;
                    break;
                }
                b'\r' | b'\n' | b'<' if self.destination.angled => {
                    self.valid = false;
                    consumed = index;
                    break;
                }
                0..=b' ' | b')' if !self.destination.angled && self.destination.parens == 0 => {
                    consumed = index;
                    break;
                }
                0..=b' ' if !self.destination.angled => {
                    self.valid = false;
                    consumed = index;
                    break;
                }
                // Keep the same nesting envelope as the inline link parser.
                b'(' if !self.destination.angled && self.destination.parens > 32 => {
                    self.valid = false;
                    consumed = index;
                    break;
                }
                b'(' if !self.destination.angled => self.destination.parens += 1,
                b')' if !self.destination.angled => self.destination.parens -= 1,
                _ => {}
            }
        }
        if consumed < source.len() {
            self.suffix = Some(offset + consumed);
        }
        self.frontier = offset + consumed;
        if let Some(store) = self.spill.as_mut() {
            store.append(&source.as_bytes()[..consumed])?;
        }
        Ok(consumed)
    }

    pub(super) fn finish(
        mut self,
        suffix: &str,
        view: InputView,
        matcher: &SearchProgram,
        capture: super::LinkCapture<'_>,
        more: bool,
    ) -> io::Result<bool> {
        let super::LinkCapture {
            state,
            options,
            store,
            emit,
            result,
            workspace,
            auto,
            cancelled,
        } = capture;
        crate::input::check_cancelled(cancelled)?;
        let offset = self.suffix.unwrap_or(self.frontier);
        let capacity = (workspace / 4).min(SOURCE_CHUNK_BYTES);
        let compact_len = self.placeholder + 1 + suffix.len();
        if compact_len > capacity {
            return Err(incomplete());
        }
        let view = view.with_parser_workspace(workspace - capacity * 2);
        if auto && let Some(spill) = self.spill.as_mut() {
            spill.append(suffix.as_bytes())?;
        }
        let (source, first) = if let Some(store) = self.spill.as_ref() {
            (store, 0)
        } else {
            (
                store.expect("external record retains decoded source"),
                self.origin,
            )
        };
        let prefix = source.range(first..first + self.placeholder);
        let prefix_bytes = prefix.read(0..self.placeholder)?;
        let mut packed = String::from_utf8(prefix_bytes.into_owned()).map_err(io::Error::other)?;
        packed
            .try_reserve_exact(compact_len - packed.len())
            .map_err(io::Error::other)?;
        packed.push('x');
        let cut = packed.len();
        let removed = (offset - self.origin)
            .checked_sub(cut)
            .ok_or_else(incomplete)?;
        packed.push_str(suffix);
        let diagnostics = SearchDiagnostics::default();
        let accepted = self.valid
            && self.suffix.is_some()
            && view.accepts_inline_destination(&packed, self.placeholder);
        result.progress.presentation_limited |= !accepted;
        let view = view.at(self.origin).with_source_gap(cut, removed);
        let physical_len = offset + suffix.len() - self.origin;
        let original = auto.then(|| source.range(first..first + physical_len));
        let mut replay = |range| {
            crate::input::check_cancelled(cancelled)?;
            let original = original.as_ref().expect("Auto retains original bytes");
            Ok(original.read(range)?.into_owned())
        };
        state.position.bytes = self.origin;
        let mut lines = LineOffsets::around_gap(packed.as_bytes(), cut, removed);
        if let Some(store) = store {
            let mut read_error = None;
            let finished = Capture {
                state,
                options,
                store,
                emit,
                result,
            }
            .matches_indexed(
                {
                    let closed = lines.len();
                    (lines, closed)
                },
                more,
                false,
                &diagnostics,
                |records| {
                    if auto {
                        match matcher.visit_auto_replay(
                            (accepted.then_some(packed.as_str()), view),
                            (physical_len, capacity, &mut replay),
                            &diagnostics,
                            Some(options.capture_details),
                            |hit| records.push(hit),
                        ) {
                            Ok(outcome) => outcome,
                            Err(error) => {
                                read_error = Some(error);
                                (false, matcher.initial_status())
                            }
                        }
                    } else if !accepted {
                        (true, matcher.initial_status())
                    } else if options.capture_details {
                        matcher.visit_source_matches(&packed, view, &diagnostics, true, |hit| {
                            records.push(hit)
                        })
                    } else {
                        matcher.visit_matches(&packed, view, &diagnostics, |hit| records.push(hit))
                    }
                },
            );
            if let Some(error) = read_error {
                return Err(error);
            }
            return Ok(finished);
        }
        let InputOptions {
            stop_after_first_match,
            ..
        } = options;
        let mut end = 0;
        let mut found = |span: std::ops::Range<usize>| {
            if lines.line_at(span.start - self.origin) >= end {
                result.matching_lines += 1;
            }
            end = end.max(lines.line_at(span.end - self.origin - 1) + 1);
            !stop_after_first_match
        };
        let (finished, status) = if auto {
            matcher.visit_auto_replay(
                (accepted.then_some(packed.as_str()), view),
                (physical_len, capacity, &mut replay),
                &diagnostics,
                None,
                |hit| found(hit.routed.matched.span),
            )?
        } else if accepted {
            matcher.visit_spans(&packed, view, &diagnostics, found)
        } else {
            (true, matcher.initial_status())
        };
        result.progress.observe_verification(status, &diagnostics);
        if !finished {
            result.progress.enumeration = SearchEnumeration::Limited;
        }
        Ok(finished)
    }
}

pub(super) fn closed_paragraph(suffix: &str) -> Option<usize> {
    // An immediately adjacent blank line settles a root link paragraph.
    let first = suffix.find('\n')? + 1;
    let end = first + suffix[first..].find('\n')? + 1;
    suffix[first..end]
        .trim_matches([' ', '\t', '\r', '\n'])
        .is_empty()
        .then_some(end)
}

fn incomplete() -> io::Error {
    io::Error::other("a deferred Markdown link could not be resolved within the search workspace")
}
