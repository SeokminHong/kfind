use std::cell::Cell;
use std::ops::{ControlFlow, Range};

use pulldown_cmark::{BrokenLink, Event, LinkType, Options, Parser, RefDefs, Tag, TagEnd};

use super::sentence::SentenceText;
use super::{LogicalRegion, RegionBuilder};

mod chunks;
pub use chunks::RootCodeFence;
pub(super) use chunks::independent_plain_prefix;
pub(super) use chunks::{LocalSyntax, changes_whitespace, local_batches};
pub(super) use chunks::{ends_independent_sentence, independent_blocks, is_independent_line};
pub(super) use chunks::{fenced_block_end, independent_prefix};

const OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS);

enum References<'definitions, 'source> {
    Document,
    Shared(&'definitions RefDefs<'source>),
    DisplayText,
}

pub(super) const DEFAULT_PARSER_WORKSPACE: usize = 16 * 1024 * 1024;

/// Independent source regions may each use the parser's input budget.
pub(super) fn fits_parser_budget(source: &str, line_local: bool, workspace: usize) -> bool {
    if parser_cost_fits(source, workspace) {
        return true;
    }
    line_local
        && (chunks::independent_blocks(source).is_some_and(|mut ranges| {
            ranges.all(|range| parser_cost_fits(&source[range], workspace))
        }) || chunks::blocks_with_references(source, workspace).is_some_and(|blocks| {
            blocks
                .ranges(source)
                .all(|range| parser_cost_fits(&source[range], blocks.remaining))
                && Parser::new_ext(&blocks.definitions, OPTIONS)
                    .next()
                    .is_none()
        }))
}

fn parser_cost_fits(source: &str, limit: usize) -> bool {
    source.len() <= limit / SOURCE_BYTE_COST && parser_cost(source) <= limit
}

pub(super) fn accepts_inline_destination(
    source: &str,
    placeholder: usize,
    workspace: usize,
) -> bool {
    parser_cost_fits(source, workspace)
        && Parser::new_ext(source, OPTIONS)
            .into_offset_iter()
            .any(|(event, range)| {
                let destination = match event {
                    Event::Start(
                        Tag::Link {
                            link_type: LinkType::Inline,
                            dest_url,
                            ..
                        }
                        | Tag::Image {
                            link_type: LinkType::Inline,
                            dest_url,
                            ..
                        },
                    ) => dest_url,
                    _ => return false,
                };
                destination.as_ref() == "x" && range.contains(&placeholder)
            })
}

const SOURCE_BYTE_COST: usize = 4;
const STRUCTURAL_BYTE_COST: usize = 128;

pub(super) fn parser_cost(source: &str) -> usize {
    // Delimiters can create parser nodes, delimiter stacks, and projection
    // runs. Their cost includes arena capacity growth and coordinate storage.
    let delimiters = source
        .bytes()
        .filter(|&byte| is_structural_byte(byte))
        .count();
    source
        .len()
        .saturating_mul(SOURCE_BYTE_COST)
        .saturating_add(delimiters.saturating_mul(STRUCTURAL_BYTE_COST))
}

fn is_structural_byte(byte: u8) -> bool {
    matches!(
        byte,
        b'\n'
            | b'*'
            | b'_'
            | b'~'
            | b'['
            | b']'
            | b'<'
            | b'>'
            | b'!'
            | b'`'
            | b'&'
            | b'\\'
            | b'|'
            | b'#'
            | b'-'
            | b'+'
            | b'='
            | b')'
            | b'.'
    )
}

fn parser_prefix(source: &str, workspace: usize) -> usize {
    let mut remaining = workspace;
    for (at, byte) in source.bytes().enumerate() {
        let cost = SOURCE_BYTE_COST + usize::from(is_structural_byte(byte)) * STRUCTURAL_BYTE_COST;
        let Some(next) = remaining.checked_sub(cost) else {
            return source.floor_char_boundary(at);
        };
        remaining = next;
    }
    source.len()
}

pub(super) fn visit_regions<B>(
    source: &str,
    line_local: bool,
    preserve_plain_lines: bool,
    workspace: usize,
    emit: &mut dyn FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    if line_local {
        if let Some(chunks) = chunks::independent_blocks(source) {
            for range in chunks {
                visit(
                    &source[range.clone()],
                    References::Document,
                    preserve_plain_lines,
                    &mut |mut region| {
                        region.shift_source(range.start);
                        emit(region)
                    },
                )?;
            }
            return ControlFlow::Continue(());
        }
        if let Some(blocks) = chunks::blocks_with_references(source, workspace)
            && blocks
                .ranges(source)
                .all(|range| parser_cost_fits(&source[range], blocks.remaining))
        {
            let mut definitions = Parser::new_ext(&blocks.definitions, OPTIONS);
            if definitions.next().is_none() {
                let definitions = definitions.reference_definitions();
                for range in blocks.ranges(source) {
                    visit(
                        &source[range.clone()],
                        References::Shared(definitions),
                        preserve_plain_lines,
                        &mut |mut region| {
                            region.shift_source(range.start);
                            emit(region)
                        },
                    )?;
                }
                return ControlFlow::Continue(());
            }
        }
    }
    visit(source, References::Document, preserve_plain_lines, emit)
}

