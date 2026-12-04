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
            line_local: false,
            offset: 0,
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
    line_local: bool,
    offset: usize,
}

impl From<InputFormat> for InputView {
    fn from(format: InputFormat) -> Self {
        Self {
            format,
            auto: false,
            restrict_to_comments: false,
            complete_source: true,
            local_markdown: None,
            line_local: false,
            offset: 0,
        }
    }
}

impl InputView {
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
        literal: bool,
        mut visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        if !self.line_local || !self.uses_raw_source(literal) {
            return self.visit(source, literal, visit);
        }
        const TARGET_BYTES: usize = 64 * 1024;
        let mut start = 0;
        let mut end = 0;
        for line in source.split_inclusive('\n') {
            end += line.len();
            if end - start >= TARGET_BYTES {
                visit(LogicalRegion::identity(
                    &source[start..end],
                    self.offset + start,
                ))?;
                start = end;
            }
        }
        if start < end {
            visit(LogicalRegion::identity(
                &source[start..end],
                self.offset + start,
            ))?;
        }
        ControlFlow::Continue(())
    }

    pub(super) fn visit_independent_batches<B>(
        self,
        source: &str,
        visit: impl FnMut(Range<usize>) -> ControlFlow<B>,
    ) -> Option<ControlFlow<B>> {
        if !self.line_local || !self.complete_source {
            return None;
        }
        match self.format {
            InputFormat::Markdown => {
                Some(markdown::independent_blocks(source)?.try_for_each(visit))
            }
            InputFormat::RustComments | InputFormat::CComments | InputFormat::GenericComments => {
                Some(comments::independent_blocks(source)?.try_for_each(visit))
            }
            _ => None,
        }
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

    pub(super) fn independent_comment_prefix(self, source: &str) -> usize {
        if self.restrict_to_comments
            && self.complete_source
            && matches!(
                self.format,
                InputFormat::RustComments | InputFormat::CComments | InputFormat::GenericComments
            )
        {
            comments::independent_prefix(source)
        } else {
            0
        }
    }

    pub(super) fn independent_auto_prefix(self, source: &str) -> Option<(usize, Self)> {
        if !self.auto {
            return None;
        }
        let (bytes, view) = match self.format {
            InputFormat::RustComments | InputFormat::CComments | InputFormat::GenericComments => {
                (comments::independent_prefix(source), self)
            }
            InputFormat::Raw
                if source
                    .trim_start_matches([' ', '\t', '\r', '\n'])
                    .starts_with("//") =>
            {
                (comments::independent_prefix(source), self)
            }
            InputFormat::Raw | InputFormat::Markdown => {
                let plain = markdown::independent_prefix(source, true);
                if plain > 0 || self.format == InputFormat::Raw {
                    (plain, self.raw_pass())
                } else {
                    (markdown::independent_prefix(source, false), self)
                }
            }
            _ => return None,
        };
        (bytes > 0).then_some((bytes, view))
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

    pub(super) fn fits_parser_budget(self, source: &str) -> bool {
        self.format != InputFormat::Markdown
            || markdown::fits_parser_budget(source, self.line_local)
    }

    pub(super) fn local_markdown(self, syntax: markdown::LocalSyntax) -> Self {
        Self {
            local_markdown: Some(syntax),
            ..self
        }
    }

    pub(super) fn presentation(self, source: &str, literal: bool) -> Option<Self> {
        if !self.auto || literal {
            return None;
        }
        let has_markup = source
            .bytes()
            .any(|byte| matches!(byte, b'*' | b'_' | b'~' | b'[' | b'&' | b'\\'));
        let format = match self.format {
            InputFormat::Raw
                if source.lines().any(|line| {
                    let start = line.trim_start_matches([' ', '\t']);
                    start.starts_with("//") || start.starts_with("/*")
                }) =>
            {
                InputFormat::GenericComments
            }
            InputFormat::Raw if has_markup => InputFormat::Markdown,
            InputFormat::Raw => return None,
            InputFormat::Markdown
                if self.line_local
                    && markdown::independent_prefix(source, true) == source.len() =>
            {
                return None;
            }
            InputFormat::Markdown
                if !has_markup
                    && !source.contains('\n')
                    && !markdown::changes_whitespace(source)
                    && markdown::is_independent_line(source) =>
            {
                return None;
            }
            format => format,
        };
        Some(Self {
            auto: false,
            format,
            ..self
        })
    }

    pub fn visit<B>(
        self,
        source: &str,
        literal: bool,
        mut visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        let mut visit = |mut region: LogicalRegion<'_>| {
            region.shift_source(self.offset);
            visit(region)
        };
        if self.auto || self.uses_raw_source(literal) {
            InputFormat::Raw.visit(source, visit)
        } else if literal {
            comments::visit_physical(source, self.format, self.complete_source, visit)
        } else if !self.complete_source {
            comments::visit(source, self.format, false, self.line_local, visit)
        } else if let Some(syntax) = self.local_markdown {
            markdown::visit_local(source, syntax, &mut visit)
        } else {
            self.format.visit_regions(source, self.line_local, visit)
        }
    }
}
