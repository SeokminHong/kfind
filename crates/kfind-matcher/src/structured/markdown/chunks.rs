use std::ops::Range;

const TARGET_BLOCK_BYTES: usize = 64 * 1024;

pub(in super::super) fn independent_prefix(source: &str, plain: bool) -> usize {
    let mut cut = 0;
    let mut end = 0;
    for line in source.split_inclusive('\n') {
        let Some(line) = line.strip_suffix('\n') else {
            break;
        };
        let body = line.strip_suffix('\r').unwrap_or(line);
        if body.starts_with("//") || body.starts_with("/*") || !is_independent_line(body) {
            break;
        }
        if plain {
            // An unhinted prefix can be followed by Markdown. These physical
            // lines would have the same searchable text and boundaries there.
            let sentence = body
                .trim_end()
                .trim_end_matches(super::super::sentence::STOPS);
            if body.contains('*')
                || changes_whitespace(body)
                || sentence.contains(super::super::sentence::STOPS)
                || !sentence.is_empty() && !ends_independent_sentence(body)
            {
                break;
            }
        }
        end += line.len() + 1;
        if ends_independent_sentence(body) {
            cut = end;
        }
    }
    cut
}

pub(in super::super) fn changes_whitespace(line: &str) -> bool {
    line.as_bytes().windows(2).any(|pair| pair == b"  ")
        || line.chars().any(|ch| ch != ' ' && ch.is_whitespace())
}

#[derive(Clone, Copy, Debug)]
pub(in super::super) enum LocalSyntax {
    Markdown,
    Code { indentation: usize },
    Hidden,
}

#[derive(Clone, Copy)]
enum Block {
    Code(RootCodeFence),
    HtmlComment,
}

impl Block {
    fn open(line: &str) -> Option<Self> {
        if let Some((fence, rest)) = RootCodeFence::parse(line)
            && (fence.marker == b'~' || !rest.contains('`'))
        {
            return Some(Self::Code(fence));
        }
        let trimmed = line.trim_start_matches(' ');
        if line.len() - trimmed.len() <= 3
            && let Some(rest) = trimmed.strip_prefix("<!--")
            && !rest.contains("-->")
        {
            return Some(Self::HtmlComment);
        }
        None
    }

    fn closes(self, line: &str) -> bool {
        match self {
            Self::Code(open) => RootCodeFence::parse(line).is_some_and(|(close, rest)| {
                open.marker == close.marker
                    && open.width <= close.width
                    && rest.trim_matches([' ', '\t', '\r', '\n']).is_empty()
            }),
            Self::HtmlComment => line.contains("-->"),
        }
    }

    fn syntax(self) -> LocalSyntax {
        match self {
            Self::Code(fence) => LocalSyntax::Code {
                indentation: fence.indentation,
            },
            Self::HtmlComment => LocalSyntax::Hidden,
        }
    }
}

#[derive(Clone, Copy)]
pub struct RootCodeFence {
    marker: u8,
    width: usize,
    indentation: usize,
}

impl RootCodeFence {
    fn parse(line: &str) -> Option<(Self, &str)> {
        let trimmed = line.trim_start_matches(' ');
        let indentation = line.len() - trimmed.len();
        let marker = *trimmed.as_bytes().first()?;
        if indentation > 3 || !matches!(marker, b'`' | b'~') {
            return None;
        }
        let width = trimmed.bytes().take_while(|&byte| byte == marker).count();
        (width >= 3).then(|| {
            (
                Self {
                    marker,
                    width,
                    indentation,
                },
                &trimmed[width..],
            )
        })
    }

    /// Identifies an opening fence at a Markdown root restart point.
    #[must_use]
    pub fn opening_prefix(source: &str, more: bool) -> Option<(usize, Self)> {
        let content = source.trim_start_matches([' ', '\t', '\r', '\n']);
        let start = source.len() - content.len();
        let line_start = source[..start].rfind('\n').map_or(0, |at| at + 1);
        let line = source[line_start..].split_inclusive('\n').next()?;
        if more && !line.ends_with('\n') {
            return None;
        }
        let Block::Code(fence) = Block::open(line.trim_end_matches(['\r', '\n']))? else {
            return None;
        };
        Some((line_start + line.len(), fence))
    }

    /// Returns the complete code prefix and the end of a following closing fence.
    #[must_use]
    pub fn body_prefix(self, source: &str, more: bool) -> (usize, Option<usize>) {
        let mut end = 0;
        for line in source.split_inclusive('\n') {
            if more && !line.ends_with('\n') {
                break;
            }
            if Block::Code(self).closes(line) {
                return (end, Some(end + line.len()));
            }
            end += line.len();
        }
        (end, None)
    }

    /// Returns the Markdown indentation removed from each code line.
    #[must_use]
    pub fn indentation(self) -> usize {
        self.indentation
    }
}