fn visit<'source, B>(
    source: &'source str,
    references: References<'_, 'source>,
    preserve_plain_lines: bool,
    visit: &mut dyn FnMut(LogicalRegion<'source>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    let parser = Parser::new_with_broken_link_callback(
        source,
        OPTIONS,
        Some(|link: BrokenLink<'source>| match references {
            References::Document => None,
            References::Shared(definitions) => definitions.get(&link.reference).map(|definition| {
                (
                    definition.dest.clone(),
                    definition.title.clone().unwrap_or_else(|| "".into()),
                )
            }),
            References::DisplayText => {
                // The explicit label is sufficient to identify the display text.
                matches!(link.link_type, LinkType::Reference | LinkType::Collapsed)
                    .then(|| ("".into(), "".into()))
            }
        }),
    )
    .into_offset_iter();
    visit_events(source, parser, preserve_plain_lines, visit)
}

pub(super) fn visit_local<B>(
    source: &str,
    syntax: LocalSyntax,
    preserve_plain_lines: bool,
    reference_definitions_absent: bool,
    mut emit: &mut dyn FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    match syntax {
        LocalSyntax::Markdown => {
            let references = if reference_definitions_absent {
                References::Document
            } else {
                References::DisplayText
            };
            visit(source, references, preserve_plain_lines, emit)
        }
        LocalSyntax::Code { indentation } => {
            let mut region = RegionBuilder::new(source);
            visit_code_lines(&mut region, 0..source.len(), indentation, &mut emit)?;
            region.flush(&mut emit)
        }
        LocalSyntax::Hidden => ControlFlow::Continue(()),
    }
}

/// Checks whether a locally parsed region has everything it needs for search.
/// A blank line at a root restart point closes the visible paragraph, and
/// reference destinations affect display only when a reference fails to resolve.
pub(super) fn local_search_is_complete(
    source: &str,
    range: &Range<usize>,
    syntax: LocalSyntax,
    preserve_plain_lines: bool,
    reference_definitions_absent: bool,
    workspace: usize,
) -> bool {
    if !matches!(syntax, LocalSyntax::Markdown) {
        return false;
    }
    let body = &source[range.clone()];
    let rest = &source[range.end..];
    if range.start < range.end
        && (SentenceText::independent_plain_prefix(&source[range.start..], body.len())
            == body.len()
            || chunks::independent_inline_prefix_within(&source[range.start..], body.len())
                == body.len())
    {
        return true;
    }
    // A root definition at the checkpoint must remain visible to the parser.
    // An open code or HTML block can consume it despite the physical blank line.
    const LABEL: &str = "kfind-region-checkpoint";
    const CHECKPOINT: &str = "[kfind-region-checkpoint]: /\n";
    let checkpoint = if rest.is_empty() {
        None
    } else {
        if !body.ends_with('\n')
            || !body
                .lines()
                .next_back()
                .is_some_and(|line| line.trim_matches([' ', '\t']).is_empty())
            || rest.starts_with([' ', '\t'])
            || body
                .as_bytes()
                .windows(LABEL.len())
                .any(|window| window.eq_ignore_ascii_case(LABEL.as_bytes()))
        {
            return false;
        }
        if !parser_cost_fits(
            body,
            workspace.saturating_sub(parser_cost(CHECKPOINT) + body.len()),
        ) {
            return false;
        }
        Some(format!("{body}{CHECKPOINT}"))
    };
    if !parser_cost_fits(checkpoint.as_deref().unwrap_or(body), workspace) {
        return false;
    }
    let missing_link = Cell::new(false);
    let parser = Parser::new_with_broken_link_callback(
        checkpoint.as_deref().unwrap_or(body),
        OPTIONS,
        Some(|_: BrokenLink<'_>| {
            missing_link.set(true);
            None
        }),
    );
    if checkpoint.is_some()
        && !parser
            .reference_definitions()
            .get(LABEL)
            .is_some_and(|definition| definition.span.start == body.len())
    {
        return false;
    }
    let content_end = body.trim_ascii_end().len();
    let mut trailing_list = false;
    if parser.into_offset_iter().any(|(event, span)| {
        if !preserve_plain_lines || checkpoint.is_none() {
            return false;
        }
        // A later item can change the last list's paragraph events.
        // A closed root paragraph or earlier list cannot continue past the checkpoint.
        match event {
            Event::Start(Tag::List(_)) if span.end >= content_end && span.start < content_end => {
                trailing_list = true;
                false
            }
            Event::SoftBreak | Event::HardBreak => trailing_list,
            _ => false,
        }
    }) {
        return false;
    }
    reference_definitions_absent || !missing_link.get()
}

