use std::ops::ControlFlow;

use super::{InputFormat, LogicalRegion, comments};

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
            Self::Auto | Self::Raw => InputFormat::Raw,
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
            restrict_to_comments: self == Self::Comments,
            complete_source: true,
            line_local: false,
        }
    }
}

/// Input selection resolved from a scope or an expert format.
#[derive(Clone, Copy, Debug)]
pub struct InputView {
    format: InputFormat,
    restrict_to_comments: bool,
    complete_source: bool,
    line_local: bool,
}

impl From<InputFormat> for InputView {
    fn from(format: InputFormat) -> Self {
        Self {
            format,
            restrict_to_comments: false,
            complete_source: true,
            line_local: false,
        }
    }
}

impl InputView {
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
        self.format == InputFormat::Raw || (literal && !self.restrict_to_comments)
    }

    pub fn visit<B>(
        self,
        source: &str,
        literal: bool,
        visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        if self.uses_raw_source(literal) {
            InputFormat::Raw.visit(source, visit)
        } else if literal {
            comments::visit_physical(source, self.format, self.complete_source, visit)
        } else if !self.complete_source {
            comments::visit(source, self.format, false, self.line_local, visit)
        } else {
            self.format.visit_regions(source, self.line_local, visit)
        }
    }
}