pub(in super::super) fn fenced_block_end(source: &str, marker: usize) -> Option<(usize, bool)> {
    let margin_start = marker.saturating_sub(4);
    let margin = &source.as_bytes()[margin_start..marker];
    let line_start = margin
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map(|offset| margin_start + offset + 1)
        .or_else(|| (margin_start == 0).then_some(0))?;
    if !source.as_bytes()[line_start..marker]
        .iter()
        .all(|&byte| byte == b' ')
    {
        return None;
    }
    let mut lines = source[line_start..].split_inclusive('\n');
    let opening = lines.next()?;
    let block @ Block::Code(_) = Block::open(opening.trim_end_matches(['\r', '\n']))? else {
        return None;
    };
    let mut end = line_start + opening.len();
    for line in lines {
        end += line.len();
        if block.closes(line) {
            return Some((end, true));
        }
    }
    Some((source.len(), false))
}

/// Retains root block state across parser windows.
pub(in super::super) fn local_batches(
    source: &str,
    workspace: usize,
) -> impl Iterator<Item = (Range<usize>, LocalSyntax)> + '_ {
    let mut start = 0;
    let mut block: Option<Block> = None;
    std::iter::from_fn(move || {
        loop {
            if start == source.len() {
                return None;
            }
            let tail = &source[start..];
            let end = tail.floor_char_boundary((2 * TARGET_BLOCK_BYTES).min(tail.len()));
            let max = super::parser_prefix(&tail[..end], workspace);
            let sentence_end = block
                .is_none()
                .then(|| independent_inline_prefix_within(tail, max));
            let len = sentence_end
                .filter(|&end| end != 0)
                .unwrap_or_else(|| local_batch_len(tail).min(max));
            let syntax = block.map_or(LocalSyntax::Markdown, Block::syntax);
            let mut line_start = start;
            let mut transition = None;
            for line in source[start..start + len].split_inclusive('\n') {
                let line_end = line_start + line.len();
                let complete = line.ends_with('\n') || line_end == source.len();
                if complete && (line_start == 0 || source.as_bytes()[line_start - 1] == b'\n') {
                    let next = match block {
                        Some(open) => open.closes(line).then_some(None),
                        None => Block::open(line).map(Some),
                    };
                    if let Some(next) = next {
                        transition = Some((line_start, line_end, next));
                        break;
                    }
                }
                line_start = line_end;
            }
            if let Some((end, resume, next_block)) = transition {
                let range = start..end;
                start = resume;
                block = next_block;
                if !range.is_empty() {
                    return Some((range, syntax));
                }
            } else {
                let range = start..start + len;
                start = range.end;
                return Some((range, syntax));
            }
        }
    })
}

pub(in super::super) fn independent_plain_prefix(source: &str) -> usize {
    super::super::sentence::SentenceText::independent_plain_prefix(source, TARGET_BLOCK_BYTES)
}

pub(super) fn independent_inline_prefix_within(source: &str, max: usize) -> usize {
    use super::super::sentence::{STOPS, is_sentence_word};

    // An unindented paragraph with balanced emphasis can restart after a
    // sentence break, with the same logical text on either side of the cut.
    let paragraph_start = |text: &str| {
        text.starts_with(is_sentence_word)
            || text.strip_prefix('*').is_some_and(|body| {
                body.strip_prefix('*')
                    .unwrap_or(body)
                    .starts_with(is_sentence_word)
            })
    };
    if !paragraph_start(source) {
        return 0;
    }
    let window =
        &source[..source.floor_char_boundary(max.min(TARGET_BLOCK_BYTES).min(source.len()))];
    let window = window.split(['\r', '\n']).next().unwrap_or_default();
    let mut boundary = 0;
    let mut segment_start = 0;
    for (at, stop) in window.match_indices(STOPS) {
        let end = at + stop.len();
        let sentence = &source[segment_start..end];
        if !sentence[..sentence.len() - stop.len()].ends_with(is_sentence_word) {
            continue;
        }
        let Some(rest) = source[end..].strip_prefix(' ') else {
            continue;
        };
        if !paragraph_start(rest) {
            continue;
        }
        if !is_independent_line(sentence) {
            break;
        }
        if end >= max {
            break;
        }
        boundary = end + 1;
        segment_start = boundary;
    }
    boundary
}

