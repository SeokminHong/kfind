use std::borrow::Cow;
use std::io::{self, Write};
use std::ops::Range;
use std::path::Path;

use super::source::{content_range, visit_utf8};
use super::{OutputOptions, ResolvedColor, explain};
use kfind_query::QueryPlan;
use kfind_search::{FileSearchResult, RecordSource, SearchLine, SearchLineKind, SearchRecord};

mod batches;

pub(super) use self::batches::MatchBatches;

const MATCH_COLOR: &[u8] = b"\x1b[1;31m";
const RESET_COLOR: &[u8] = b"\x1b[0m";

pub(super) fn write_record(
    writer: &mut impl Write,
    path: &Path,
    record: &SearchRecord,
    plan: &QueryPlan,
    options: OutputOptions,
) -> io::Result<()> {
    match record {
        SearchRecord::ContextBreak => writer.write_all(b"--\n"),
        SearchRecord::Line(line) => {
            write_line(writer, path, line, options)?;
            if options.explain_match && line.kind == SearchLineKind::Match {
                explain::write_match_explanations(writer, line, plan, options.language)?;
            }
            Ok(())
        }
        SearchRecord::MatchBatch(_) => Err(io::Error::other(
            "match batch requires an open record consumer",
        )),
    }
}

pub(super) fn write_count(
    writer: &mut impl Write,
    result: &FileSearchResult,
    with_filename: bool,
) -> io::Result<()> {
    if with_filename {
        write_safe_bytes(writer, &path_bytes(&result.path))?;
        writer.write_all(b":")?;
    }
    writeln!(writer, "{}", result.matching_lines)
}

pub(super) fn write_filename_if_matched(
    writer: &mut impl Write,
    result: &FileSearchResult,
) -> io::Result<()> {
    if result.has_match() {
        write_safe_bytes(writer, &path_bytes(&result.path))?;
        writer.write_all(b"\n")?;
    }
    Ok(())
}

fn write_line(
    writer: &mut impl Write,
    path: &Path,
    line: &SearchLine,
    options: OutputOptions,
) -> io::Result<()> {
    let is_match = line.kind == SearchLineKind::Match;

    let delimiter = if is_match { b':' } else { b'-' };
    write_prefix(
        writer,
        path,
        line,
        options,
        delimiter,
        line.matches.first().map(|matched| matched.span.start),
    )?;
    let content = content_range(&line.source)?;
    if is_match && options.color == ResolvedColor::Enabled {
        let mut cursor = 0;
        for range in token_ranges(line, content.end) {
            write_safe_source(writer, &line.source, cursor..range.start)?;
            writer.write_all(MATCH_COLOR)?;
            cursor = range.end;
            write_safe_source(writer, &line.source, range)?;
            writer.write_all(RESET_COLOR)?;
        }
        write_safe_source(writer, &line.source, cursor..content.end)?;
    } else {
        write_safe_source(writer, &line.source, content)?;
    }
    writer.write_all(b"\n")
}

fn write_prefix(
    writer: &mut impl Write,
    path: &Path,
    line: &SearchLine,
    options: OutputOptions,
    delimiter: u8,
    match_start: Option<usize>,
) -> io::Result<()> {
    let mut has_prefix = false;

    if options.with_filename() {
        write_safe_bytes(writer, &path_bytes(path))?;
        writer.write_all(&[delimiter])?;
        has_prefix = true;
    }

    if options.line_number || options.column {
        match line.line_number {
            Some(number) => write!(writer, "{number}")?,
            None => writer.write_all(b"?")?,
        }
        writer.write_all(&[delimiter])?;
        has_prefix = true;
    }

    if options.column && line.kind == SearchLineKind::Match {
        match match_start
            .map(|start| scalar_column(line, start))
            .transpose()?
            .flatten()
        {
            Some(column) => write!(writer, "{column}")?,
            None => writer.write_all(b"?")?,
        }
        writer.write_all(&[delimiter])?;
        has_prefix = true;
    }

    if has_prefix {
        writer.write_all(b" ")?;
    }
    Ok(())
}

pub(super) fn first_scalar_column(line: &SearchLine) -> io::Result<Option<usize>> {
    match line.matches.first() {
        Some(matched) => scalar_column(line, matched.span.start),
        None => Ok(None),
    }
}

pub(super) fn scalar_column(line: &SearchLine, start: usize) -> io::Result<Option<usize>> {
    if start > line.source.len() {
        return Ok(None);
    }
    let mut column = Some(1);
    visit_utf8(&line.source, 0..start, |part| {
        column = column
            .zip(part.ok())
            .map(|(count, text)| count + text.chars().count());
        Ok(())
    })?;
    Ok(column)
}

