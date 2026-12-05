use std::ops::{ControlFlow, Range};

use super::sentence::SentenceText;
use super::{InputFormat, LogicalRegion, RegionBuilder, markdown};

/// Finds a restart point after complete, independent line-comment sentences.
pub(super) fn independent_prefix(source: &str) -> usize {
    let mut end = 0;
    let mut cut = 0;
    for (bytes, ends_sentence) in independent_lines(source) {
        end += bytes;
        if ends_sentence {
            cut = end;
        }
    }
    cut
}

fn independent_lines(source: &str) -> impl Iterator<Item = (usize, bool)> + '_ {
    source.split_inclusive('\n').map_while(|line| {
        let body = line.strip_suffix('\n')?;
        let body = body.strip_suffix('\r').unwrap_or(body);
        if body.trim_matches([' ', '\t']).is_empty() {
            return Some((line.len(), true));
        }
        let body = body.trim_start_matches([' ', '\t']).strip_prefix("//")?;
        let body = body
            .strip_prefix('!')
            .unwrap_or_else(|| body.trim_start_matches('/'))
            .trim_start_matches([' ', '\t']);
        markdown::is_independent_line(body)
            .then(|| (line.len(), markdown::ends_independent_sentence(body)))
    })
}

pub(super) fn independent_blocks(source: &str) -> Option<impl Iterator<Item = Range<usize>> + '_> {
    const BATCH_BYTES: usize = 64 * 1024;
    if source.len() <= BATCH_BYTES || independent_prefix(source) != source.len() {
        return None;
    }
    let mut start = 0;
    let mut end = 0;
    Some(
        independent_lines(source).filter_map(move |(length, ends_sentence)| {
            end += length;
            if ends_sentence && (end - start >= BATCH_BYTES || end == source.len()) {
                let block = start..end;
                start = end;
                Some(block)
            } else {
                None
            }
        }),
    )
}

/// Finds local comment regions for Auto, in source order.
pub(super) fn auto_sections(
    source: &str,
    hint: Option<InputFormat>,
) -> impl Iterator<Item = (Range<usize>, InputFormat)> + '_ {
    let format = hint.unwrap_or(InputFormat::GenericComments);
    let mut lexer = Comments::for_auto(source, hint);
    let mut comments = std::iter::from_fn(move || {
        while let Some(comment) = lexer.next() {
            if hint.is_some() || comment.is_unhinted_auto_comment(source) {
                return Some((comment, lexer.at));
            }
        }
        None
    })
    .peekable();
    let mut offset = 0;
    std::iter::from_fn(move || {
        let Some((comment, _)) = comments.peek() else {
            let tail = offset..source.len();
            offset = source.len();
            return (!tail.is_empty()).then_some((tail, InputFormat::Markdown));
        };
        if offset < comment.start {
            let body = offset..comment.start;
            offset = body.end;
            return Some((body, InputFormat::Markdown));
        }
        let (mut comment, mut end) = comments.next().expect("comment was inspected");
        while comments.peek().is_some_and(|(next, _)| {
            comment.full_line
                && comment.line_marker.is_some_and(|marker| {
                    continues_line_comment(source, comment.body.end, marker, next).is_some()
                })
        }) {
            (comment, end) = comments.next().expect("continuation was inspected");
        }
        let body = offset..end;
        offset = end;
        Some((body, format))
    })
}

pub(super) fn can_restart_markdown(source: &str, hint: Option<InputFormat>) -> bool {
    let mut lexer = Comments::for_auto(source, hint);
    while let Some(comment) = lexer.next() {
        if hint.is_some()
            || comment.is_unhinted_auto_comment(source)
            || !comment.ends_before_unknown_input(&lexer)
        {
            return false;
        }
    }
    !lexer.pending_delimiter
}

fn starts_line(source: &str, offset: usize) -> bool {
    let prefix = &source[..offset];
    prefix
        .rsplit_once('\n')
        .map_or(prefix, |(_, line)| line)
        .bytes()
        .all(|byte| matches!(byte, b' ' | b'\t'))
}