pub(super) fn local_batch_len(tail: &str) -> usize {
    if tail.len() <= TARGET_BLOCK_BYTES {
        return tail.len();
    }
    let window = &tail[..tail.floor_char_boundary(TARGET_BLOCK_BYTES)];
    let mut line_end = 0;
    let mut paragraph_end = None;
    let mut sentence_end = None;
    for line in window
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
    {
        line_end += line.len();
        if line.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
            paragraph_end = Some(line_end);
        } else if local_sentence_end(line) {
            sentence_end = Some(line_end);
        }
    }
    if let Some(boundary) = paragraph_end {
        // Keep a following definition group with the preceding text. Each line
        // still needs to be confirmed as a definition by the Markdown parser.
        let lookahead_end =
            tail.floor_char_boundary((boundary + TARGET_BLOCK_BYTES).min(tail.len()));
        let mut definitions_end = boundary;
        for line in tail[boundary..lookahead_end].split_inclusive('\n') {
            let Some(body) = line.strip_suffix('\n') else {
                break;
            };
            let body = body.strip_suffix('\r').unwrap_or(body);
            if is_reference_definition(body) {
                definitions_end += line.len();
            } else if definitions_end > boundary && body.trim_matches([' ', '\t']).is_empty() {
                return definitions_end + line.len();
            } else {
                break;
            }
        }
        return boundary;
    }
    if let Some(boundary) = sentence_end {
        return boundary;
    }
    if line_end > 0 {
        // Inspect the following line before cutting a wrapped sentence.
        let lookahead_end =
            tail.floor_char_boundary((line_end + TARGET_BLOCK_BYTES).min(tail.len()));
        let lookahead = &tail[line_end..lookahead_end];
        if let Some(line) = lookahead.split_inclusive('\n').next()
            && (line.ends_with('\n') || line_end + line.len() == tail.len())
            && local_sentence_end(line)
        {
            return line_end + line.len();
        }
        return line_end;
    }
    window
        .char_indices()
        .rev()
        .find_map(|(offset, ch)| ch.is_whitespace().then_some(offset + ch.len_utf8()))
        .unwrap_or(window.len())
}

fn local_sentence_end(line: &str) -> bool {
    ends_independent_sentence(line) && is_independent_line(line.trim_end_matches(['\r', '\n']))
}

/// Batches paragraphs without reference links, block markup, or delimited content spanning lines.
pub(in super::super) fn independent_blocks(
    source: &str,
) -> Option<impl Iterator<Item = Range<usize>> + '_> {
    blocks(source, is_independent_line)
}

pub(super) fn blocks_with_references(source: &str, workspace: usize) -> Option<ReferenceBlocks> {
    if source.len() <= TARGET_BLOCK_BYTES {
        return None;
    }
    distributed_references(source, workspace)
}

pub(super) struct ReferenceBlocks {
    ranges: Vec<Range<usize>>,
    pub(super) definitions: String,
    pub(super) remaining: usize,
}

impl ReferenceBlocks {
    pub(super) fn ranges<'a>(&'a self, source: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        self.ranges.iter().flat_map(|range| {
            block_ranges(&source[range.clone()])
                .map(move |block| range.start + block.start..range.start + block.end)
        })
    }
}

fn distributed_references(source: &str, mut remaining: usize) -> Option<ReferenceBlocks> {
    let mut groups = 0;
    let mut definition_bytes = 0;
    let mut offset = 0;
    let mut start = 0;
    let mut after_blank = true;
    let mut in_definition = false;
    for physical in source.split_inclusive('\n') {
        let line = physical.trim_end_matches(['\r', '\n']);
        let blank = line.trim_matches([' ', '\t']).is_empty();
        let definition = is_reference_definition(line);
        if definition {
            if !in_definition {
                if !after_blank {
                    return None;
                }
                if start < offset {
                    groups += 1;
                }
            }
            remaining = remaining.checked_sub(
                super::parser_cost(line)
                    + super::SOURCE_BYTE_COST
                    + super::STRUCTURAL_BYTE_COST
                    + line.len()
                    + 1,
            )?;
            definition_bytes += line.len() + 1;
            start = offset + physical.len();
        } else if (in_definition && !blank) || !is_independent_reference_line(line) {
            return None;
        }
        offset += physical.len();
        after_blank = blank;
        in_definition = definition;
    }
    if definition_bytes == 0 {
        return None;
    }
    if start < offset {
        groups += 1;
    }
    remaining = remaining.checked_sub(groups * std::mem::size_of::<Range<usize>>())?;
    let mut definitions = String::with_capacity(definition_bytes);
    let mut content = Vec::with_capacity(groups);
    let mut start = 0;
    let mut offset = 0;
    for physical in source.split_inclusive('\n') {
        let line = physical.trim_end_matches(['\r', '\n']);
        if is_reference_definition(line) {
            if start < offset {
                content.push(start..offset);
            }
            definitions.push_str(line);
            definitions.push('\n');
            start = offset + physical.len();
        }
        offset += physical.len();
    }
    if start < offset {
        content.push(start..offset);
    }
    Some(ReferenceBlocks {
        ranges: content,
        definitions,
        remaining,
    })
}

