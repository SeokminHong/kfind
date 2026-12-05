use std::cell::{Cell, OnceCell};
use std::io::{self, Read};
use std::ops::Range;
use std::sync::atomic::AtomicBool;

use memchr::{memchr, memmem, memrchr};

use super::{InputSearchError, PrefixAction, SourceStore};
use crate::input::encoding::DecodedReader;
use crate::input::source::SOURCE_CHUNK_BYTES;
use crate::input::{InputEncoding, RecordSource, check_cancelled};

pub(super) struct Tail {
    pub bytes: Vec<u8>,
    pub binary_offset: Option<u64>,
    pub offset: usize,
    pub reference_definitions_absent: bool,
}

pub(super) struct Window<'a> {
    pub(super) limit: usize,
    pub(super) incremental: bool,
    pub(super) intra_line: bool,
    pub(super) probe_bytes: usize,
    pub(super) markdown_replay: bool,
    pub(super) cancelled: Option<&'a AtomicBool>,
}

pub(super) struct Prefix<'a> {
    pending: &'a [u8],
    range: Range<usize>,
    validated: &'a OnceCell<Option<&'a str>>,
}

impl Prefix<'_> {
    pub(super) fn bytes(&self) -> &[u8] {
        &self.pending[self.range.clone()]
    }

    pub(super) fn text(&self) -> Option<&str> {
        let text = self
            .validated
            .get_or_init(|| match simdutf8::compat::from_utf8(self.pending) {
                Ok(text) => Some(text),
                Err(error) if error.error_len().is_none() => {
                    simdutf8::compat::from_utf8(&self.pending[..error.valid_up_to()]).ok()
                }
                Err(_) => None,
            })
            .as_ref()?;
        text.get(self.range.start..self.range.end.min(text.len()))
    }
}

