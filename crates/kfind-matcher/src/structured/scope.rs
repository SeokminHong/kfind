use std::ops::ControlFlow;
use std::ops::Range;

use super::{InputFormat, LogicalRegion, comments, markdown};

/// Selects the source content to search.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InputScope {
    #[default]
    Auto,
    Raw,
    Text,
    Comments,
}

impl InputScope {
    /// Resolves presentation hints once per source.
    pub fn for_extension(self, extension: &str) -> InputView {
        let format = match self {
            Self::Auto => match extension {
                "mdx" => InputFormat::Markdown,
                "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "mts" | "cts" => {
                    InputFormat::CComments
                }
                _ => InputFormat::for_extension(extension),
            },
            Self::Raw => InputFormat::Raw,
            Self::Text => InputFormat::Markdown,
            Self::Comments => match extension {
                "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "mts" | "cts" => {
                    InputFormat::CComments
                }
                _ => match InputFormat::for_extension(extension) {
                    InputFormat::Markdown => InputFormat::HtmlComments,
                    InputFormat::Raw => InputFormat::GenericComments,
                    format => format,
                },
            },
        };
        InputView {
            format,
            auto: self == Self::Auto,
            restrict_to_comments: self == Self::Comments,
            complete_source: true,
            local_markdown: None,
            preserve_plain_lines: self == Self::Auto,
            reference_definitions_absent: false,
            line_local: false,
            offset: 0,
            match_start: 0,
            parser_workspace: markdown::DEFAULT_PARSER_WORKSPACE,
            source_gap: None,
            #[cfg(feature = "robust")]
            verification_workspace: None,
        }
    }
}

/// Input selection resolved from a scope or an expert format.
#[derive(Clone, Copy, Debug)]
pub struct InputView {
    format: InputFormat,
    auto: bool,
    restrict_to_comments: bool,
    complete_source: bool,
    local_markdown: Option<markdown::LocalSyntax>,
    preserve_plain_lines: bool,
    reference_definitions_absent: bool,
    line_local: bool,
    offset: usize,
    match_start: usize,
    parser_workspace: usize,
    source_gap: Option<(usize, usize)>,
    #[cfg(feature = "robust")]
    verification_workspace: Option<usize>,
}

impl From<InputFormat> for InputView {
    fn from(format: InputFormat) -> Self {
        Self {
            format,
            auto: false,
            restrict_to_comments: false,
            complete_source: true,
            local_markdown: None,
            preserve_plain_lines: false,
            reference_definitions_absent: false,
            line_local: false,
            offset: 0,
            match_start: 0,
            parser_workspace: markdown::DEFAULT_PARSER_WORKSPACE,
            source_gap: None,
            #[cfg(feature = "robust")]
            verification_workspace: None,
        }
    }
}

impl InputView {
    /// Records whole-source evidence that no Markdown reference can resolve.
    #[doc(hidden)]
    #[must_use]
    pub fn without_reference_definitions(self) -> Self {
        Self {
            reference_definitions_absent: true,
            ..self
        }
    }

    /// Assigns work space for batches that retain verified candidates.
    #[doc(hidden)]
    #[cfg(feature = "robust")]
    pub fn with_verification_workspace(self, bytes: usize) -> Self {
        Self {
            verification_workspace: Some(bytes),
            ..self
        }
    }

    #[cfg(feature = "robust")]
    pub(super) fn verification_workspace(self) -> usize {
        self.verification_workspace.unwrap_or(usize::MAX)
    }

    /// Projects a compact presentation buffer across a known hidden byte range.
    #[doc(hidden)]
    pub fn with_source_gap(self, suffix: usize, omitted: usize) -> Self {
        Self {
            source_gap: Some((suffix, omitted)),
            ..self
        }
    }

    /// Checks the compact form of a streamed inline destination with the Markdown parser.
    #[doc(hidden)]
    pub fn accepts_inline_destination(self, source: &str, placeholder: usize) -> bool {
        markdown::accepts_inline_destination(source, placeholder, self.parser_workspace)
    }