fn blocks(
    source: &str,
    independent_line: impl Fn(&str) -> bool,
) -> Option<impl Iterator<Item = Range<usize>> + '_> {
    if source.len() <= TARGET_BLOCK_BYTES || !source.lines().all(independent_line) {
        return None;
    }

    Some(block_ranges(source))
}

fn block_ranges(source: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut offset = 0;
    let mut start = 0;
    source.split_inclusive('\n').filter_map(move |line| {
        offset += line.len();
        if offset == source.len()
            || offset - start >= TARGET_BLOCK_BYTES && ends_independent_sentence(line)
        {
            let block = start..offset;
            start = offset;
            Some(block)
        } else {
            None
        }
    })
}

fn is_reference_definition(line: &str) -> bool {
    let Some((label, destination)) = line
        .strip_prefix('[')
        .and_then(|line| line.split_once("]:"))
    else {
        return false;
    };
    let destination = destination.trim_matches([' ', '\t']);
    simple_label(label) && !destination.is_empty() && !destination.chars().any(char::is_whitespace)
}

fn simple_label(label: &str) -> bool {
    !label.is_empty()
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn is_independent_reference_line(mut line: &str) -> bool {
    while let Some((before, reference)) = line.split_once('[') {
        let Some((text, rest)) = reference.split_once("][") else {
            return false;
        };
        let Some((label, after)) = rest.split_once(']') else {
            return false;
        };
        // Each bracket pair and emphasis run must close within this physical line.
        if !is_independent_line(before)
            || !is_independent_line(text)
            || text.is_empty()
            || text.contains('[')
            || !simple_label(label)
        {
            return false;
        }
        line = after.trim_start_matches([' ', '\t']);
    }
    is_independent_line(line)
}

pub(in super::super) fn is_independent_line(line: &str) -> bool {
    if line.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
        return true;
    }
    // These constructs can change the parse of earlier lines or open a block.
    if line.starts_with([' ', '\t', '>', '#', '-', '+', '='])
        || line.as_bytes()[0].is_ascii_digit()
        || line.contains([
            '_', '~', '[', ']', '`', '<', '&', '\\', '|', '\r', '\u{feff}',
        ])
    {
        return false;
    }

    let mut remaining = line;
    let mut opening = None;
    while let Some(start) = remaining.find('*') {
        let before = &remaining[..start];
        let run = remaining[start..]
            .bytes()
            .take_while(|byte| *byte == b'*')
            .count();
        remaining = &remaining[start + run..];
        if run > 2 {
            return false;
        }
        match opening.take() {
            Some(open) => {
                if open != run
                    || !before
                        .chars()
                        .next_back()
                        .is_some_and(char::is_alphanumeric)
                {
                    return false;
                }
            }
            None => {
                if !remaining.starts_with(char::is_alphanumeric) {
                    return false;
                }
                opening = Some(run);
            }
        }
    }
    opening.is_none()
}

pub(in super::super) fn ends_independent_sentence(line: &str) -> bool {
    if line.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
        return true;
    }
    let trimmed = line.trim_end();
    let before_stop = trimmed.trim_end_matches(super::super::sentence::STOPS);
    before_stop.len() < trimmed.len()
        && before_stop
            .trim_end_matches('*')
            .chars()
            .next_back()
            .is_some_and(super::super::sentence::is_sentence_word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_definitions_split_only_at_blank_boundaries() {
        let line = "**사용자**의 [입력][entry]을 검증**했다**.\n";
        let content = line.repeat(1_500);
        let source = format!("{content}\n[entry]: /first\n\n{line}\n[ENTRY]: /second\n");
        let blocks = blocks_with_references(&source, 16 * 1024).unwrap();
        assert!(blocks_with_references(&source, 256).is_none());
        assert_eq!(blocks.definitions, "[entry]: /first\n[ENTRY]: /second\n");
        let parts = blocks
            .ranges(&source)
            .map(|range| &source[range])
            .collect::<String>();
        assert_eq!(parts.lines().filter(|body| !body.is_empty()).count(), 1_501);

        let ambiguous = format!("{content}[entry]: /first\n\n{line}");
        assert!(blocks_with_references(&ambiguous, 16 * 1024).is_none());
        let continuation = format!("{content}\n[entry]: /first\n  \"Title\"\n\n{line}");
        assert!(blocks_with_references(&continuation, 16 * 1024).is_none());
    }

    #[test]
    fn balanced_emphasis_before_sentence_stop_can_end_a_block() {
        let line = "🙂 **사용자**의 입력을\t\t검증**했다**.\n";
        let source = line.repeat(2_600);
        let blocks = independent_blocks(&source).unwrap().collect::<Vec<_>>();
        assert!(blocks.len() > 1);
        assert!(
            blocks
                .iter()
                .all(|range| source[range.clone()].ends_with(line))
        );
        assert_eq!(blocks.last().unwrap().end, source.len());
    }
}