pub(super) fn search(
    encoding: InputEncoding,
    source: impl Read,
    window: Window<'_>,
    mut store: Option<&mut SourceStore>,
    mut visit: impl FnMut(Prefix<'_>, usize, usize, Option<&mut SourceStore>, bool) -> PrefixAction,
) -> Result<Tail, InputSearchError> {
    let selected = Cell::new(None);
    let mut reader = DecodedReader::new(source, encoding, &selected);
    let mut bytes = Vec::with_capacity(SOURCE_CHUNK_BYTES.min(window.limit));
    let mut buffer = [0; SOURCE_CHUNK_BYTES];
    let mut position = 0;
    let mut complete_line_end = 0;
    let mut probe_at = window.probe_bytes.min(window.limit);
    let mut skip_line = false;
    let mut reference_markers = ReferenceMarkers::default();
    let mut replay: Option<Replay> = None;
    let mut reference_definitions_absent = false;
    let binary_offset = 'input: loop {
        let start = bytes.len();
        let available = window.limit - start;
        let read_len = available.clamp(1, buffer.len());
        let read = if let Some(replay) = &mut replay {
            check_cancelled(window.cancelled).and_then(|()| replay.read(&mut buffer[..read_len]))
        } else {
            reader.read(&mut buffer[..read_len])
        };
        let len = match read {
            Ok(len) => len,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        let eof = len == 0;
        if eof && window.markdown_replay && !reference_definitions_absent {
            reference_markers.observe(&bytes);
            if !reference_markers.found {
                reference_definitions_absent = true;
                probe_at = window.probe_bytes;
            }
        }
        let added = &buffer[..len];
        let nul = memchr(0, added);
        let mut added = &added[..nul.unwrap_or(len)];
        if skip_line {
            // Keep the terminator so the next batch can distinguish the
            // counted line from lines that have not been searched yet.
            let skip = memchr(b'\n', added).unwrap_or(added.len());
            if window.markdown_replay && !reference_definitions_absent {
                reference_markers.observe(&added[..skip]);
            }
            position += skip;
            added = &added[skip..];
            if added.is_empty() {
                if eof || nul.is_some() {
                    if eof {
                        break None;
                    }
                    break Some(position as u64);
                }
                continue;
            }
            skip_line = false;
        }
        if let Some(last) = memrchr(b'\n', added) {
            complete_line_end = start + last + 1;
        }
        let end = start + added.len();
        if end > window.limit {
            return Err(exhausted(position, window.limit));
        }
        if end > bytes.capacity() {
            let capacity = end
                .max(bytes.capacity().saturating_mul(2))
                .min(window.limit);
            bytes
                .try_reserve_exact(capacity - start)
                .map_err(io::Error::other)?;
        }
        if let Some(store) = store.as_deref_mut() {
            store.set_encoding(selected.get());
            if replay.is_none() {
                store.append(added)?;
            }
        }
        bytes.extend_from_slice(added);
        if nul.is_some() {
            let binary = position + start + added.len();
            bytes.truncate(complete_line_end);
            break Some(binary as u64);
        }
        // Allow several settled batches to share this input and its UTF-8
        // view. Compact the buffer once before reading more decoded bytes.
        let validated = OnceCell::new();
        let mut discarded = 0;
        loop {
            let pending = bytes.len() - discarded;
            let ready = if window.intra_line {
                pending
            } else {
                complete_line_end
            };
            if !window.incremental || ready < probe_at && pending != window.limit {
                break;
            }
            match visit(
                Prefix {
                    pending: &bytes,
                    range: discarded..discarded + ready,
                    validated: &validated,
                },
                complete_line_end,
                position,
                store.as_deref_mut(),
                reference_definitions_absent,
            ) {
                PrefixAction::Error(error) => return Err(error),
                PrefixAction::Stop => {
                    bytes.clear();
                    break 'input None;
                }
                PrefixAction::Discard(consumed) => {
                    debug_assert!(consumed > 0);
                    if window.markdown_replay && !reference_definitions_absent {
                        reference_markers.observe(&bytes[discarded..discarded + consumed]);
                    }
                    discarded += consumed;
                    position += consumed;
                    complete_line_end = complete_line_end.saturating_sub(consumed);
                    probe_at = window.probe_bytes;
                }
                PrefixAction::SkipLine => {
                    position += pending;
                    discarded = bytes.len();
                    probe_at = window.probe_bytes;
                    skip_line = true;
                    break;
                }
                PrefixAction::CheckReferenceDefinitions => {
                    reference_markers.observe(&bytes[discarded..]);
                    if reference_markers.found {
                        return Err(exhausted(position, window.limit));
                    }
                    replay = inspect_remainder(
                        &mut reader,
                        &mut buffer,
                        store.as_deref_mut(),
                        position + pending,
                        &mut reference_markers,
                    )?;
                    if replay.is_none() {
                        return Err(exhausted(position, window.limit));
                    }
                    reference_definitions_absent = true;
                }
                PrefixAction::Keep => {
                    // Reconsider an unfinished region at geometrically spaced checkpoints.
                    probe_at = ready.saturating_mul(2).min(window.limit);
                    break;
                }
            }
        }
        if discarded != 0 {
            bytes.drain(..discarded);
        }
        if eof {
            break None;
        }
    };
    Ok(Tail {
        bytes,
        binary_offset,
        offset: position,
        reference_definitions_absent,
    })
}

fn exhausted(position: usize, limit: usize) -> InputSearchError {
    InputSearchError::Io(io::Error::other(format!(
        "decoded input from byte {position} has no settled boundary within {limit} bytes of search workspace",
    )))
}

#[derive(Default)]
struct ReferenceMarkers {
    found: bool,
    trailing_bracket: bool,
}

impl ReferenceMarkers {
    fn observe(&mut self, bytes: &[u8]) {
        if self.found || bytes.is_empty() {
            return;
        }
        // CommonMark requires a closing bracket immediately followed by a colon.
        self.found =
            self.trailing_bracket && bytes[0] == b':' || memmem::find(bytes, b"]:").is_some();
        self.trailing_bracket = bytes.last() == Some(&b']');
    }
}

struct Replay {
    source: RecordSource,
    at: usize,
}

impl Read for Replay {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = buffer.len().min(self.source.len() - self.at);
        self.source.read_into(self.at, &mut buffer[..count])?;
        let count = match simdutf8::compat::from_utf8(&buffer[..count]) {
            Err(error) if error.error_len().is_none() && error.valid_up_to() != 0 => {
                error.valid_up_to()
            }
            _ => count,
        };
        self.at += count;
        Ok(count)
    }
}