    pub(super) fn deferred_markdown(self) -> Self {
        Self {
            auto: false,
            format: InputFormat::Markdown,
            ..self
        }
    }

    pub(super) fn replay_raw(self) -> Self {
        Self {
            auto: false,
            format: InputFormat::Raw,
            source_gap: None,
            ..self
        }
    }

    /// Assigns the execution's parser workspace to this input.
    #[must_use]
    pub fn with_parser_workspace(self, parser_workspace: usize) -> Self {
        Self {
            parser_workspace: parser_workspace.clamp(4 * 1024, markdown::DEFAULT_PARSER_WORKSPACE),
            ..self
        }
    }

    pub(super) fn parser_workspace(self) -> usize {
        self.parser_workspace
    }

    /// Sets the first eligible decoded byte position for a retained Raw window.
    pub fn with_raw_match_start(self, match_start: usize) -> Self {
        Self {
            match_start,
            ..self
        }
    }

    pub(super) fn match_start(self) -> usize {
        self.match_start
    }

    /// Auto can commit Raw starts while its projected text is identical.
    #[must_use]
    pub fn permits_identity_progress(self, source: &str) -> bool {
        self.auto && self.has_identity_summary_prefix(source)
    }

    pub(super) fn source_offset(self) -> usize {
        self.offset
    }

    /// Shifts projected ranges by the decoded byte position of this source slice.
    pub fn at(self, offset: usize) -> Self {
        Self {
            offset: self.offset + offset,
            ..self
        }
    }

    #[cfg(feature = "robust")]
    pub(super) fn visit_advanced_batches<B>(
        self,
        source: &str,
        matcher: &crate::MorphMatcher,
        diagnostics: &crate::SearchDiagnostics,
        mut visit: impl FnMut(LogicalRegion<'_>, Range<usize>, &mut usize) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        const TARGET_BYTES: usize = 64 * 1024;
        let literal = matcher.plan().explicit_literal;
        self.visit_managed(source, literal, Some(diagnostics), |region| {
            if self.line_local && region.text().is_empty() {
                return ControlFlow::Continue(());
            }
            let mut batch = |region: LogicalRegion<'_>, window_line: bool| {
                let len = region.text().len();
                let start = region.logical_start_at_source(self.match_start());
                if window_line && !self.uses_raw_source(literal) {
                    return visit_verification_windows(
                        matcher,
                        &region,
                        start,
                        TARGET_BYTES,
                        &mut visit,
                    );
                }
                let mut next = len;
                visit(region, start..len, &mut next)
            };
            if !self.line_local || region.text().len() < TARGET_BYTES {
                return batch(region, false);
            }
            let text = region.text();
            let mut start = 0;
            let mut end = 0;
            for line in text.split_inclusive('\n') {
                if line.len() > TARGET_BYTES && !self.uses_raw_source(literal) {
                    if start != end {
                        batch(
                            region.compose(LogicalRegion::identity(&text[start..end], start)),
                            false,
                        )?;
                    }
                    batch(region.compose(LogicalRegion::identity(line, end)), true)?;
                    end += line.len();
                    start = end;
                    continue;
                }
                end += line.len();
                if end - start >= TARGET_BYTES {
                    batch(
                        region.compose(LogicalRegion::identity(&text[start..end], start)),
                        false,
                    )?;
                    start = end;
                }
            }
            if start < end {
                batch(
                    region.compose(LogicalRegion::identity(&text[start..end], start)),
                    false,
                )?;
            }
            ControlFlow::Continue(())
        })
    }

