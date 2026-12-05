//! Logical search regions and their mapping to the physical UTF-8 source.

#[cfg(feature = "robust")]
mod advanced;
#[cfg(feature = "robust")]
mod advanced_phrase;
mod comments;
mod markdown;
pub use markdown::RootCodeFence;
mod policy;
mod program;
mod progress;
mod projection;
mod scope;
mod sentence;

use std::fmt;
use std::ops::{ControlFlow, Range};
use std::str::FromStr;

pub use self::policy::{ComponentRequirement, SearchFeatures, SearchPolicyError};
pub use self::program::{PrecisionProfile, RawPrefixProgress, SearchProgram};
pub use self::progress::{SearchEnumeration, SearchProgress};
#[cfg(feature = "contextual-evidence")]
pub use self::projection::ProjectedConstruction;
use self::projection::RegionBuilder;
pub use self::projection::{
    AtomFragments, LogicalRegion, ProjectedAlternative, ProjectedAnalysis, ProjectedMatch,
    ProjectedPrecision, ProjectedRecovery, SourceMapping,
};
pub use self::scope::{InputScope, InputView};
use kfind_query::RoutedMatch;

use crate::morph::MatchMetadata;
use crate::{MatchLimitExceeded, MorphMatcher, SearchDiagnostics};

/// Selects which physical source regions contribute logical search text.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub enum InputFormat {
    #[default]
    Raw,
    Prose,
    Markdown,
    CComments,
    RustComments,
    HashComments,
    SqlComments,
    SemicolonComments,
    HtmlComments,
    /// Common comment markers for source without a language hint.
    GenericComments,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnknownInputFormat(String);

impl fmt::Display for UnknownInputFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "unknown input format {:?}", self.0)
    }
}

impl std::error::Error for UnknownInputFormat {}

impl FromStr for InputFormat {
    type Err = UnknownInputFormat;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "raw" => Ok(Self::Raw),
            "prose" => Ok(Self::Prose),
            "markdown" => Ok(Self::Markdown),
            "c-comments" => Ok(Self::CComments),
            "rust-comments" => Ok(Self::RustComments),
            "hash-comments" => Ok(Self::HashComments),
            "sql-comments" => Ok(Self::SqlComments),
            "semicolon-comments" => Ok(Self::SemicolonComments),
            "html-comments" => Ok(Self::HtmlComments),
            "generic-comments" => Ok(Self::GenericComments),
            _ => Err(UnknownInputFormat(value.to_owned())),
        }
    }
}

impl InputFormat {
    /// Identifies a format from a file extension without a leading dot.
    pub fn for_extension(extension: &str) -> Self {
        match extension {
            "md" | "markdown" => Self::Markdown,
            "rs" => Self::RustComments,
            "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hxx" => Self::CComments,
            "py" | "pyi" => Self::HashComments,
            "sql" => Self::SqlComments,
            "el" | "lisp" | "scm" => Self::SemicolonComments,
            "html" | "htm" => Self::HtmlComments,
            _ => Self::Raw,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Prose => "prose",
            Self::Markdown => "markdown",
            Self::CComments => "c-comments",
            Self::RustComments => "rust-comments",
            Self::HashComments => "hash-comments",
            Self::SqlComments => "sql-comments",
            Self::SemicolonComments => "semicolon-comments",
            Self::HtmlComments => "html-comments",
            Self::GenericComments => "generic-comments",
        }
    }

    /// Traverses independent regions in physical source order, with early exit.
    pub fn visit<B>(
        self,
        source: &str,
        visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        self.visit_regions(source, false, visit)
    }

    fn visit_regions<B>(
        self,
        source: &str,
        line_local: bool,
        mut visit: impl FnMut(LogicalRegion<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        match self {
            Self::Raw => visit(LogicalRegion::identity(source, 0)),
            Self::Markdown => markdown::visit_regions(
                source,
                line_local,
                false,
                markdown::DEFAULT_PARSER_WORKSPACE,
                &mut visit,
            ),
            Self::Prose => {
                let mut region = RegionBuilder::new(source);
                let mut offset = 0;
                for line in source.split_inclusive('\n') {
                    if line.trim().is_empty() {
                        region.flush(&mut visit)?;
                    } else {
                        region.source(offset..offset + line.len());
                    }
                    offset += line.len();
                }
                region.flush(&mut visit)
            }
            _ => comments::visit(source, self, true, line_local, None, visit),
        }
    }
}

impl MorphMatcher {
    /// Runs the compiled query on structured input and projects ranges to the source.
    pub fn find_all_structured(
        &self,
        source: &str,
        view: impl Into<InputView>,
        limit: usize,
        diagnostics: &SearchDiagnostics,
    ) -> Result<Vec<ProjectedMatch>, MatchLimitExceeded> {
        let mut matches = Vec::new();
        let completed = self.visit_structured_matches(source, view, diagnostics, |matched| {
            if matches.len() == limit {
                return false;
            }
            matches.push(matched);
            true
        });
        if completed {
            Ok(matches)
        } else {
            Err(MatchLimitExceeded { limit })
        }
    }

    /// Emits each matched source span and stops when the receiver returns false.
    pub fn visit_structured_spans(
        &self,
        source: &str,
        view: impl Into<InputView>,
        diagnostics: &SearchDiagnostics,
        mut emit: impl FnMut(Range<usize>) -> bool,
    ) -> bool {
        view.into()
            .visit_managed(
                source,
                self.plan().explicit_literal,
                Some(diagnostics),
                |region| {
                    if self.visit_matches(
                        region.text().as_bytes(),
                        MatchMetadata::SpanOnly,
                        diagnostics,
                        |matched, _| emit(region.cover(matched.span)),
                    ) {
                        ControlFlow::Continue(())
                    } else {
                        ControlFlow::Break(())
                    }
                },
            )
            .is_continue()
    }

    /// Emits each projected match and stops when the receiver returns false.
    pub fn visit_structured_matches(
        &self,
        source: &str,
        view: impl Into<InputView>,
        diagnostics: &SearchDiagnostics,
        emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> bool {
        self.visit_projected(
            source,
            view.into(),
            diagnostics,
            MatchMetadata::Provenance,
            false,
            emit,
        )
    }

    fn visit_projected(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        metadata: MatchMetadata,
        preserve_routes: bool,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> bool {
        view.visit_managed(
            source,
            self.plan().explicit_literal,
            Some(diagnostics),
            |region| {
                if self.visit_matches_from(
                    region.text().as_bytes(),
                    region.logical_start_at_source(view.match_start()),
                    metadata,
                    diagnostics,
                    preserve_routes,
                    |matched, mut route, alternatives| {
                        if route.is_empty() {
                            route.extend(0..matched.atoms.len());
                        }
                        let mut hit = region.project_match(RoutedMatch {
                            matched,
                            query_atom_indices: route,
                        });
                        hit.alternatives = alternatives
                            .into_iter()
                            .map(|route| ProjectedAnalysis::from(region.project_match(route)))
                            .collect();
                        emit(hit)
                    },
                ) {
                    ControlFlow::Continue(())
                } else {
                    ControlFlow::Break(())
                }
            },
        )
        .is_continue()
    }
}
