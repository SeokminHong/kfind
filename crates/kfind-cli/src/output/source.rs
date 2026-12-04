use std::io;
use std::ops::Range;

use kfind_search::RecordSource;

pub(super) fn content_range(source: &RecordSource) -> io::Result<Range<usize>> {
    let len = source.len();
    let tail = source.read(len.saturating_sub(2)..len)?;
    let without_lf = tail.strip_suffix(b"\n").unwrap_or(&tail);
    let content = without_lf.strip_suffix(b"\r").unwrap_or(without_lf);
    Ok(0..len - (tail.len() - content.len()))
}

pub(super) fn visit_utf8(
    source: &RecordSource,
    range: Range<usize>,
    mut visit: impl FnMut(Result<&str, &[u8]>) -> io::Result<()>,
) -> io::Result<()> {
    let mut tail = [0; 4];
    let mut tail_len = 0;
    source.visit(range, |mut bytes| {
        while tail_len > 0 && !bytes.is_empty() {
            tail[tail_len] = bytes[0];
            tail_len += 1;
            match std::str::from_utf8(&tail[..tail_len]) {
                Ok(text) => {
                    visit(Ok(text))?;
                    tail_len = 0;
                }
                Err(error) if error.error_len().is_none() => {}
                Err(_) => {
                    visit(Err(&tail[..tail_len - 1]))?;
                    tail_len = 0;
                    break;
                }
            }
            bytes = &bytes[1..];
        }
        while !bytes.is_empty() {
            match std::str::from_utf8(bytes) {
                Ok(text) => return visit(Ok(text)),
                Err(error) => {
                    let (valid, rest) = bytes.split_at(error.valid_up_to());
                    if !valid.is_empty() {
                        visit(Ok(std::str::from_utf8(valid).expect("valid UTF-8 prefix")))?;
                    }
                    if let Some(invalid) = error.error_len() {
                        visit(Err(&rest[..invalid]))?;
                        bytes = &rest[invalid..];
                    } else {
                        tail[..rest.len()].copy_from_slice(rest);
                        tail_len = rest.len();
                        break;
                    }
                }
            }
        }
        Ok(())
    })?;
    if tail_len > 0 {
        visit(Err(&tail[..tail_len]))?;
    }
    Ok(())
}