fn continues_line_comment(
    source: &str,
    end: usize,
    marker: &str,
    comment: &Comment<'_>,
) -> Option<usize> {
    if comment.line_marker != Some(marker) || !comment.full_line {
        return None;
    }
    let between = &source[end..comment.start];
    let newline = if between.starts_with("\r\n") { 2 } else { 1 };
    (between.starts_with('\n') || newline == 2)
        .then(|| &between[newline..])
        .filter(|margin| margin.bytes().all(|byte| matches!(byte, b' ' | b'\t')))
        .map(|_| end + newline)
}

pub(super) fn visit_physical<B>(
    source: &str,
    format: InputFormat,
    complete_source: bool,
    mut visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    let mut lexer = Comments::new(source, format);
    while let Some(comment) = lexer.next() {
        if !complete_source && !comment.ends_before_unknown_input(&lexer) {
            break;
        }
        let end = if comment.line_marker.is_some() {
            comment.body.end
        } else {
            lexer.at
        };
        visit(LogicalRegion::identity(
            &source[comment.start..end],
            comment.start,
        ))?;
    }
    ControlFlow::Continue(())
}

pub(super) fn visit<B>(
    source: &str,
    format: InputFormat,
    complete_source: bool,
    line_local: bool,
    workspace: Option<(usize, &crate::SearchDiagnostics)>,
    mut visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    if complete_source
        && line_local
        && matches!(
            format,
            InputFormat::RustComments | InputFormat::CComments | InputFormat::GenericComments
        )
        && let Some(blocks) = independent_blocks(source)
    {
        for range in blocks {
            visit_regions(
                &source[range.clone()],
                format,
                true,
                line_local,
                workspace,
                |mut region| {
                    region.shift_source(range.start);
                    visit(region)
                },
            )?;
        }
        return ControlFlow::Continue(());
    }
    visit_regions(
        source,
        format,
        complete_source,
        line_local,
        workspace,
        visit,
    )
}

fn visit_regions<B>(
    source: &str,
    format: InputFormat,
    complete_source: bool,
    line_local: bool,
    workspace: Option<(usize, &crate::SearchDiagnostics)>,
    mut visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    let mut region = CommentRegion::new(source, format, line_local, workspace);
    let mut previous = None;
    let mut lexer = Comments::new(source, format);
    while let Some(comment) = lexer.next() {
        let continues = previous.take().and_then(|(end, marker)| {
            continues_line_comment(source, end, marker, &comment).map(|next| end..next)
        });
        if let Some(newline) = continues {
            region.push(newline);
        } else {
            region.flush(&mut visit)?;
        }
        if !complete_source && !comment.ends_before_unknown_input(&lexer) {
            return ControlFlow::Continue(());
        }
        if comment.nested {
            let mut start = comment.body.start;
            while let Some(relative) = source.as_bytes()[start..comment.body.end]
                .windows(2)
                .position(|pair| matches!(pair, b"/*" | b"*/"))
            {
                let delimiter = start + relative;
                append_body(source, start..delimiter, true, &mut region, &mut visit)?;
                region.flush(&mut visit)?;
                start = delimiter + 2;
            }
            append_body(
                source,
                start..comment.body.end,
                true,
                &mut region,
                &mut visit,
            )?;
        } else {
            append_body(
                source,
                comment.body.clone(),
                comment.line_marker.is_none(),
                &mut region,
                &mut visit,
            )?;
        }
        if comment.body.is_empty() || comment.line_marker.is_none() || !comment.full_line {
            region.flush(&mut visit)?;
        } else if let Some(marker) = comment.line_marker {
            previous = Some((comment.body.end, marker));
        }
    }
    if complete_source
        || previous.is_some_and(|(end, _)| {
            // A complete following physical line cannot be added to this region.
            source[end..]
                .split_once('\n')
                .is_some_and(|(_, tail)| tail.contains('\n'))
        })
    {
        region.flush(&mut visit)?;
    }
    ControlFlow::Continue(())
}

