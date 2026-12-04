use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::ops::Range;

use kfind_search::{RecordFile, RecordSource, SearchLine};
use serde::{Deserialize, Serialize};
use unicode_width::UnicodeWidthChar;

use super::ColumnRange;
use crate::output::{source::visit_utf8, text::safe_character};

pub(super) const MARKER: &[u8] = b"\x1eKFIND_SOURCE\t";
const INDEX_BYTES: u64 = 16;
const DISPLAY_CHECKPOINT_BYTES: usize = 16 * 1024;
const INLINE_METADATA_BYTES: usize = 16 * 1024;

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct Header {
    source_bytes: usize,
    count: usize,
    details_bytes: u64,
    prefix: String,
    column: bool,
    color: bool,
}

impl Header {
    pub(super) fn payload_bytes(&self) -> u64 {
        self.count as u64 * INDEX_BYTES + self.details_bytes + self.source_bytes as u64
    }
}

#[derive(Deserialize, Serialize)]
struct RawMatch {
    span: Range<usize>,
    tokens: Vec<Range<usize>>,
}

#[derive(Default)]
pub(crate) struct MatchBatches {
    index: Spool,
    details: Spool,
    count: usize,
    details_bytes: u64,
}

impl MatchBatches {
    pub(crate) fn append(
        &mut self,
        span: Range<usize>,
        tokens: Vec<Range<usize>>,
    ) -> io::Result<()> {
        let encoded = serde_json::to_vec(&RawMatch { span, tokens }).map_err(io::Error::other)?;
        self.index.append(&self.details_bytes.to_le_bytes())?;
        self.index.append(&(encoded.len() as u64).to_le_bytes())?;
        self.details.append(&encoded)?;
        self.count += 1;
        self.details_bytes += encoded.len() as u64;
        Ok(())
    }

    pub(crate) fn finish(
        self,
        writer: &mut impl Write,
        line: &SearchLine,
        content: Range<usize>,
        prefix: String,
        column: bool,
        color: bool,
    ) -> io::Result<()> {
        let header = Header {
            source_bytes: content.len(),
            count: self.count,
            details_bytes: self.details_bytes,
            prefix,
            column,
            color,
        };
        writer.write_all(MARKER)?;
        serde_json::to_writer(&mut *writer, &header).map_err(io::Error::other)?;
        writer.write_all(b"\n")?;
        for spool in [self.index, self.details] {
            spool.copy_to(writer)?;
        }
        line.source.visit(content, |part| writer.write_all(part))?;
        writer.write_all(b"\n")
    }
}

#[derive(Default)]
struct Spool {
    buffered: Vec<u8>,
    file: Option<BufWriter<File>>,
}

impl Spool {
    fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        if let Some(file) = &mut self.file {
            return file.write_all(bytes);
        }
        if self.buffered.len() + bytes.len() <= INLINE_METADATA_BYTES {
            self.buffered.extend_from_slice(bytes);
            return Ok(());
        }
        let mut file = BufWriter::new(tempfile::tempfile()?);
        file.write_all(&self.buffered)?;
        file.write_all(bytes)?;
        self.buffered = Vec::new();
        self.file = Some(file);
        Ok(())
    }

    fn copy_to(self, writer: &mut impl Write) -> io::Result<()> {
        if let Some(spool) = self.file {
            let mut file = spool.into_inner().map_err(|error| error.into_error())?;
            file.rewind()?;
            io::copy(&mut file, writer)?;
            Ok(())
        } else {
            writer.write_all(&self.buffered)
        }
    }
}

#[derive(Clone, Copy, Default)]
struct DisplayPoint {
    bytes: usize,
    columns: usize,
    scalars: Option<usize>,
}

pub(super) struct IndexedLine {
    header: Header,
    index_start: u64,
    source: RecordSource,
    checkpoints: Vec<DisplayPoint>,
    width: usize,
}

pub(super) struct Target {
    pub prefix: String,
    pub span: ColumnRange,
    pub tokens: Vec<ColumnRange>,
}

impl IndexedLine {
    pub(super) fn new(file: &RecordFile, header: Header, index_start: u64) -> io::Result<Self> {
        let source_offset = index_start + header.count as u64 * INDEX_BYTES + header.details_bytes;
        let source = file.range(source_offset, header.source_bytes);
        let mut point = DisplayPoint {
            scalars: Some(0),
            ..DisplayPoint::default()
        };
        let mut checkpoints = vec![point];
        visit_units(&source, 0..source.len(), |unit| {
            if point.bytes - checkpoints.last().expect("initial display position").bytes
                >= DISPLAY_CHECKPOINT_BYTES
            {
                checkpoints.push(point);
            }
            point.advance(unit);
            Ok(())
        })?;
        let width = point.columns;
        Ok(Self {
            header,
            index_start,
            source,
            checkpoints,
            width,
        })
    }

