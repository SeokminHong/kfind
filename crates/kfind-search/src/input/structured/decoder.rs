use std::io::{self, Read};

use encoding_rs::Encoding;
use encoding_rs_io::DecodeReaderBytesBuilder;
use memchr::{memchr, memrchr};

use super::{InputSearchError, PrefixAction, SourceStore};
use crate::input::InputEncoding;
use crate::input::source::SOURCE_CHUNK_BYTES;

pub(super) struct Tail {
    pub bytes: Vec<u8>,
    pub binary_offset: Option<u64>,
    pub offset: usize,
}

pub(super) fn search(
    encoding: InputEncoding,
    source: impl Read,
    incremental: bool,
    intra_line: bool,
    probe_bytes: usize,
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
        .build(source);
    let mut bytes = Vec::with_capacity(SOURCE_CHUNK_BYTES);
    let mut buffer = [0; SOURCE_CHUNK_BYTES];
    let mut position = 0;
    let mut complete_line_end = 0;
    let mut probe_at = probe_bytes;
    let mut skip_line = false;
    let binary_offset = loop {
        let start = bytes.len();
        let len = match reader.read(&mut buffer) {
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
        if let Some(store) = store.as_deref_mut() {
            store.append(added)?;
        }
        bytes.extend_from_slice(added);
        if nul.is_some() {
            let binary = position + start + added.len();
            bytes.truncate(complete_line_end);
            break Some(binary as u64);
        }
        let ready = if intra_line {
            bytes.len()
        } else {
            complete_line_end
        };
        if incremental && ready >= probe_at {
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
                    probe_at = probe_bytes;
                }
                PrefixAction::SkipLine => {
                    position += bytes.len();
                    bytes.clear();
                    probe_at = probe_bytes;
                    skip_line = true;
                }
                PrefixAction::Keep => {
                    // Reconsider an unfinished region at geometrically spaced checkpoints.
                    probe_at = ready.saturating_mul(2);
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
