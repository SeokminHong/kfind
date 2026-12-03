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
        }
    }
}

/// Input selection resolved from a scope or an expert format.
#[derive(Clone, Copy, Debug)]
pub struct InputView {
    format: InputFormat,
    restrict_to_comments: bool,
}

impl From<InputFormat> for InputView {
    fn from(format: InputFormat) -> Self {
        Self {
            format,
            restrict_to_comments: false,
        }
    }
}

impl InputView {
    pub fn uses_raw_source(self, literal: bool) -> bool {
        self.format == InputFormat::Raw || (literal && !self.restrict_to_comments)
    }

    pub(super) fn visit<B>(
        self,
        source: &str,
        literal: bool,
        visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        if self.uses_raw_source(literal) {
            InputFormat::Raw.visit(source, visit)
        } else if literal {
            comments::visit_physical(source, self.format, visit)
        } else {
            self.format.visit(source, visit)
        }
    }
}