pub(super) fn independent_local_prefix(
    source: &str,
    preserve_plain_lines: bool,
    reference_definitions_absent: bool,
    workspace: usize,
) -> usize {
    let mut end = chunks::local_batch_len(source);
    if end == source.len() || source[end..].starts_with([' ', '\t']) {
        // A restart needs lookahead. An indented next line can also extend
        // a container, so use an earlier root checkpoint in either case.
        let mut boundary = end;
        end = source[..end]
            .split_inclusive('\n')
            .rev()
            .find_map(|line| {
                let end = boundary;
                boundary -= line.len();
                (end < source.len()
                    && !source[end..].starts_with([' ', '\t'])
                    && line.ends_with('\n')
                    && line.trim_matches([' ', '\t', '\r', '\n']).is_empty())
                .then_some(end)
            })
            .unwrap_or(0);
    }
    if end > 0
        && end < source.len()
        && local_search_is_complete(
            source,
            &(0..end),
            LocalSyntax::Markdown,
            preserve_plain_lines,
            reference_definitions_absent,
            workspace,
        )
    {
        end
    } else {
        0
    }
}

pub(super) fn independent_inline_prefix(source: &str, workspace: usize) -> usize {
    let end = source.floor_char_boundary(source.len().min(64 * 1024));
    let allowed = parser_prefix(&source[..end], workspace);
    chunks::independent_inline_prefix_within(source, allowed)
}

fn visit_code_lines<'source, B>(
    region: &mut RegionBuilder<'source>,
    range: Range<usize>,
    indentation: usize,
    mut visit: impl FnMut(LogicalRegion<'source>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    let mut start = range.start;
    for line in region.slice(range).split_inclusive('\n') {
        let end = start + line.len();
        let margin = line
            .bytes()
            .take(indentation)
            .take_while(|byte| *byte == b' ')
            .count();
        region.source(start + margin..end);
        if line.ends_with('\n') {
            region.flush(&mut visit)?;
        }
        start = end;
    }
    ControlFlow::Continue(())
}

