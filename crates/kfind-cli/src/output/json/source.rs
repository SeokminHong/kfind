use std::borrow::Cow;
use std::cell::Cell;
use std::fmt;
use std::io;
use std::ops::Range;

use base64::display::Base64Display;
use base64::engine::general_purpose::STANDARD;
use kfind_search::RecordSource;
use serde::{Serialize, Serializer};

use crate::output::source::visit_utf8;

pub(super) struct JsonSource<'a> {
    source: &'a RecordSource,
    range: Range<usize>,
    pub(super) utf8: bool,
    buffered: Option<Cow<'a, [u8]>>,
}

impl<'a> JsonSource<'a> {
    pub(super) fn new(source: &'a RecordSource, range: Range<usize>) -> io::Result<Self> {
        const MAX_BUFFERED_SURFACE_BYTES: usize = 256;
        let buffered = (range.len() <= MAX_BUFFERED_SURFACE_BYTES)
            .then(|| source.read(range.clone()))
            .transpose()?;
        if let Some(bytes) = &buffered {
            return Ok(Self {
                source,
                range,
                utf8: std::str::from_utf8(bytes).is_ok(),
                buffered,
            });
        }
        let mut utf8 = true;
        visit_utf8(source, range.clone(), |part| {
            utf8 &= part.is_ok();
            Ok(())
        })?;
        Ok(Self {
            source,
            range,
            utf8,
            buffered,
        })
    }
}

impl Serialize for JsonSource<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Some(bytes) = &self.buffered {
            return match std::str::from_utf8(bytes) {
                Ok(text) => serializer.serialize_str(text),
                Err(_) => serializer.collect_str(&Base64Display::new(bytes, &STANDARD)),
            };
        }
        let output = SourceDisplay {
            value: self,
            read_error: Cell::new(None),
        };
        let result = serializer.collect_str(&output)?;
        if let Some(error) = output.read_error.into_inner() {
            return Err(serde::ser::Error::custom(error));
        }
        Ok(result)
    }
}

struct SourceDisplay<'a, 'source> {
    value: &'a JsonSource<'source>,
    read_error: Cell<Option<io::Error>>,
}

impl fmt::Display for SourceDisplay<'_, '_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let JsonSource {
            source,
            range,
            utf8,
            ..
        } = self.value;
        let result = if *utf8 {
            visit_utf8(source, range.clone(), |part| {
                let text = part.map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid UTF-8 source")
                })?;
                formatter.write_str(text).map_err(io::Error::other)
            })
        } else {
            write_base64(formatter, source, range.clone())
        };
        if let Err(error) = result {
            // The serializer can only propagate fmt::Error from its own writer.
            if error
                .get_ref()
                .is_some_and(|error| error.is::<fmt::Error>())
            {
                return Err(fmt::Error);
            }
            self.read_error.set(Some(error));
        }
        Ok(())
    }
}

fn write_base64(
    formatter: &mut fmt::Formatter<'_>,
    source: &RecordSource,
    range: Range<usize>,
) -> io::Result<()> {
    let mut tail = [0; 3];
    let mut len = 0;
    source.visit(range, |mut part| {
        if len != 0 {
            let count = part.len().min(tail.len() - len);
            tail[len..len + count].copy_from_slice(&part[..count]);
            part = &part[count..];
            len += count;
            if len < tail.len() {
                return Ok(());
            }
            fmt::Display::fmt(&Base64Display::new(&tail, &STANDARD), formatter)
                .map_err(io::Error::other)?;
        }
        let complete = part.len() / 3 * 3;
        fmt::Display::fmt(&Base64Display::new(&part[..complete], &STANDARD), formatter)
            .map_err(io::Error::other)?;
        len = part.len() - complete;
        tail[..len].copy_from_slice(&part[complete..]);
        Ok(())
    })?;
    fmt::Display::fmt(&Base64Display::new(&tail[..len], &STANDARD), formatter)
        .map_err(io::Error::other)
}
