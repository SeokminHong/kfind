use std::io::{self, Read};

use encoding_rs::Encoding;
use encoding_rs_io::DecodeReaderBytesBuilder;
use memchr::{memchr, memrchr};

use super::{InputSearchError, PrefixAction, SourceStore};
use crate::input::InputEncoding;
use crate::input::source::SOURCE_CHUNK_BYTES;

const TRANSCODE_BUFFER_BYTES: usize = 8 * 1024;

pub(super) struct Tail {
    pub bytes: Vec<u8>,
    pub binary_offset: Option<u64>,
    pub offset: usize,
}

pub(super) struct Window {
    pub(super) limit: usize,
    pub(super) incremental: bool,
    pub(super) intra_line: bool,
    pub(super) probe_bytes: usize,
}

pub(super) fn search(
    encoding: InputEncoding,
    source: impl Read,
    window: Window,
    mut store: Option<&mut SourceStore>,
    mut visit: impl FnMut(&[u8], usize, usize, Option<&mut SourceStore>) -> PrefixAction,
) -> Result<Tail, InputSearchError> {
    let sniff_bom = encoding == InputEncoding::Auto;
    let mut reader = DecodeReaderBytesBuilder::new()
        .encoding(
            encoding
                .label()
                .and_then(|label| Encoding::for_label(label.as_bytes())),
        )
        .utf8_passthru(true)
        .strip_bom(sniff_bom)
        .bom_override(true)
        .bom_sniffing(sniff_bom)
        .build_with_buffer(source, [0; TRANSCODE_BUFFER_BYTES])?;
    let mut bytes = Vec::with_capacity(SOURCE_CHUNK_BYTES.min(window.limit));
    let mut buffer = [0; SOURCE_CHUNK_BYTES];
    let mut position = 0;
    let mut complete_line_end = 0;
    let mut probe_at = window.probe_bytes.min(window.limit);
    let mut skip_line = false;
    let binary_offset = loop {
        let start = bytes.len();
        let available = window.limit - start;
        let read_len = available.clamp(1, buffer.len());
        let len = match reader.read(&mut buffer[..read_len]) {
            Ok(len) => len,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        if len == 0 {
            break None;
        }
        let added = &buffer[..len];
        let nul = memchr(0, added);
        let mut added = &added[..nul.unwrap_or(len)];
        if skip_line {
            // Keep the terminator so the next batch can distinguish the
            // counted line from lines that have not been searched yet.
            let skip = memchr(b'\n', added).unwrap_or(added.len());
            position += skip;
            added = &added[skip..];
            if added.is_empty() {
                if nul.is_some() {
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
            return Err(InputSearchError::Io(io::Error::other(format!(
                "decoded input from byte {position} has no settled boundary within {} bytes of search workspace",
                window.limit,
            ))));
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
            store.append(added)?;
        }
        bytes.extend_from_slice(added);
        if nul.is_some() {
            let binary = position + start + added.len();
            bytes.truncate(complete_line_end);
            break Some(binary as u64);
        }
        let ready = if window.intra_line {
            bytes.len()
        } else {
            complete_line_end
        };
        if window.incremental && (ready >= probe_at || end == window.limit) {
            match visit(
                &bytes[..ready],
                complete_line_end,
                position,
                store.as_deref_mut(),
            ) {
                PrefixAction::Error(error) => return Err(error),
                PrefixAction::Stop => {
                    bytes.clear();
                    break None;
                }
                PrefixAction::Discard(consumed) => {
                    bytes.drain(..consumed);
                    position += consumed;
                    complete_line_end = complete_line_end.saturating_sub(consumed);
                    probe_at = window.probe_bytes;
                }
                PrefixAction::SkipLine => {
                    position += bytes.len();
                    bytes.clear();
                    probe_at = window.probe_bytes;
                    skip_line = true;
                }
                PrefixAction::Keep => {
                    // Reconsider an unfinished region at geometrically spaced checkpoints.
                    probe_at = ready.saturating_mul(2).min(window.limit);
                }
            }
        }
    };
    Ok(Tail {
        bytes,
        binary_offset,
        offset: position,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        };
        let failure = search(
            InputEncoding::Utf8,
            &mut reader,
            window(),
            None,
            |bytes, _, offset, _| {
                assert_eq!((bytes.len(), offset), (limit, 0));
                PrefixAction::Keep
            },
        )
        .err()
        .expect("unsettled input beyond the workspace fails");
        assert!(failure.to_string().contains("no settled boundary"));
        assert!(
            (limit as u64 + 1..=(limit + TRANSCODE_BUFFER_BYTES + 1) as u64)
                .contains(&reader.position())
        );

        reader.set_position(0);
        let mut settled = 0;
        let tail = search(
            InputEncoding::Utf8,
            &mut reader,
            window(),
            None,
            |bytes, _, offset, _| {
                assert_eq!((bytes.len(), offset), (limit, settled));
                let consumed = bytes.len() - 1;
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