pub(super) fn safe_character(character: char) -> String {
    match character {
        '\n' => "\\n".to_owned(),
        '\r' => "\\r".to_owned(),
        '\t' => "\\t".to_owned(),
        character if character.is_control() => format!("\\u{{{:04X}}}", character as u32),
        character => character.to_string(),
    }
}

pub(super) fn append_pager_matches(
    batches: &mut super::pager::MatchBatches,
    line: &SearchLine,
) -> io::Result<()> {
    for (index, matched) in line.matches.iter().enumerate() {
        let tokens = matched
            .atoms
            .iter()
            .enumerate()
            .flat_map(|(position, atom)| source_tokens(line, index, position, &atom.token))
            .cloned()
            .collect();
        batches.append(matched.span.clone(), tokens)?;
    }
    Ok(())
}

pub(super) fn finish_pager_line(
    batches: super::pager::MatchBatches,
    writer: &mut impl Write,
    path: &Path,
    line: &SearchLine,
    options: OutputOptions,
) -> io::Result<()> {
    let mut prefix = Vec::new();
    let is_match = line.kind == SearchLineKind::Match;
    let delimiter = if is_match { b':' } else { b'-' };
    let prefix_options = OutputOptions {
        column: false,
        line_number: options.line_number || options.column,
        ..options
    };
    write_prefix(&mut prefix, path, line, prefix_options, delimiter, None)?;
    batches.finish(
        writer,
        line,
        content_range(&line.source)?,
        String::from_utf8(prefix).map_err(io::Error::other)?,
        is_match && options.column,
        is_match && options.color == ResolvedColor::Enabled,
    )
}

fn token_ranges(line: &SearchLine, content_len: usize) -> Vec<Range<usize>> {
    let mut ranges = line
        .matches
        .iter()
        .enumerate()
        .flat_map(|(index, matched)| {
            matched
                .atoms
                .iter()
                .enumerate()
                .flat_map(move |(position, atom)| source_tokens(line, index, position, &atom.token))
        })
        .filter(|token| token.start < token.end && token.end <= content_len)
        .cloned()
        .collect::<Vec<_>>();
    ranges.sort_by_key(|range| (range.start, range.end));

    let mut merged = Vec::<Range<usize>>::new();
    for range in ranges {
        if merged
            .last()
            .is_some_and(|previous| range.start <= previous.end)
        {
            let previous = merged.last_mut().expect("the previous range exists");
            previous.end = previous.end.max(range.end);
        } else {
            merged.push(range);
        }
    }
    merged
}

fn source_tokens<'a>(
    line: &'a SearchLine,
    matched: usize,
    atom: usize,
    token: &'a Range<usize>,
) -> &'a [Range<usize>] {
    line.atom_fragments
        .get(matched)
        .and_then(|atoms| atoms.get(atom))
        .filter(|parts| !parts.token.is_empty())
        .map_or(std::slice::from_ref(token), |parts| parts.token.as_slice())
}

pub(super) fn write_safe_source(
    writer: &mut impl Write,
    source: &RecordSource,
    range: Range<usize>,
) -> io::Result<()> {
    visit_utf8(source, range, |part| match part {
        Ok(text) => write_safe_text(writer, text),
        Err(bytes) => write_safe_bytes(writer, bytes),
    })
}

pub(super) fn write_safe_bytes(writer: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    let mut remaining = bytes;
    while !remaining.is_empty() {
        match std::str::from_utf8(remaining) {
            Ok(text) => {
                write_safe_text(writer, text)?;
                break;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                if valid > 0 {
                    let text = std::str::from_utf8(&remaining[..valid])
                        .expect("valid_up_to always identifies valid UTF-8");
                    write_safe_text(writer, text)?;
                }
                let invalid_len = error.error_len().unwrap_or(remaining.len() - valid);
                for byte in &remaining[valid..valid + invalid_len] {
                    write!(writer, "\\x{byte:02X}")?;
                }
                remaining = &remaining[valid + invalid_len..];
            }
        }
    }
    Ok(())
}

fn write_safe_text(writer: &mut impl Write, text: &str) -> io::Result<()> {
    for character in text.chars() {
        match character {
            '\n' => writer.write_all(b"\\n")?,
            '\r' => writer.write_all(b"\\r")?,
            '\t' => writer.write_all(b"\\t")?,
            character if character.is_control() => {
                write!(writer, "\\u{{{:04X}}}", character as u32)?;
            }
            character => write!(writer, "{character}")?,
        }
    }
    Ok(())
}

#[cfg(unix)]
pub(super) fn path_bytes(path: &Path) -> Cow<'_, [u8]> {
    use std::os::unix::ffi::OsStrExt;

    Cow::Borrowed(path.as_os_str().as_bytes())
}

#[cfg(not(unix))]
pub(super) fn path_bytes(path: &Path) -> Cow<'_, [u8]> {
    Cow::Owned(path.to_string_lossy().into_owned().into_bytes())
}
