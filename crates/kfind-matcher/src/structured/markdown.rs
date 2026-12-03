use std::ops::ControlFlow;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use super::sentence::SentenceText;
use super::{LogicalRegion, RegionBuilder};

mod chunks;
pub(super) use chunks::{ends_independent_sentence, is_independent_line};

pub(super) fn visit_regions<B>(
    source: &str,
    line_local: bool,
    mut emit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    let Some(chunks) = line_local
        .then(|| chunks::independent_blocks(source))
        .flatten()
    else {
        return visit(source, emit);
    };
    for range in chunks {
        visit(&source[range.clone()], |mut region| {
            region.shift_source(range.start);
            emit(region)
        })?;
    }
    ControlFlow::Continue(())
}

pub(super) fn visit<B>(
    source: &str,
    mut visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    let mut region = RegionBuilder::new(source);
    let mut sentence = SentenceText::default();
    let mut code_block = false;
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        match event {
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
                let mut start = range.start;
                for line in source[range].split_inclusive('\n') {
                    region.source(start..start + line.len());
                    if line.ends_with('\n') {
                        region.flush(&mut visit)?;
                    }
                    start += line.len();
                }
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
            Event::SoftBreak | Event::HardBreak => {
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