fn append_body<B>(
    source: &str,
    range: Range<usize>,
    block: bool,
    region: &mut CommentRegion<'_, '_>,
    visit: &mut impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
) -> ControlFlow<B> {
    const TARGET_BYTES: usize = 64 * 1024;
    let independent = block
        && region.line_local
        && range.len() >= TARGET_BYTES
        && source[range.clone()]
            .split_inclusive('\n')
            .enumerate()
            .all(|(index, line)| {
                let text = comment_line_content(line, index != 0, region.markdown_enabled)
                    .trim_start_matches([' ', '\t'])
                    .trim_end_matches(['\r', '\n']);
                markdown::is_independent_line(text)
            });
    let mut start = range.start;
    let mut batch_start = start;
    for (index, line) in source[range].split_inclusive('\n').enumerate() {
        let end = start + line.len();
        let text = comment_line_content(line, block && index != 0, region.markdown_enabled);
        let mut content = end - text.len();
        let body = source[content..end].trim();
        if body.is_empty()
            || body
                .chars()
                .all(|ch| matches!(ch, '*' | '/' | '-' | '=' | '#'))
        {
            region.flush(visit)?;
        } else {
            if let Some(tag) = body
                .strip_prefix('@')
                .and_then(|body| body.split_whitespace().next())
                && !tag.is_empty()
                && tag
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            {
                region.flush(visit)?;
                content += 1 + tag.len();
            }
            region.push(content..end);
        }
        if independent
            && end - batch_start >= TARGET_BYTES
            && markdown::ends_independent_sentence(text)
        {
            region.flush(visit)?;
            batch_start = end;
        }
        start = end;
    }
    ControlFlow::Continue(())
}

fn comment_line_content(line: &str, block_margin: bool, markdown: bool) -> &str {
    let trimmed = line.trim_start_matches([' ', '\t']);
    if block_margin {
        let after_star = if markdown {
            trimmed.strip_prefix('*').unwrap_or(trimmed)
        } else {
            trimmed.trim_start_matches('*')
        };
        if after_star.starts_with([' ', '\t', '\r', '\n']) || after_star.is_empty() {
            return after_star;
        }
    }
    trimmed
}

struct CommentRegion<'a, 'limits> {
    builder: RegionBuilder<'a>,
    ranges: Vec<Range<usize>>,
    has_markdown: bool,
    markdown_enabled: bool,
    line_local: bool,
    workspace: Option<(usize, &'limits crate::SearchDiagnostics)>,
    reserved: usize,
    exhausted: bool,
}

impl<'a, 'limits> CommentRegion<'a, 'limits> {
    fn new(
        source: &'a str,
        format: InputFormat,
        line_local: bool,
        workspace: Option<(usize, &'limits crate::SearchDiagnostics)>,
    ) -> Self {
        Self {
            builder: RegionBuilder::new(source),
            ranges: Vec::new(),
            has_markdown: false,
            markdown_enabled: format != InputFormat::SqlComments,
            line_local,
            workspace,
            reserved: 0,
            exhausted: false,
        }
    }

    fn push(&mut self, range: Range<usize>) {
        if self.exhausted {
            return;
        }
        if let Some((workspace, diagnostics)) = self.workspace {
            // The outer projection remains live while the inner parser and mapping run.
            let cost = markdown::parser_cost(self.builder.slice(range.clone()))
                .saturating_mul(2)
                .saturating_add(4 * size_of::<super::SourceMapping>());
            let reserved = self.reserved.saturating_add(cost);
            if reserved > workspace {
                self.ranges = Vec::new();
                self.has_markdown = false;
                self.exhausted = true;
                diagnostics.record_presentation_limit();
                return;
            }
            self.reserved = reserved;
        }
        if self.markdown_enabled && !self.has_markdown {
            let text = self
                .builder
                .slice(range.clone())
                .trim_start_matches([' ', '\t']);
            self.has_markdown = matches!(
                text.as_bytes().first(),
                Some(b'0'..=b'9' | b'>' | b'#' | b'-' | b'+' | b'=')
            ) || text.bytes().any(|byte| {
                matches!(
                    byte,
                    b'*' | b'_' | b'~' | b'[' | b'`' | b'<' | b'&' | b'\\' | b'|'
                )
            });
        }
        self.ranges.push(range);
    }

    fn flush<B>(
        &mut self,
        visit: &mut impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        self.reserved = 0;
        if std::mem::take(&mut self.exhausted) {
            return ControlFlow::Continue(());
        }
        if std::mem::take(&mut self.has_markdown) {
            for range in self.ranges.drain(..) {
                let text = self
                    .builder
                    .slice(range.clone())
                    .trim_start_matches([' ', '\t']);
                self.builder.verbatim(range.end - text.len()..range.end);
            }
            self.builder.flush(&mut |body| {
                let workspace = self
                    .workspace
                    .map_or(markdown::DEFAULT_PARSER_WORKSPACE, |(bytes, _)| bytes / 2);
                markdown::visit_regions(
                    body.text(),
                    self.line_local,
                    false,
                    workspace,
                    &mut |region| visit(body.compose(region)),
                )
            })
        } else if self.markdown_enabled {
            let mut sentence = SentenceText::default();
            for range in self.ranges.drain(..) {
                sentence.source(&mut self.builder, range);
            }
            self.builder.flush(visit)
        } else {
            for range in self.ranges.drain(..) {
                self.builder.source(range);
            }
            self.builder.flush(visit)
        }
    }
}

struct Comment<'a> {
    start: usize,
    body: Range<usize>,
    line_marker: Option<&'a str>,
    full_line: bool,
    nested: bool,
}

impl Comment<'_> {
    fn is_unhinted_auto_comment(&self, source: &str) -> bool {
        let tail = &source[self.start..];
        tail.starts_with("/*") && starts_line(source, self.start)
            || self.full_line && tail.starts_with("//")
    }