    pub(super) fn width(&self) -> usize {
        self.width
    }

    pub(super) fn count(&self) -> usize {
        self.header.count
    }

    pub(super) fn color(&self) -> bool {
        self.header.color
    }

    pub(super) fn prefix(&self) -> &str {
        &self.header.prefix
    }

    pub(super) fn target(&self, file: &mut File, index: usize) -> io::Result<Target> {
        if index >= self.count() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "pager match index is outside the line",
            ));
        }
        let start = self.index_start + index as u64 * INDEX_BYTES;
        file.seek(SeekFrom::Start(start))?;
        let mut offset = [0; 8];
        let mut length = [0; 8];
        file.read_exact(&mut offset)?;
        file.read_exact(&mut length)?;
        let start =
            self.index_start + self.count() as u64 * INDEX_BYTES + u64::from_le_bytes(offset);
        file.seek(SeekFrom::Start(start))?;
        let reader = (&mut *file).take(u64::from_le_bytes(length));
        let matched: RawMatch =
            serde_json::from_reader(io::BufReader::new(reader)).map_err(io::Error::other)?;
        let first = self.point_at(matched.span.start)?;
        let last = self.point_at(matched.span.end)?;
        let mut prefix = self.header.prefix.clone();
        if self.header.column {
            prefix.pop();
            let column = first
                .scalars
                .map_or_else(|| "?".to_owned(), |count| (count + 1).to_string());
            prefix.push_str(&column);
            prefix.push_str(": ");
        }
        let tokens = if self.color() {
            matched
                .tokens
                .into_iter()
                .map(|span| {
                    let start = self.point_at(span.start)?.columns;
                    let end = self.point_at(span.end)?.columns;
                    Ok(ColumnRange::new(start, end))
                })
                .collect::<io::Result<Vec<_>>>()?
        } else {
            Vec::new()
        };
        Ok(Target {
            prefix,
            span: ColumnRange::new(first.columns, last.columns),
            tokens,
        })
    }

    pub(super) fn visit_display(
        &self,
        columns: Range<usize>,
        mut visit: impl FnMut(char, Range<usize>) -> io::Result<()>,
    ) -> io::Result<()> {
        let first = self
            .checkpoints
            .partition_point(|point| point.columns < columns.start)
            .saturating_sub(1);
        let last = self
            .checkpoints
            .partition_point(|point| point.columns <= columns.end);
        let begin = self.checkpoints[first];
        let end = self
            .checkpoints
            .get(last)
            .map_or(self.source.len(), |point| point.bytes);
        let mut column = begin.columns;
        visit_units(&self.source, begin.bytes..end, |unit| {
            unit.visit_display(|character| {
                let width = UnicodeWidthChar::width(character).unwrap_or(0);
                let next = column.saturating_add(width);
                if column >= columns.start && next <= columns.end {
                    visit(character, column..next)?;
                }
                column = next;
                Ok(())
            })
        })
    }

    fn point_at(&self, stop: usize) -> io::Result<DisplayPoint> {
        let stop = stop.min(self.source.len());
        let index = self
            .checkpoints
            .partition_point(|point| point.bytes <= stop)
            - 1;
        let mut point = self.checkpoints[index];
        visit_units(&self.source, point.bytes..stop, |unit| {
            point.advance(unit);
            Ok(())
        })?;
        Ok(point)
    }
}

enum Unit {
    Scalar(char),
    Invalid(u8),
}

impl Unit {
    fn visit_display(self, mut visit: impl FnMut(char) -> io::Result<()>) -> io::Result<()> {
        match self {
            Self::Scalar(value) if !value.is_control() => visit(value),
            Self::Scalar(value) => safe_character(value).chars().try_for_each(visit),
            Self::Invalid(byte) => format!("\\x{byte:02X}").chars().try_for_each(visit),
        }
    }
}

impl DisplayPoint {
    fn advance(&mut self, unit: Unit) {
        match unit {
            Unit::Scalar(value) => {
                self.bytes += value.len_utf8();
                self.columns += if value.is_control() {
                    safe_character(value).len()
                } else {
                    UnicodeWidthChar::width(value).unwrap_or(0)
                };
                self.scalars = self.scalars.map(|count| count + 1);
            }
            Unit::Invalid(_) => {
                self.bytes += 1;
                self.columns += 4;
                self.scalars = None;
            }
        }
    }
}

fn visit_units(
    source: &RecordSource,
    range: Range<usize>,
    mut visit: impl FnMut(Unit) -> io::Result<()>,
) -> io::Result<()> {
    visit_utf8(source, range, |part| match part {
        Ok(text) => text
            .chars()
            .try_for_each(|value| visit(Unit::Scalar(value))),
        Err(bytes) => bytes
            .iter()
            .try_for_each(|&byte| visit(Unit::Invalid(byte))),
    })
}