    pub(super) fn independent_batches<'a>(
        self,
        source: &'a str,
    ) -> Option<impl Iterator<Item = Range<usize>> + 'a> {
        if !self.line_local || !self.complete_source {
            return None;
        }
        let markdown = match self.format {
            InputFormat::Markdown => markdown::independent_blocks(source),
            _ => None,
        };
        let comments = match self.format {
            InputFormat::RustComments | InputFormat::CComments | InputFormat::GenericComments => {
                comments::independent_blocks(source)
            }
            _ => None,
        };
        (markdown.is_some() || comments.is_some()).then(|| {
            markdown
                .into_iter()
                .flatten()
                .chain(comments.into_iter().flatten())
        })
    }
    /// Auto always includes the same physical search as an explicit Raw scope.
    pub(super) fn raw_pass(self) -> Self {
        if self.auto {
            Self {
                auto: false,
                format: InputFormat::Raw,
                ..self
            }
        } else {
            self
        }
    }

    pub(super) fn independent_prefix(self, source: &str) -> Option<(usize, Self)> {
        if self.restrict_to_comments
            && self.complete_source
            && matches!(
                self.format,
                InputFormat::RustComments | InputFormat::CComments | InputFormat::GenericComments
            )
        {
            let end = comments::independent_prefix(source);
            return (end > 0).then_some((end, self));
        }
        if !self.auto {
            let end = if self.format == InputFormat::Markdown {
                markdown::independent_local_prefix(
                    source,
                    false,
                    self.reference_definitions_absent,
                    self.parser_workspace,
                )
            } else {
                0
            };
            return (end > 0).then_some((end, self));
        }
        let (bytes, view) = match self.format {
            InputFormat::RustComments | InputFormat::CComments | InputFormat::GenericComments => {
                (comments::independent_prefix(source), self)
            }
            InputFormat::Raw | InputFormat::Markdown
                if source
                    .trim_start_matches([' ', '\t', '\r', '\n'])
                    .starts_with("//") =>
            {
                (comments::independent_prefix(source), self)
            }
            InputFormat::Raw | InputFormat::Markdown => {
                let plain = markdown::independent_prefix(source, true);
                if plain > 0 {
                    (plain, self.raw_pass())
                } else {
                    let formatted = markdown::independent_prefix(source, false);
                    let end = if formatted > 0 {
                        formatted
                    } else {
                        let end = markdown::independent_local_prefix(
                            source,
                            self.preserve_plain_lines,
                            self.reference_definitions_absent,
                            self.parser_workspace,
                        );
                        if comments::can_restart_markdown(&source[..end], None) {
                            end
                        } else {
                            0
                        }
                    };
                    (end, self)
                }
            }
            _ => return None,
        };
        (bytes > 0).then_some((bytes, view))
    }

    pub(super) fn independent_inline_prefix(self, source: &str) -> Option<usize> {
        if !self.has_root_markdown() || self.local_markdown.is_some() {
            return None;
        }
        let end = markdown::independent_inline_prefix(source, self.parser_workspace);
        (end > 0).then_some(end)
    }

    pub(super) fn with_line_local_search(self, line_local: bool) -> Self {
        Self { line_local, ..self }
    }

    /// Finds comments in a decoded source prefix whose suffix may still receive input.
    #[must_use]
    pub fn complete_comments_in_prefix(self) -> Option<Self> {
        (self.restrict_to_comments && self.format != InputFormat::SqlComments).then_some(Self {
            complete_source: false,
            ..self
        })
    }

    pub fn uses_raw_source(self, literal: bool) -> bool {
        (literal && !self.restrict_to_comments) || (!self.auto && self.format == InputFormat::Raw)
    }

    pub(super) fn includes_raw_matches(self, literal: bool) -> bool {
        self.auto || self.uses_raw_source(literal)
    }

    pub(super) fn is_plain_line(self, source: &str, literal: bool) -> bool {
        let text = source.trim_start_matches(' ');
        self.uses_raw_source(literal)
            || (self.format == InputFormat::Markdown
                || self.auto && self.format == InputFormat::Raw)
                && source.len() - text.len() <= 3
                && !text.contains(['*', '/', '_', '~', '[', ']', '`', '<', '&', '\\', '|'])
                && markdown::is_independent_line(text)
    }

    pub(super) fn independent_plain_sentence(self, source: &str, literal: bool) -> Option<usize> {
        if !literal && (self.auto || self.format == InputFormat::Markdown) {
            let end = markdown::independent_plain_prefix(source);
            if end != 0
                && (!self.auto
                    || comments::can_restart_markdown(&source[..end], self.auto_comment_hint()))
            {
                return Some(end);
            }
        }
        None
    }

    /// A flat sequence of words with identity projection within the line.
    pub(super) fn has_identity_summary_prefix(self, source: &str) -> bool {
        (self.auto || self.format == InputFormat::Markdown)
            && source
                .chars()
                .all(|ch| ch.is_alphabetic() || ch.is_ascii_digit() || ch == ' ')
            && !source.as_bytes().windows(2).any(|pair| pair == b"  ")
    }

    pub(super) fn needs_document_parse(self, source: &str) -> bool {
        self.format != InputFormat::Markdown
            || matches!(
                self.local_markdown,
                Some(markdown::LocalSyntax::Code { .. } | markdown::LocalSyntax::Hidden)
            )
            || markdown::fits_parser_budget(source, self.line_local, self.parser_workspace)
    }

    pub(super) fn local_markdown(self, syntax: markdown::LocalSyntax) -> Self {
        Self {
            local_markdown: Some(syntax),
            ..self
        }
    }

    /// Selects the literal body of a known Markdown code fence.
    #[must_use]
    pub fn fenced_code(self, fence: markdown::RootCodeFence) -> Self {
        self.local_markdown(markdown::LocalSyntax::Code {
            indentation: fence.indentation(),
        })
    }

    /// Whether top-level Markdown delimiters are interpreted for this source.
    #[must_use]
    pub fn has_root_markdown(self) -> bool {
        self.format == InputFormat::Markdown || self.auto && self.format == InputFormat::Raw
    }

    /// Finds the first byte that can affect the HTML comment lexer.
    #[doc(hidden)]
    pub fn html_comment_free_prefix(self, source: &str) -> Option<usize> {
        (self.format == InputFormat::HtmlComments)
            .then(|| source.find('<').unwrap_or(source.len()))
            .filter(|&end| end != 0)
    }

    pub(super) fn local_search_is_complete(
        self,
        source: &str,
        range: &Range<usize>,
        syntax: markdown::LocalSyntax,
    ) -> bool {
        markdown::local_search_is_complete(
            source,
            range,
            syntax,
            self.preserve_plain_lines,
            self.reference_definitions_absent,
            self.parser_workspace,
        )
    }

    pub(super) fn has_presentation(self, literal: bool) -> bool {
        self.auto && !literal
    }

    pub(super) fn presentation_sections(
        self,
        source: &str,
    ) -> impl Iterator<Item = (Range<usize>, Self)> + '_ {
        let hint = self.auto_comment_hint();
        let local = self.local_markdown.is_some();
        let scan_comments = !local && (hint.is_some() || source.as_bytes().contains(&b'/'));
        let plain = (!scan_comments).then_some((0..source.len(), InputFormat::Markdown));
        let sections = scan_comments.then(|| comments::auto_sections(source, hint));
        plain
            .into_iter()
            .chain(sections.into_iter().flatten())
            .filter(move |(range, format)| {
                if local || *format != InputFormat::Markdown {
                    return true;
                }
                let section = &source[range.clone()];
                if self.line_local && markdown::independent_prefix(section, true) == section.len() {
                    return false;
                }
                section.contains('\n')
                    || section.contains('*')
                    || markdown::changes_whitespace(section)
                    || !markdown::is_independent_line(section)
            })
            .map(move |(range, format)| {
                (
                    range,
                    Self {
                        auto: false,
                        format,
                        ..self
                    },
                )
            })
    }

    fn auto_comment_hint(self) -> Option<InputFormat> {
        match self.format {
            InputFormat::Raw | InputFormat::Markdown => None,
            format => Some(format),
        }
    }

    pub fn visit<B>(
        self,
        source: &str,
        literal: bool,
        visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        self.visit_managed(source, literal, None, visit)
    }

    pub(super) fn visit_managed<B>(
        self,
        source: &str,
        literal: bool,
        diagnostics: Option<&crate::SearchDiagnostics>,
        mut visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        let packed = self
            .source_gap
            .map(|(suffix, omitted)| LogicalRegion::around_gap(source, suffix, omitted));
        let mut visit = |mut region: LogicalRegion<'_>| {
            if let Some(packed) = &packed {
                region = packed.compose(region);
            }
            region.shift_source(self.offset);
            visit(region)
        };
        if self.auto || self.uses_raw_source(literal) {
            InputFormat::Raw.visit(source, visit)
        } else if literal {
            comments::visit_physical(source, self.format, self.complete_source, visit)
        } else if let Some(syntax) = self.local_markdown {
            markdown::visit_local(
                source,
                syntax,
                self.preserve_plain_lines,
                self.reference_definitions_absent,
                &mut visit,
            )
        } else if self.format == InputFormat::Markdown {
            markdown::visit_regions(
                source,
                self.line_local,
                self.preserve_plain_lines,
                self.parser_workspace,
                &mut visit,
            )
        } else if matches!(self.format, InputFormat::Raw | InputFormat::Prose) {
            self.format.visit_regions(source, self.line_local, visit)
        } else {
            comments::visit(
                source,
                self.format,
                self.complete_source,
                self.line_local,
                diagnostics.map(|diagnostics| (self.parser_workspace, diagnostics)),
                visit,
            )
        }
    }
}

