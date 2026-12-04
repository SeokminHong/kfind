use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::sync::Arc;

use kfind_search::RecordFile;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::protocol::ColumnRange;
#[cfg(test)]
use super::protocol::{MatchLine, decode_match_line};
use super::source_frame::{Header, IndexedLine, MARKER};

const HIGHLIGHT_START: &str = "\x1b[1;31m";
const HIGHLIGHT_END: &str = "\x1b[0m";
const ELLIPSIS: &str = "…";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct RowKey {
    pub source: usize,
    pub target: Option<usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Layout {
    groups: Vec<RowGroup>,
    row_count: usize,
    pub truncated: bool,
    pub width: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct RowGroup {
    first: usize,
    matches: usize,
}

impl Layout {
    pub(super) fn new(width: usize) -> Self {
        Self {
            groups: Vec::new(),
            row_count: 0,
            truncated: false,
            width,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.row_count
    }

    pub(super) fn row(&self, index: usize) -> Option<RowKey> {
        if index >= self.row_count {
            return None;
        }
        let source = self.groups.partition_point(|group| group.first <= index) - 1;
        let group = self.groups[source];
        let target = (group.matches != 0).then_some(index - group.first);
        Some(RowKey { source, target })
    }

    pub(super) fn locate(&self, key: RowKey) -> usize {
        let Some(group) = self.groups.get(key.source) else {
            return 0;
        };
        group.first
            + key
                .target
                .filter(|&target| target < group.matches)
                .unwrap_or(0)
    }

    pub(super) fn append(&mut self, matches: usize, truncated: bool) {
        self.groups.push(RowGroup {
            first: self.row_count,
            matches,
        });
        self.row_count += matches.max(1);
        self.truncated |= truncated;
    }

    #[cfg(feature = "pager-memory-benchmark")]
    pub(super) fn index_stats(&self) -> (usize, usize, usize) {
        (
            self.groups.len(),
            self.groups.capacity(),
            std::mem::size_of::<RowGroup>(),
        )
    }
}

struct SourceIndex {
    offset: u64,
    length: usize,
    indexed: Option<Arc<IndexedLine>>,
}

enum SourceLine {
    Plain(String),
    #[cfg(test)]
    Match(MatchLine),
    Indexed(Arc<IndexedLine>),
}

pub(super) struct Document {
    file: File,
    source_file: RecordFile,
    lines: Vec<SourceIndex>,
    indexed_end: u64,
}

impl Document {
    pub(super) fn open(mut file: File) -> io::Result<Self> {
        file.seek(SeekFrom::Start(0))?;
        let source_file = RecordFile::from(file.try_clone()?);
        let mut document = Self {
            file,
            source_file,
            lines: Vec::new(),
            indexed_end: 0,
        };
        document.refresh()?;
        Ok(document)
    }

    pub(super) fn source_count(&self) -> usize {
        self.lines.len()
    }

    #[cfg(feature = "pager-memory-benchmark")]
    pub(super) fn index_stats(&self) -> (usize, usize, usize) {
        (
            self.lines.len(),
            self.lines.capacity(),
            std::mem::size_of::<SourceIndex>(),
        )
    }

    pub(super) fn refresh(&mut self) -> io::Result<std::ops::Range<usize>> {
        let first_new = self.lines.len();
        let mut reader = BufReader::new(self.file.try_clone()?);
        reader.seek(SeekFrom::Start(self.indexed_end))?;
        let mut offset = self.indexed_end;
        loop {
            if reader.fill_buf()?.first() == MARKER.first() {
                let mut marker = [0; MARKER.len()];
                if let Err(error) = reader.read_exact(&mut marker) {
                    if error.kind() == io::ErrorKind::UnexpectedEof {
                        break;
                    }
                    return Err(error);
                }
                if marker == MARKER {
                    let mut bytes = Vec::new();
                    reader.read_until(b'\n', &mut bytes)?;
                    if bytes.last() != Some(&b'\n') {
                        break;
                    }
                    let header: Header =
                        serde_json::from_slice(&bytes).map_err(io::Error::other)?;
                    let body = offset + MARKER.len() as u64 + bytes.len() as u64;
                    let frame_end = body + header.payload_bytes() + 1;
                    if frame_end > self.file.metadata()?.len() {
                        break;
                    }
                    let line = IndexedLine::new(&self.source_file, header, body)?;
                    self.lines.push(SourceIndex {
                        offset,
                        length: (frame_end - offset) as usize,
                        indexed: Some(Arc::new(line)),
                    });
                    offset = frame_end;
                    reader.seek(SeekFrom::Start(offset))?;
                    continue;
                }
                reader.seek(SeekFrom::Start(offset))?;
            }
            let Some(length) = complete_line_bytes(&mut reader)? else {
                break;
            };
            self.lines.push(SourceIndex {
                offset,
                length,
                indexed: None,
            });
            offset = offset.saturating_add(length as u64);
        }
        self.indexed_end = offset;
        Ok(first_new..self.lines.len())
    }

    pub(super) fn layout(&mut self, width: usize) -> io::Result<Layout> {
        let mut layout = Layout::new(width);
        self.extend_layout(&mut layout, 0..self.lines.len())?;
        Ok(layout)
    }

    pub(super) fn extend_layout(
        &mut self,
        layout: &mut Layout,
        sources: std::ops::Range<usize>,
    ) -> io::Result<()> {
        for source in sources {
            match self.read_source(source)? {
                SourceLine::Plain(text) => {
                    layout.append(0, display_width(&text) > layout.width);
                }
                #[cfg(test)]
                SourceLine::Match(line) => {
                    append_match_layout(layout, &line);
                }
                SourceLine::Indexed(line) if line.count() == 0 => {
                    layout.append(
                        0,
                        display_width(line.prefix()) + line.width() > layout.width,
                    );
                }
                SourceLine::Indexed(line) => {
                    let target = line.target(&mut self.file, 0)?;
                    let (_, prefix_width, prefix_truncated) =
                        fit_prefix(&target.prefix, layout.width);
                    if line.width() <= layout.width.saturating_sub(prefix_width) {
                        layout.append(0, prefix_truncated);
                    } else {
                        layout.append(line.count(), true);
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn write_row(
        &mut self,
        writer: &mut impl Write,
        key: RowKey,
        width: usize,
    ) -> io::Result<()> {
        match self.read_source(key.source)? {
            SourceLine::Plain(text) => writer.write_all(truncate_end(&text, width).0.as_bytes()),
            #[cfg(test)]
            SourceLine::Match(line) => {
                writer.write_all(render_match_row(&line, key.target, width)?.as_bytes())
            }
            SourceLine::Indexed(line) => {
                write_indexed(writer, &mut self.file, &line, key.target, Some(width))
            }
        }
    }

    pub(super) fn write_full_row(
        &mut self,
        writer: &mut impl Write,
        source: usize,
    ) -> io::Result<()> {
        match self.read_source(source)? {
            SourceLine::Plain(text) => writer.write_all(text.as_bytes()),
            #[cfg(test)]
            SourceLine::Match(line) => {
                let mut rendered = line.prefixes[0].clone();
                let highlights = if line.color {
                    all_tokens(&line)
                } else {
                    Vec::new()
                };
                render_slice(
                    &mut rendered,
                    &line.content,
                    0,
                    display_width(&line.content),
                    &highlights,
                );
                writer.write_all(rendered.as_bytes())
            }
            SourceLine::Indexed(line) => write_indexed(writer, &mut self.file, &line, None, None),
        }
    }

    #[cfg(test)]
    fn render_row(&mut self, key: RowKey, width: usize) -> io::Result<String> {
        let mut output = Vec::new();
        self.write_row(&mut output, key, width)?;
        String::from_utf8(output).map_err(io::Error::other)
    }

    #[cfg(test)]
    fn full_row(&mut self, source: usize) -> io::Result<String> {
        let mut output = Vec::new();
        self.write_full_row(&mut output, source)?;
        String::from_utf8(output).map_err(io::Error::other)
    }

    fn read_source(&mut self, source: usize) -> io::Result<SourceLine> {
        let index = self
            .lines
            .get(source)
            .ok_or_else(|| invalid_document("source line is outside the document"))?;
        if let Some(line) = &index.indexed {
            return Ok(SourceLine::Indexed(Arc::clone(line)));
        }
        self.file.seek(SeekFrom::Start(index.offset))?;
        let mut bytes = vec![0; index.length];
        self.file.read_exact(&mut bytes)?;
        if bytes.last() == Some(&b'\n') {
            bytes.pop();
        }
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
        #[cfg(test)]
        if let Some(line) = decode_match_line(&bytes)? {
            return Ok(SourceLine::Match(line));
        }
        String::from_utf8(bytes)
            .map(SourceLine::Plain)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.utf8_error()))
    }
}

fn write_indexed(
    writer: &mut impl Write,
    file: &mut File,
    line: &IndexedLine,
    target: Option<usize>,
    width: Option<usize>,
) -> io::Result<()> {
    let total = line.width();
    let mut writer = BufWriter::new(writer);
    if line.count() == 0 {
        let prefix = line.prefix();
        let prefix_width = display_width(prefix);
        if let Some(width) = width
            && prefix_width + total > width
        {
            if width == 0 {
                return Ok(());
            }
            if width > 1 {
                let end = width - 1;
                writer.write_all(slice_columns(prefix, 0, end).as_bytes())?;
                if prefix_width <= end {
                    line.visit_display(0..end - prefix_width, |character, _| {
                        write_character(&mut writer, character)
                    })?;
                }
            }
            writer.write_all(ELLIPSIS.as_bytes())?;
        } else {
            writer.write_all(prefix.as_bytes())?;
            line.visit_display(0..total, |character, _| {
                write_character(&mut writer, character)
            })?;
        }
        return writer
            .into_inner()
            .map(|_| ())
            .map_err(|error| error.into_error());
    }
    let matched = line.target(file, target.unwrap_or(0))?;
    let (prefix, prefix_width, _) = width.map_or_else(
        || (matched.prefix.clone(), 0, false),
        |width| fit_prefix(&matched.prefix, width),
    );
    let window = if let (Some(_), Some(width)) = (target, width) {
        balanced_window(total, matched.span, width.saturating_sub(prefix_width))
    } else {
        Window {
            start: 0,
            end: total,
            left_ellipsis: false,
            right_ellipsis: false,
        }
    };
    let mut highlights = matched.tokens;
    let mut next_index = 1;
    let indexed_colors = target.is_none() && line.color();
    let mut upcoming = None;
    let mut highlighted = false;
    writer.write_all(prefix.as_bytes())?;
    if window.left_ellipsis {
        writer.write_all(ELLIPSIS.as_bytes())?;
    }
    line.visit_display(window.start..window.end, |character, columns| {
        if indexed_colors {
            highlights.retain(|token| token.end > columns.start);
            loop {
                if upcoming.is_none() && next_index < line.count() {
                    upcoming = Some(line.target(file, next_index)?);
                    next_index += 1;
                }
                let Some(found) = upcoming.take() else {
                    break;
                };
                if found.span.start >= columns.end {
                    upcoming = Some(found);
                    break;
                }
                highlights.extend(
                    found
                        .tokens
                        .into_iter()
                        .filter(|token| token.start < token.end && token.end > columns.start),
                );
            }
        }
        let color = highlights
            .iter()
            .any(|token| token.start < columns.end && columns.start < token.end);
        if color != highlighted {
            writer.write_all(
                if color {
                    HIGHLIGHT_START
                } else {
                    HIGHLIGHT_END
                }
                .as_bytes(),
            )?;
            highlighted = color;
        }
        write_character(&mut writer, character)
    })?;
    if highlighted {
        writer.write_all(HIGHLIGHT_END.as_bytes())?;
    }
    if window.right_ellipsis {
        writer.write_all(ELLIPSIS.as_bytes())?;
    }
    writer
        .into_inner()
        .map(|_| ())
        .map_err(|error| error.into_error())
}

fn write_character(writer: &mut impl Write, character: char) -> io::Result<()> {
    writer.write_all(character.encode_utf8(&mut [0; 4]).as_bytes())
}

fn complete_line_bytes(reader: &mut impl BufRead) -> io::Result<Option<usize>> {
    let mut length = 0;
    loop {
        let bytes = reader.fill_buf()?;
        if bytes.is_empty() {
            return Ok(None);
        }
        if let Some(end) = bytes.iter().position(|&byte| byte == b'\n') {
            reader.consume(end + 1);
            return Ok(Some(length + end + 1));
        }
        let consumed = bytes.len();
        reader.consume(consumed);
        length += consumed;
    }
}

#[cfg(test)]
fn append_match_layout(layout: &mut Layout, line: &MatchLine) {
    let (_, prefix_width, prefix_truncated) = fit_prefix(&line.prefixes[0], layout.width);
    let content_width = layout.width.saturating_sub(prefix_width);
    if display_width(&line.content) <= content_width {
        layout.append(0, prefix_truncated);
    } else {
        layout.append(line.matches.len(), true);
    }
}

#[cfg(test)]
fn match_layout(line: &MatchLine, width: usize) -> Layout {
    let mut layout = Layout::new(width);
    append_match_layout(&mut layout, line);
    layout
}

#[cfg(test)]
fn render_match_row(line: &MatchLine, target: Option<usize>, width: usize) -> io::Result<String> {
    let total = display_width(&line.content);
    if let Some(target) = target {
        let matched = line
            .matches
            .get(target)
            .ok_or_else(|| invalid_document("target match is outside the source line"))?;
        let prefix = line
            .prefixes
            .get(target)
            .ok_or_else(|| invalid_document("target prefix is outside the source line"))?;
        let (mut text, prefix_width, _) = fit_prefix(prefix, width);
        let window = balanced_window(total, matched.span, width.saturating_sub(prefix_width));
        if window.left_ellipsis {
            text.push_str(ELLIPSIS);
        }
        let highlights = if line.color {
            matched.tokens.clone()
        } else {
            Vec::new()
        };
        render_slice(
            &mut text,
            &line.content,
            window.start,
            window.end,
            &highlights,
        );
        if window.right_ellipsis {
            text.push_str(ELLIPSIS);
        }
        return Ok(text);
    }

    let (mut text, _, _) = fit_prefix(&line.prefixes[0], width);
    let highlights = if line.color {
        all_tokens(line)
    } else {
        Vec::new()
    };
    render_slice(&mut text, &line.content, 0, total, &highlights);
    Ok(text)
}

#[cfg(test)]
fn all_tokens(line: &MatchLine) -> Vec<ColumnRange> {
    line.matches
        .iter()
        .flat_map(|matched| matched.tokens.iter().copied())
        .collect()
}

fn fit_prefix(prefix: &str, terminal_width: usize) -> (String, usize, bool) {
    let prefix_width = display_width(prefix);
    let budget = terminal_width.saturating_mul(2) / 5;
    if prefix_width <= budget {
        return (prefix.to_owned(), prefix_width, false);
    }
    if budget == 0 {
        return (String::new(), 0, !prefix.is_empty());
    }
    if budget == 1 {
        return (ELLIPSIS.to_owned(), 1, true);
    }
    let mut fitted = String::from(ELLIPSIS);
    fitted.push_str(&slice_columns_from_end(prefix, budget - 1));
    let fitted_width = display_width(&fitted);
    (fitted, fitted_width, true)
}

pub(super) fn truncate_end(text: &str, width: usize) -> (String, bool) {
    if display_width(text) <= width {
        return (text.to_owned(), false);
    }
    if width == 0 {
        return (String::new(), true);
    }
    if width == 1 {
        return (ELLIPSIS.to_owned(), true);
    }
    let mut truncated = slice_columns(text, 0, width - 1);
    truncated.push_str(ELLIPSIS);
    (truncated, true)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Window {
    start: usize,
    end: usize,
    left_ellipsis: bool,
    right_ellipsis: bool,
}

fn balanced_window(total: usize, target: ColumnRange, width: usize) -> Window {
    if total <= width {
        return Window {
            start: 0,
            end: total,
            left_ellipsis: false,
            right_ellipsis: false,
        };
    }
    if width == 0 {
        return Window {
            start: target.start.min(total),
            end: target.start.min(total),
            left_ellipsis: target.start > 0,
            right_ellipsis: target.end < total,
        };
    }

    let target = ColumnRange::new(target.start.min(total), target.end.min(total));
    let mut left_ellipsis = target.start > 0;
    let mut right_ellipsis = target.end < total;
    let mut start = 0;
    let mut end = 0;

    for _ in 0..4 {
        let indicators = usize::from(left_ellipsis) + usize::from(right_ellipsis);
        let inner = width.saturating_sub(indicators);
        if inner == 0 {
            start = target.start;
            end = start;
        } else {
            let target_width = target.end.saturating_sub(target.start);
            if target_width >= inner {
                let center = target.start.saturating_add(target_width / 2);
                start = center.saturating_sub(inner / 2).min(total - inner);
            } else {
                let free_context = inner - target_width;
                let before = target.start;
                let after = total.saturating_sub(target.end);
                let context = before.saturating_add(after);
                let mut desired_before = free_context
                    .saturating_mul(before)
                    .saturating_add(context / 2)
                    .checked_div(context)
                    .unwrap_or(free_context / 2);
                if before > 0 && after > 0 && free_context >= 2 {
                    let minimum = free_context.div_ceil(5);
                    desired_before = desired_before.clamp(minimum, free_context - minimum);
                }
                start = target.start.saturating_sub(desired_before);
                if target.end > start.saturating_add(inner) {
                    start = target.end - inner;
                }
                start = start.min(total - inner);
            }
            end = start.saturating_add(inner).min(total);
            if end - start < inner {
                start = end.saturating_sub(inner);
            }
        }
        let new_left = start > 0;
        let new_right = end < total;
        if new_left == left_ellipsis && new_right == right_ellipsis {
            break;
        }
        left_ellipsis = new_left;
        right_ellipsis = new_right;
    }

    Window {
        start,
        end,
        left_ellipsis,
        right_ellipsis,
    }
}

fn render_slice(
    output: &mut String,
    text: &str,
    start: usize,
    end: usize,
    highlights: &[ColumnRange],
) {
    let mut column = 0_usize;
    let mut highlighting = false;
    for character in text.chars() {
        let width = UnicodeWidthChar::width(character).unwrap_or(0);
        let next = column.saturating_add(width);
        let included = if width == 0 {
            column >= start && column <= end
        } else {
            column >= start && next <= end
        };
        if included {
            let highlighted = highlights
                .iter()
                .any(|range| range.start < next && column < range.end);
            if highlighted != highlighting {
                output.push_str(if highlighted {
                    HIGHLIGHT_START
                } else {
                    HIGHLIGHT_END
                });
                highlighting = highlighted;
            }
            output.push(character);
        }
        column = next;
        if column > end {
            break;
        }
    }
    if highlighting {
        output.push_str(HIGHLIGHT_END);
    }
}

fn slice_columns(text: &str, start: usize, end: usize) -> String {
    let mut sliced = String::new();
    render_slice(&mut sliced, text, start, end, &[]);
    sliced
}

fn slice_columns_from_end(text: &str, width: usize) -> String {
    let total = display_width(text);
    slice_columns(text, total.saturating_sub(width), total)
}

fn display_width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

fn invalid_document(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use std::io::{Seek, Write};

    use tempfile::{NamedTempFile, tempfile};

    use super::super::protocol::{PagerMatch, write_match_line};
    use super::*;

    #[test]
    fn native_pager_reads_targets_from_batched_source_frames() {
        use crate::output::{FilenameMode, OutputOptions, OutputWriter, ResolvedColor};
        use kfind_query::{
            CompileOptions, LexiconQueryAnalyzer, Lexicons, PhraseMatch, VerifiedSpan,
            compile_query,
        };
        use kfind_search::{SearchLine, SearchLineKind, SearchRecord};
        use std::path::Path;

        let input = format!("앞\t걸어 {} 뒤 걸어 끝\n", "x".repeat(120_000));
        let first = input.find("걸어").unwrap();
        let second = input.rfind("걸어").unwrap();
        let matched = |start| {
            let span = start..start + "걸어".len();
            PhraseMatch {
                span: span.clone(),
                atoms: vec![VerifiedSpan {
                    core: span.clone(),
                    token: span,
                    origins: Vec::new(),
                }],
            }
        };
        let mut line = SearchLine {
            kind: SearchLineKind::Match,
            line_number: Some(7),
            absolute_byte_offset: 0,
            source: input.as_bytes().to_vec().into(),
            matches: vec![matched(first)],
            query_atom_indices: Vec::new(),
            atom_fragments: Vec::new(),
            evidence: Vec::new(),
        };
        let file = tempfile::tempfile().unwrap();
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let plan = compile_query("걷다", &CompileOptions::default(), &analyzer).unwrap();
        let mut output = OutputWriter::new_terminal_pager(
            file.try_clone().unwrap(),
            OutputOptions {
                column: true,
                color: ResolvedColor::Enabled,
                filename: FilenameMode::Never,
                ..OutputOptions::default()
            },
        );
        output
            .write_record(
                Path::new("input.txt"),
                &SearchRecord::MatchBatch(line.clone()),
                &plan,
            )
            .unwrap();
        line.matches = vec![matched(second)];
        output
            .write_record(Path::new("input.txt"), &SearchRecord::Line(line), &plan)
            .unwrap();
        let mut document = Document::open(file).unwrap();
        let rows = document.layout(44).unwrap();
        assert_eq!(rows.len(), 2);
        let first = document.render_row(rows.row(0).unwrap(), 44).unwrap();
        let last = document.render_row(rows.row(1).unwrap(), 44).unwrap();
        assert!(first.starts_with("7:3: 앞\\t"), "{first:?}");
        assert!(first.contains("\x1b[1;31m걸어\x1b[0m"), "{first:?}");
        let column = input[..second].chars().count() + 1;
        assert!(last.starts_with(&format!("7:{column}: …")), "{last:?}");
        assert!(last.contains("\x1b[1;31m걸어\x1b[0m 끝"), "{last:?}");
    }

    #[test]
    fn native_rows_stream_zero_width_runs_with_bounded_writes() {
        use super::super::source_frame::MatchBatches;
        use kfind_search::{SearchLine, SearchLineKind};

        struct CheckedWriter<'a> {
            remaining: &'a [u8],
        }

        impl Write for CheckedWriter<'_> {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                assert!(bytes.len() <= 16 * 1024, "pager should stream the row");
                assert!(self.remaining.starts_with(bytes));
                self.remaining = &self.remaining[bytes.len()..];
                Ok(bytes.len())
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let marks = "\u{0301}".repeat(96 * 1024);
        let source = format!("a{marks}b");
        let first = 0..1;
        let second = source.len() - 1..source.len();
        let mut batches = MatchBatches::default();
        batches.append(first.clone(), vec![first]).unwrap();
        batches.append(second.clone(), vec![second]).unwrap();
        let content = 0..source.len();
        let mut file = tempfile().unwrap();
        let line = SearchLine {
            kind: SearchLineKind::Match,
            line_number: Some(1),
            absolute_byte_offset: 0,
            source: source.into_bytes().into(),
            matches: Vec::new(),
            query_atom_indices: Vec::new(),
            atom_fragments: Vec::new(),
            evidence: Vec::new(),
        };
        batches
            .finish(&mut file, &line, content, String::new(), false, true)
            .unwrap();

        let mut document = Document::open(file).unwrap();
        let layout = document.layout(10).unwrap();
        let row = layout.row(0).unwrap();
        let expected =
            format!("{HIGHLIGHT_START}a{HIGHLIGHT_END}{marks}{HIGHLIGHT_START}b{HIGHLIGHT_END}");
        let mut viewport = CheckedWriter {
            remaining: expected.as_bytes(),
        };
        document.write_row(&mut viewport, row, 10).unwrap();
        assert!(viewport.remaining.is_empty());
        let mut fallback = CheckedWriter {
            remaining: expected.as_bytes(),
        };
        document.write_full_row(&mut fallback, 0).unwrap();
        assert!(fallback.remaining.is_empty());
    }

    fn match_line(content: &str, spans: &[(usize, usize)]) -> MatchLine {
        MatchLine {
            content: content.to_owned(),
            prefixes: spans
                .iter()
                .enumerate()
                .map(|(index, _)| format!("sample.txt:1:{}: ", index + 1))
                .collect(),
            matches: spans
                .iter()
                .map(|&(start, end)| PagerMatch {
                    span: ColumnRange::new(start, end),
                    tokens: vec![ColumnRange::new(start, end)],
                })
                .collect(),
            color: true,
        }
    }

    fn document(bytes: &[u8]) -> Document {
        let mut file = tempfile().unwrap();
        file.write_all(bytes).unwrap();
        file.seek(SeekFrom::Start(0)).unwrap();
        Document::open(file).unwrap()
    }

    fn visible(text: &str) -> String {
        text.replace(HIGHLIGHT_START, "").replace(HIGHLIGHT_END, "")
    }

    #[test]
    fn document_indexes_plain_and_structured_lines() {
        let expected = match_line("before MATCH after", &[(7, 12)]);
        let mut bytes = b"query: test\n".to_vec();
        write_match_line(&mut bytes, &expected).unwrap();
        let mut document = document(&bytes);

        assert_eq!(document.source_count(), 2);
        assert_eq!(document.full_row(0).unwrap(), "query: test");
        assert_eq!(
            visible(&document.full_row(1).unwrap()),
            "sample.txt:1:1: before MATCH after"
        );
    }

    #[test]
    fn document_refresh_indexes_only_complete_appended_lines() {
        let file = NamedTempFile::new().unwrap();
        let mut writer = file.reopen().unwrap();
        let mut document = Document::open(file.reopen().unwrap()).unwrap();

        writer.write_all(b"first").unwrap();
        writer.flush().unwrap();
        assert_eq!(document.refresh().unwrap(), 0..0);

        writer.write_all(b" line\nsecond line\n").unwrap();
        writer.flush().unwrap();
        let appended = document.refresh().unwrap();

        assert_eq!(appended, 0..2);
        assert_eq!(document.full_row(0).unwrap(), "first line");
        assert_eq!(document.full_row(1).unwrap(), "second line");
        assert_eq!(document.refresh().unwrap(), 2..2);
    }

    #[test]
    fn a_truncated_source_line_expands_to_one_row_per_match() {
        let line = match_line(
            "aaaaaaaaaaFIRSTbbbbbbbbbbbbbbbbbbbbSECONDcccccccccc",
            &[(10, 15), (35, 41)],
        );
        let layout = match_layout(&line, 28);
        let first = layout.row(0).unwrap();
        let second = layout.row(1).unwrap();

        assert!(layout.truncated);
        assert_eq!(layout.len(), 2);
        assert!(visible(&render_match_row(&line, first.target, 28).unwrap()).contains("FIRST"));
        assert!(visible(&render_match_row(&line, second.target, 28).unwrap()).contains("SECOND"));
        assert_eq!(first.target, Some(0));
        assert_eq!(second.target, Some(1));
    }

    #[test]
    fn resize_collapses_and_expands_match_rows() {
        let line = match_line(
            "aaaaaaaaaaFIRSTbbbbbbbbbbbbbbbbbbbbSECONDcccccccccc",
            &[(10, 15), (35, 41)],
        );
        let mut bytes = Vec::new();
        write_match_line(&mut bytes, &line).unwrap();
        let mut document = document(&bytes);

        let narrow = document.layout(28).unwrap();
        let wide = document.layout(100).unwrap();

        assert_eq!(narrow.len(), 2);
        assert_eq!(wide.len(), 1);
        assert!(!wide.truncated);
        assert_eq!(wide.locate(narrow.row(1).unwrap()), 0);
    }

    #[test]
    fn target_position_uses_ratio_with_a_twenty_percent_margin() {
        let content = format!("{}MATCH{}", "a".repeat(10), "b".repeat(90));
        let line = match_line(&content, &[(10, 15)]);
        let layout = match_layout(&line, 40);
        let text = visible(&render_match_row(&line, layout.row(0).unwrap().target, 40).unwrap());
        let content = text.split_once(": ").unwrap().1;
        let target_column = display_width(content.split("MATCH").next().unwrap());

        assert!(content.starts_with("…"));
        assert!(content.ends_with("…"));
        assert!(target_column >= 4, "target column was {target_column}");
        assert!(target_column <= 19, "target column was {target_column}");
    }

    #[test]
    fn long_prefix_is_left_truncated_before_match_content() {
        let mut line = match_line("left MATCH right and more text", &[(5, 10)]);
        line.prefixes[0] = "/a/very/long/path/to/sample.txt:99:12: ".to_owned();
        let layout = match_layout(&line, 30);
        let text = visible(&render_match_row(&line, layout.row(0).unwrap().target, 30).unwrap());

        assert!(text.starts_with('…'));
        assert!(text.contains("MATCH"));
        assert!(display_width(&text) <= 30);
    }

    #[test]
    fn plain_lines_keep_the_start_and_truncate_the_end() {
        let mut document = document(b"0123456789\n");
        let layout = document.layout(6).unwrap();

        assert_eq!(
            document.render_row(layout.row(0).unwrap(), 6).unwrap(),
            "01234…"
        );
    }

    #[test]
    fn column_slicing_counts_wide_korean_characters() {
        let line = match_line("앞앞MATCH뒤뒤뒤뒤뒤", &[(4, 9)]);
        let layout = match_layout(&line, 15);
        let text = visible(&render_match_row(&line, layout.row(0).unwrap().target, 15).unwrap());

        assert!(text.contains("MATCH"));
        assert!(display_width(&text) <= 15);
    }
}