fn visit_events<'source, B>(
    source: &'source str,
    events: impl IntoIterator<Item = (Event<'source>, Range<usize>)>,
    preserve_plain_lines: bool,
    mut visit: impl FnMut(LogicalRegion<'source>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    let mut region = RegionBuilder::new(source);
    let mut sentence = SentenceText::default();
    let mut code_block = false;
    let mut join_line_breaks = true;
    for (event, range) in events {
        match event {
            Event::Start(Tag::Paragraph) => {
                region.flush(&mut visit)?;
                sentence = SentenceText::default();
                join_line_breaks = !preserve_plain_lines
                    || source[range].contains(['*', '_', '~', '[', '`', '&', '<', '\\']);
            }
            Event::End(TagEnd::Paragraph) => {
                region.flush(&mut visit)?;
                sentence = SentenceText::default();
                join_line_breaks = true;
            }
            Event::Start(Tag::CodeBlock(_)) => {
                region.flush(&mut visit)?;
                sentence = SentenceText::default();
                code_block = true;
            }
            Event::End(TagEnd::CodeBlock) => {
                region.flush(&mut visit)?;
                code_block = false;
            }
            Event::Start(
                Tag::Emphasis
                | Tag::Strong
                | Tag::Strikethrough
                | Tag::Link { .. }
                | Tag::Image { .. },
            )
            | Event::End(
                TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::Image,
            )
            | Event::TaskListMarker(_) => {}
            Event::Text(_) if code_block => {
                visit_code_lines(&mut region, range, 0, &mut visit)?;
            }
            Event::Text(text) => {
                let raw = &source[range.clone()];
                if raw == text.as_ref() {
                    sentence.source(&mut region, range);
                } else if raw.strip_prefix('\\') == Some(text.as_ref()) {
                    sentence.source(&mut region, range.start + 1..range.end);
                } else {
                    sentence.replacement(&mut region, range, text.as_ref());
                }
            }
            Event::Code(_) => {
                sentence = SentenceText::default();
                let raw = &source[range.clone()];
                let fence = raw.bytes().take_while(|byte| *byte == b'`').count();
                let mut body = range.start + fence..range.end - fence;
                let content = &source[body.clone()];
                if content.starts_with([' ', '\r', '\n'])
                    && content.ends_with([' ', '\r', '\n'])
                    && !content.chars().all(char::is_whitespace)
                {
                    body.start += if content.starts_with("\r\n") { 2 } else { 1 };
                    body.end -= if content.ends_with("\r\n") { 2 } else { 1 };
                }
                region.source(body);
            }
            Event::SoftBreak | Event::HardBreak if join_line_breaks => {
                sentence.line_break(&mut region, range);
            }
            Event::InlineHtml(html) if html.starts_with("<!--") => {
                region.flush(&mut visit)?;
                sentence = SentenceText::default();
            }
            Event::InlineHtml(html) => {
                let name = html
                    .trim_start_matches(['<', '/'])
                    .split([' ', '\t', '\r', '\n', '/', '>'])
                    .next();
                if let Some(name) = name {
                    if name.eq_ignore_ascii_case("br") {
                        sentence.line_break(&mut region, range);
                    } else if [
                        "div", "p", "section", "article", "header", "footer", "ul", "ol", "li",
                        "table", "tr", "td", "th", "pre", "hr", "h1", "h2", "h3", "h4", "h5", "h6",
                    ]
                    .iter()
                    .any(|tag| name.eq_ignore_ascii_case(tag))
                    {
                        region.flush(&mut visit)?;
                        sentence = SentenceText::default();
                    }
                }
            }
            _ => {
                region.flush(&mut visit)?;
                sentence = SentenceText::default();
            }
        }
    }
    region.flush(&mut visit)
}

#[cfg(test)]
mod completion_tests {
    use super::DEFAULT_PARSER_WORKSPACE;
    use super::{
        LocalSyntax, independent_local_prefix, independent_plain_prefix, local_search_is_complete,
    };

    #[test]
    fn indented_lookahead_keeps_the_previous_root_checkpoint() {
        let root = "# 제목\n본문을 이어 쓴다.\n\n";
        let list = "- 목록입니다.\n\n";
        for indent in [" ", "    ", "\t"] {
            for tail in ["", &"계속되는 내용 ".repeat(8_000)] {
                let source = format!("{root}{list}{indent}이어서 들여쓴 문단 {tail}");
                assert_eq!(
                    independent_local_prefix(&source, true, false, DEFAULT_PARSER_WORKSPACE),
                    root.len(),
                );
            }
        }
        let source = format!("{root}{list}다음 문단");
        assert_eq!(
            independent_local_prefix(&source, true, false, DEFAULT_PARSER_WORKSPACE),
            root.len() + list.len(),
        );
        let source = format!("```md\n{root}{list}    아직 열린 코드");
        assert_eq!(
            independent_local_prefix(&source, true, false, DEFAULT_PARSER_WORKSPACE),
            0,
        );
    }

    #[test]
    fn plain_sentence_restart_can_precede_local_markup() {
        for sentence in [
            "Something happened!\t",
            "사용자가 입력을 검증했다.”\u{a0} ",
            "감사합니다. ",
        ] {
            let body = sentence.repeat(2_000);
            let source = format!("{body}이어서 **검색**한다.");
            let end = independent_plain_prefix(&source);
            assert!(end != 0 && end <= body.len(), "{end}");
            assert!(local_search_is_complete(
                &source,
                &(0..end),
                LocalSyntax::Markdown,
                false,
                false,
                DEFAULT_PARSER_WORKSPACE,
            ));
        }

        for source in [
            "    코드 블록이다. 이어진다.",
            "앞에서 `구분자를 열었다. 이어진다.",
            "이것은 *강조가 끝나지 않았다. 이어진다.",
            "괄호 안의 단어(foo.bar)다",
            "중간에는 마침표가 없다",
        ] {
            assert_eq!(independent_plain_prefix(source), 0, "{source}");
        }
    }

    #[test]
    fn blank_lines_require_a_root_restart_and_resolved_links() {
        let body = "- [ ] **사용자** [문서][entry]\n> `본문`\n\n[entry]: /guide\n\n";
        let rest = "- 다음 항목\n";
        for (body, rest, expected) in [
            (body, rest, true),
            ("[문서][entry]\n\n", "[entry]: /guide\n", false),
            ("```md\n[문서][entry]\n\n", "```\n", false),
            ("<!--\n본문\n\n", "-->\n", false),
            (body, "  이전 항목의 문단\n", false),
        ] {
            let source = format!("{body}{rest}");
            assert_eq!(
                local_search_is_complete(
                    &source,
                    &(0..body.len()),
                    LocalSyntax::Markdown,
                    true,
                    false,
                    DEFAULT_PARSER_WORKSPACE
                ),
                expected,
                "{source}"
            );
        }
    }
}