fn inspect_remainder(
    reader: &mut impl Read,
    buffer: &mut [u8],
    store: Option<&mut SourceStore>,
    offset: usize,
    markers: &mut ReferenceMarkers,
) -> io::Result<Option<Replay>> {
    let mut temporary = SourceStore::default();
    let (store, start) = match store {
        Some(store) => (store, offset),
        None => (&mut temporary, 0),
    };
    let mut end = start;
    loop {
        let count = match reader.read(buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let nul = memchr(0, &buffer[..count]);
        let added = &buffer[..nul.map_or(count, |at| at + 1)];
        markers.observe(added);
        if markers.found {
            return Ok(None);
        }
        store.append(added)?;
        end += added.len();
        if nul.is_some() {
            break;
        }
    }
    Ok(Some(Replay {
        source: store.range(start..end),
        at: 0,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_marker_survives_a_chunk_split() {
        let mut scanner = ReferenceMarkers::default();
        scanner.observe(b"before [entry]");
        scanner.observe(b"");
        assert!(!scanner.found);
        scanner.observe(b": /destination\n");
        assert!(scanner.found);
    }

    #[test]
    fn settled_lines_reuse_the_decoded_window() {
        let input = "첫 줄.\n둘째 줄.\n셋째 줄.\n";
        let mut offset = 0;
        let mut shared_window = false;
        let tail = search(
            InputEncoding::Utf8,
            input.as_bytes(),
            Window {
                limit: 256,
                incremental: true,
                intra_line: true,
                probe_bytes: 1,
                markdown_replay: false,
                cancelled: None,
            },
            None,
            |prefix, _, start, _, _| {
                assert_eq!(start, offset);
                if prefix.range.start != 0 {
                    assert!(prefix.validated.get().is_some());
                    shared_window = true;
                }
                let text = prefix.text().expect("valid decoded input");
                assert_eq!(text, &input[offset..offset + text.len()]);
                let Some(line_end) = text.find('\n') else {
                    return PrefixAction::Keep;
                };
                offset += line_end + 1;
                PrefixAction::Discard(line_end + 1)
            },
        )
        .unwrap();
        assert!(shared_window);
        assert_eq!(tail.offset, input.len());
        assert!(tail.bytes.is_empty());
    }

    #[test]
    fn exhausted_window_checks_progress_before_admitting_another_byte() {
        let limit = SOURCE_CHUNK_BYTES + 7;
        let input = vec![b'a'; limit * 3];
        let mut reader = io::Cursor::new(&input);
        let window = || Window {
            limit,
            incremental: true,
            intra_line: true,
            probe_bytes: limit,
            markdown_replay: false,
            cancelled: None,
        };
        let failure = search(
            InputEncoding::Utf8,
            &mut reader,
            window(),
            None,
            |bytes, _, offset, _, _| {
                assert_eq!((bytes.bytes().len(), offset), (limit, 0));
                PrefixAction::Keep
            },
        )
        .err()
        .expect("unsettled input beyond the workspace fails");
        assert!(failure.to_string().contains("no settled boundary"));
        assert!(
            (limit as u64 + 1..=(limit + SOURCE_CHUNK_BYTES + 1) as u64)
                .contains(&reader.position())
        );

        reader.set_position(0);
        let mut settled = 0;
        let tail = search(
            InputEncoding::Utf8,
            &mut reader,
            window(),
            None,
            |bytes, _, offset, _, _| {
                assert_eq!((bytes.bytes().len(), offset), (limit, settled));
                let consumed = bytes.bytes().len() - 1;
                settled += consumed;
                PrefixAction::Discard(consumed)
            },
        )
        .unwrap();
        assert_eq!(tail.offset, settled);
        assert_eq!(settled + tail.bytes.len(), input.len());
        assert!(tail.bytes.capacity() <= limit);
    }
}