    fn ends_before_unknown_input(&self, lexer: &Comments<'_>) -> bool {
        lexer.at < lexer.source.len() || (self.line_marker.is_none() && self.body.end < lexer.at)
    }
}

struct Comments<'a> {
    source: &'a str,
    format: InputFormat,
    at: usize,
    pending_delimiter: bool,
    markdown_source: bool,
}

impl<'a> Comments<'a> {
    fn new(source: &'a str, format: InputFormat) -> Self {
        Self {
            source,
            format,
            at: 0,
            pending_delimiter: false,
            markdown_source: false,
        }
    }

    fn for_auto(source: &'a str, hint: Option<InputFormat>) -> Self {
        Self {
            markdown_source: hint.is_none(),
            ..Self::new(source, hint.unwrap_or(InputFormat::GenericComments))
        }
    }

    fn next(&mut self) -> Option<Comment<'a>> {
        if self.format == InputFormat::HtmlComments {
            return self.html_comment();
        }
        let (line, block) = match self.format {
            InputFormat::CComments | InputFormat::RustComments | InputFormat::GenericComments => {
                ("//", true)
            }
            InputFormat::HashComments => ("#", false),
            InputFormat::SqlComments => ("--", true),
            InputFormat::SemicolonComments => (";", false),
            _ => unreachable!("comment formats have their own lexer"),
        };
        while self.at < self.source.len() {
            let tail = &self.source[self.at..];
            let first = tail.as_bytes()[0];
            if self.markdown_source
                && matches!(first, b'`' | b'~')
                && tail.as_bytes().get(..3) == Some(&[first; 3])
                && let Some((end, closed)) = markdown::fenced_block_end(self.source, self.at)
            {
                self.at = end;
                self.pending_delimiter = !closed;
                continue;
            }
            match first {
                b'/' | b'-' | b'#' | b';' if tail.starts_with(line) => {
                    return Some(self.line(line));
                }
                b'/' if block && tail.starts_with("/*") => {
                    let nested = matches!(
                        self.format,
                        InputFormat::RustComments | InputFormat::SqlComments
                    );
                    return Some(self.block("/*", "*/", nested));
                }
                b'#' if self.format == InputFormat::GenericComments
                    && self.source[..self.at]
                        .chars()
                        .next_back()
                        .is_none_or(char::is_whitespace) =>
                {
                    return Some(self.line("#"));
                }
                b'<' if self.format == InputFormat::GenericComments && tail.starts_with("<!--") => {
                    return Some(self.block("<!--", "-->", false));
                }
                b'`' if matches!(
                    self.format,
                    InputFormat::CComments | InputFormat::GenericComments
                ) =>
                {
                    self.skip_quote(tail);
                }
                b'r' if self.format == InputFormat::RustComments => {
                    let hashes = tail.as_bytes()[1..]
                        .iter()
                        .take_while(|byte| **byte == b'#')
                        .count();
                    if tail.as_bytes().get(1 + hashes) == Some(&b'"') {
                        let closing = format!("\"{}", &tail[1..1 + hashes]);
                        self.skip_delimited(2 + hashes, &closing);
                    } else {
                        self.at += 1;
                    }
                }
                b'R' if self.format == InputFormat::CComments && tail.starts_with("R\"") => {
                    if let Some(open) = tail.as_bytes()[2..]
                        .iter()
                        .take(17)
                        .position(|byte| *byte == b'(')
                        && let Some(delimiter) = tail.get(2..2 + open)
                        && delimiter
                            .bytes()
                            .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b')' | b'\\'))
                    {
                        let closing = format!("){delimiter}\"");
                        self.skip_delimited(3 + delimiter.len(), &closing);
                    } else {
                        self.at += 1;
                    }
                }
                b'$' if self.format == InputFormat::SqlComments => {
                    let name = tail[1..]
                        .bytes()
                        .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                        .count();
                    if tail.as_bytes().get(name + 1) == Some(&b'$')
                        && (name == 0 || !tail.as_bytes()[1].is_ascii_digit())
                    {
                        let delimiter = &tail[..name + 2];
                        self.skip_delimited(delimiter.len(), delimiter);
                    } else {
                        self.at += 1;
                    }
                }
                b'\'' | b'"' | b'|' if self.quote_is_string(tail) => self.skip_quote(tail),
                _ => self.at += tail.chars().next().expect("nonempty tail").len_utf8(),
            }
        }
        None
    }

    fn quote_is_string(&self, tail: &str) -> bool {
        match (tail.as_bytes()[0], self.format) {
            (b'|', _) => self.format == InputFormat::SemicolonComments,
            (b'\'', InputFormat::SemicolonComments) => false,
            (b'\'', InputFormat::RustComments) => {
                let mut following = tail[1..].chars();
                following.next() == Some('\\') || following.next() == Some('\'')
            }
            (b'\'', InputFormat::CComments) => {
                let previous = self.source[..self.at].chars().next_back();
                !(previous.is_some_and(|ch| ch.is_ascii_hexdigit())
                    && tail.as_bytes().get(1).is_some_and(u8::is_ascii_hexdigit))
            }
            _ => true,
        }
    }

    fn skip_quote(&mut self, tail: &str) {
        let quote = tail.as_bytes()[0];
        let bytes = tail.as_bytes();
        let triple = self.format == InputFormat::HashComments
            && bytes.get(1) == Some(&quote)
            && bytes.get(2) == Some(&quote);
        let escapes = self.format != InputFormat::SqlComments
            || (quote == b'\''
                && self.source[..self.at].ends_with(['E', 'e'])
                && !self.source[..self.at - 1]
                    .chars()
                    .next_back()
                    .is_some_and(|ch| ch.is_alphanumeric() || ch == '_'));
        let mut index = if triple { 3 } else { 1 };
        let mut closed = false;
        while index < bytes.len() {
            match bytes[index] {
                b'\\' if escapes => {
                    index += 1;
                    if let Some(ch) = tail[index..].chars().next() {
                        index += ch.len_utf8();
                    }
                }
                byte if byte == quote => {
                    if triple && bytes.get(index..index + 3) == Some(&[quote; 3]) {
                        index += 3;
                        closed = true;
                        break;
                    }
                    if self.format == InputFormat::SqlComments
                        && bytes.get(index + 1) == Some(&quote)
                    {
                        index += 2;
                    } else {
                        index += 1;
                        if !triple {
                            closed = true;
                            break;
                        }
                    }
                }
                b'\n'
                    if self.markdown_source
                        && quote == b'`'
                        && tail[index + 1..]
                            .lines()
                            .next()
                            .is_none_or(|line| line.trim_matches([' ', '\t', '\r']).is_empty()) =>
                {
                    closed = true;
                    break;
                }
                b'\n'
                    if !triple
                        && quote != b'`'
                        && matches!(
                            self.format,
                            InputFormat::HashComments
                                | InputFormat::CComments
                                | InputFormat::GenericComments
                        ) =>
                {
                    closed = true;
                    break;
                }
                _ => index += 1,
            }
        }
        self.at += index;
        self.pending_delimiter = !closed;
    }

    fn skip_delimited(&mut self, open: usize, close: &str) {
        let from = self.at + open;
        let end = self.source[from..].find(close);
        self.pending_delimiter = end.is_none();
        self.at = end.map_or(self.source.len(), |index| from + index + close.len());
    }

    fn line(&mut self, marker: &str) -> Comment<'a> {
        let start = self.at;
        let rest = &self.source[start + marker.len()..];
        let decoration = match marker {
            "//" => {
                rest.bytes().take_while(|byte| *byte == b'/').count()
                    + usize::from(rest.starts_with('!'))
            }
            "#" => rest.bytes().take_while(|byte| *byte == b'#').count(),
            ";" => rest.bytes().take_while(|byte| *byte == b';').count(),
            _ => 0,
        };
        let body_start = start + marker.len() + decoration;
        let end = body_start
            + self.source[body_start..]
                .find('\n')
                .unwrap_or(self.source.len() - body_start);
        self.at = end;
        let end = end - usize::from(self.source[body_start..end].ends_with('\r'));
        Comment {
            start,
            body: body_start..end,
            line_marker: Some(&self.source[start..body_start]),
            full_line: starts_line(self.source, start),
            nested: false,
        }
    }

    fn block(&mut self, open: &str, close: &str, nested: bool) -> Comment<'a> {
        let start = self.at;
        let body_start = start + open.len();
        let mut from = body_start;
        let mut depth = 1;
        let mut end = self.source.len();
        if nested {
            while let Some(relative) = self.source.as_bytes()[from..]
                .windows(2)
                .position(|pair| matches!(pair, b"/*" | b"*/"))
            {
                let delimiter = from + relative;
                if self.source[delimiter..].starts_with(open) {
                    depth += 1;
                } else {
                    depth -= 1;
                    if depth == 0 {
                        end = delimiter;
                        break;
                    }
                }
                from = delimiter + 2;
            }
        } else if let Some(relative) = self.source[from..].find(close) {
            end = from + relative;
        }
        self.at = if end == self.source.len() {
            end
        } else {
            end + close.len()
        };
        let content = if open == "/*" && self.source[body_start..end].starts_with(['*', '!']) {
            body_start + 1
        } else {
            body_start
        };
        Comment {
            start,
            body: content..end,
            line_marker: None,
            full_line: false,
            nested,
        }
    }

    fn html_comment(&mut self) -> Option<Comment<'a>> {
        while let Some(relative) = self.source[self.at..].find('<') {
            self.at += relative;
            let tail = &self.source[self.at..];
            if tail.starts_with("<!--") {
                return Some(self.block("<!--", "-->", false));
            }
            let name = tail[1..]
                .bytes()
                .take_while(|byte| byte.is_ascii_alphanumeric())
                .count();
            if name == 0 && !tail.starts_with("</") && !tail.starts_with("<!") {
                self.at += 1;
                continue;
            }
            let mut quote = None;
            let end = tail
                .bytes()
                .enumerate()
                .skip(1)
                .find_map(|(index, byte)| {
                    match quote {
                        Some(open) if byte == open => quote = None,
                        None if matches!(byte, b'\'' | b'"') => quote = Some(byte),
                        None if byte == b'>' => return Some(index + 1),
                        _ => {}
                    }
                    None
                })
                .unwrap_or(tail.len());
            self.at += end;
            let name = &tail[1..1 + name];
            if ["script", "style", "textarea", "title"]
                .iter()
                .any(|tag| name.eq_ignore_ascii_case(tag))
            {
                self.at = self.source[self.at..]
                    .match_indices("</")
                    .find_map(|(relative, _)| {
                        let close = self.at + relative + 2;
                        let tail = &self.source[close..];
                        (tail
                            .get(..name.len())
                            .is_some_and(|tag| tag.eq_ignore_ascii_case(name))
                            && tail
                                .as_bytes()
                                .get(name.len())
                                .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'>'))
                        .then_some(close - 2)
                    })
                    .unwrap_or(self.source.len());
            }
        }
        None
    }
}
