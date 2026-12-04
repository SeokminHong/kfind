use std::ops::{ControlFlow, Range};

use pulldown_cmark::{BrokenLink, Event, LinkType, Options, Parser, RefDefs, Tag, TagEnd};

use super::sentence::SentenceText;
use super::{LogicalRegion, RegionBuilder};

mod chunks;
pub(super) use chunks::independent_prefix;
pub(super) use chunks::{LocalSyntax, changes_whitespace, local_batches};
pub(super) use chunks::{ends_independent_sentence, independent_blocks, is_independent_line};

const OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS);

enum References<'definitions, 'source> {
    Document,
    Shared(&'definitions RefDefs<'source>),
    DisplayText,
}

/// Independent source regions may each use the parser's input budget.
pub(super) fn fits_parser_budget(source: &str, line_local: bool) -> bool {
    const PARSER_INPUT_BYTES: usize = 4 * 1024 * 1024;
    if source.len() <= PARSER_INPUT_BYTES {
        return true;
    }
    line_local
        && (chunks::independent_blocks(source)
            .is_some_and(|mut ranges| ranges.all(|range| range.len() <= PARSER_INPUT_BYTES))
            || chunks::blocks_with_references(source).is_some_and(|(mut ranges, definitions)| {
                definitions.len() <= PARSER_INPUT_BYTES
                    && ranges.all(|range| range.len() <= PARSER_INPUT_BYTES)
                    && Parser::new_ext(&definitions, OPTIONS).next().is_none()
            }))
}

pub(super) fn visit_regions<B>(
    source: &str,
    line_local: bool,
    preserve_plain_lines: bool,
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
        if let Some((chunks, definitions)) = chunks::blocks_with_references(source) {
            let mut definitions = Parser::new_ext(&definitions, OPTIONS);
            if definitions.next().is_none() {
                let definitions = definitions.reference_definitions();
                for range in chunks {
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
    mut emit: &mut dyn FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    match syntax {
        LocalSyntax::Markdown => visit(source, References::DisplayText, preserve_plain_lines, emit),
        LocalSyntax::Code { indentation } => {
            let mut region = RegionBuilder::new(source);
            visit_code_lines(&mut region, 0..source.len(), indentation, &mut emit)?;
            region.flush(&mut emit)
        }
        LocalSyntax::Hidden => ControlFlow::Continue(()),
    }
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