#[cfg(feature = "robust")]
fn visit_verification_windows<B>(
    matcher: &crate::MorphMatcher,
    region: &LogicalRegion<'_>,
    mut at: usize,
    batch_bytes: usize,
    visit: &mut impl FnMut(LogicalRegion<'_>, Range<usize>, &mut usize) -> ControlFlow<B>,
) -> ControlFlow<B> {
    let source = region.text();
    let mut start = 0;
    let mut end = 0;
    while end < source.len() {
        end = source.ceil_char_boundary(end.saturating_add(batch_bytes).min(source.len()));
        let window = &source[start..end];
        let bounds = if end == source.len() {
            window.len()..window.len()
        } else if let Some(bounds) =
            super::program::verification_frontier(matcher, window, at - start)
        {
            bounds
        } else {
            continue;
        };
        let mut next = bounds.end;
        let scoped = region.compose(LogicalRegion::identity(window, start));
        visit(scoped, at - start..bounds.end, &mut next)?;
        at = start + next;
        start += bounds.start;
    }
    ControlFlow::Continue(())
}

#[cfg(all(test, feature = "robust"))]
mod tests {
    use super::*;
    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};
    use std::sync::Arc;

    #[test]
    fn advanced_projection_batches_keep_physical_fragments_across_sentences() {
        let clause = "**권한**을 검증했다. ";
        let word = "권한을";
        let source = clause.repeat(4_000);
        let view = InputScope::Text
            .for_extension("md")
            .with_line_local_search(true)
            .at(29);
        let mut batches = 0;
        let mut found = Vec::new();
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let compile = CompileOptions {
            boundary: kfind_query::BoundaryPolicy::Token,
            ..CompileOptions::default()
        };
        let plan = compile_query("n:권한", &compile, &analyzer).unwrap();
        let matcher = crate::MorphMatcher::new(Arc::new(plan)).unwrap();
        let status = view.visit_advanced_batches(
            &source,
            &matcher,
            &crate::SearchDiagnostics::default(),
            |region, starts, _| {
                batches += 1;
                for (start, _) in region
                    .text()
                    .match_indices(word)
                    .filter(|(at, _)| starts.contains(at))
                {
                    found.push(region.source_ranges(start..start + word.len()).unwrap());
                }
                ControlFlow::<()>::Continue(())
            },
        );
        assert!(status.is_continue());
        assert!(batches > 1);
        let expected = source
            .match_indices("**권한**을")
            .map(|(offset, _)| {
                let first = 29 + offset + "**".len();
                let first_end = first + "권한".len();
                let second = first_end + "**".len();
                vec![first..first_end, second..second + "을".len()]
            })
            .collect::<Vec<_>>();
        assert_eq!(found, expected);
    }
}
