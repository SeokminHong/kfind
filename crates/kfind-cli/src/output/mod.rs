use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use kfind_query::QueryPlan;
use kfind_search::{FileSearchResult, SearchLineKind, SearchRecord};

use crate::args::ExplainArg;
use crate::{Args, ColorArg, Language};

mod explain;
mod json;
mod pager;
mod source;
mod text;

pub use pager::TerminalPager;
#[cfg(feature = "pager-memory-benchmark")]
pub use pager::{PagerMemoryReport, run_pager_memory_benchmark};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputMode {
    Standard,
    Count,
    FilesWithMatches,
    JsonLines,
    Quiet,
}

impl OutputMode {
    const fn from_args(args: &Args) -> Self {
        if args.quiet {
            Self::Quiet
        } else if args.files_with_matches {
            Self::FilesWithMatches
        } else if args.count {
            Self::Count
        } else if args.json {
            Self::JsonLines
        } else {
            Self::Standard
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FilenameMode {
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResolvedColor {
    Enabled,
    Disabled,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum FullPosStatus {
    Loaded { path: PathBuf },
    Preview { candidate_paths: Box<[PathBuf]> },
    NotRequired(FullPosNotRequiredReason),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FullPosNotRequiredReason {
    EmbeddedMode,
    LiteralQuery,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutputOptions {
    pub mode: OutputMode,
    pub filename: FilenameMode,
    pub default_with_filename: bool,
    pub line_number: bool,
    pub column: bool,
    pub explain_match: bool,
    pub color: ResolvedColor,
    pub language: Language,
}

impl Default for OutputOptions {
    fn default() -> Self {
        Self {
            mode: OutputMode::Standard,
            filename: FilenameMode::Auto,
            default_with_filename: false,
            line_number: false,
            column: false,
            explain_match: false,
            color: ResolvedColor::Disabled,
            language: Language::English,
        }
    }
}

impl OutputOptions {
    #[must_use]
    pub fn from_args(args: &Args, stdout_is_terminal: bool, multiple_inputs: bool) -> Self {
        Self::from_args_with_language(args, Language::English, stdout_is_terminal, multiple_inputs)
    }

    #[must_use]
    pub fn from_args_with_language(
        args: &Args,
        language: Language,
        stdout_is_terminal: bool,
        multiple_inputs: bool,
    ) -> Self {
        let mode = OutputMode::from_args(args);
        let filename = if args.with_filename {
            FilenameMode::Always
        } else if args.no_filename {
            FilenameMode::Never
        } else {
            FilenameMode::Auto
        };
        let color = match args.color {
            ColorArg::Always => ResolvedColor::Enabled,
            ColorArg::Never => ResolvedColor::Disabled,
            ColorArg::Auto if stdout_is_terminal && mode == OutputMode::Standard => {
                ResolvedColor::Enabled
            }
            ColorArg::Auto => ResolvedColor::Disabled,
        };
        Self {
            mode,
            filename,
            default_with_filename: multiple_inputs,
            line_number: args.line_number,
            column: args.column,
            explain_match: args.explain == Some(ExplainArg::Match),
            color,
            language,
        }
    }

    fn with_filename(self) -> bool {
        match self.filename {
            FilenameMode::Auto => self.default_with_filename,
            FilenameMode::Always => true,
            FilenameMode::Never => false,
        }
    }
}

pub struct OutputWriter<W> {
    writer: W,
    options: OutputOptions,
    terminal_pager: bool,
    json_batches: Option<json::MatchBatches>,
    text_batches: Option<text::MatchBatches>,
    pager_batches: Option<pager::MatchBatches>,
}

impl<W: Write> OutputWriter<W> {
    #[must_use]
    pub const fn new(writer: W, options: OutputOptions) -> Self {
        Self {
            writer,
            options,
            terminal_pager: false,
            json_batches: None,
            text_batches: None,
            pager_batches: None,
        }
    }

    pub(crate) const fn new_terminal_pager(writer: W, options: OutputOptions) -> Self {
        Self {
            writer,
            options,
            terminal_pager: true,
            json_batches: None,
            text_batches: None,
            pager_batches: None,
        }
    }

    pub fn write_query_plan(&mut self, plan: &QueryPlan) -> Result<(), OutputError> {
        explain::write_query_plan(&mut self.writer, plan, None, self.options.language)
            .map_err(OutputError::Io)
    }

    pub(crate) fn write_query_plan_with_full_pos(
        &mut self,
        plan: &QueryPlan,
        full_pos: &FullPosStatus,
    ) -> Result<(), OutputError> {
        explain::write_query_plan(
            &mut self.writer,
            plan,
            Some(full_pos),
            self.options.language,
        )
        .map_err(OutputError::Io)
    }

    pub fn write_file(
        &mut self,
        result: &FileSearchResult,
        plan: &QueryPlan,
    ) -> Result<(), OutputError> {
        self.discard_open_line();
        match self.options.mode {
            OutputMode::Standard => {
                for record in &result.records {
                    self.write_record(&result.path, record, plan)?;
                }
                Ok(())
            }
            OutputMode::Count => {
                text::write_count(&mut self.writer, result, self.options.with_filename())
                    .map_err(OutputError::Io)
            }
            OutputMode::FilesWithMatches => {
                text::write_filename_if_matched(&mut self.writer, result).map_err(OutputError::Io)
            }
            OutputMode::JsonLines => json::write_file(&mut self.writer, result, plan, self.options),
            OutputMode::Quiet => Ok(()),
        }
    }

    pub(crate) fn write_record(
        &mut self,
        path: &Path,
        record: &SearchRecord,
        plan: &QueryPlan,
    ) -> Result<(), OutputError> {
        match self.options.mode {
            OutputMode::Standard => {
                if self.terminal_pager {
                    return self
                        .write_pager_record(path, record, plan)
                        .map_err(OutputError::Io);
                }
                if let SearchRecord::MatchBatch(line) = record {
                    return self
                        .text_batches
                        .get_or_insert_with(Default::default)
                        .append(line, plan, self.options, line.source.len())
                        .map_err(OutputError::Io);
                }
                if let SearchRecord::Line(line) = record
                    && line.kind == SearchLineKind::Match
                    && let Some(batches) = self.text_batches.take()
                {
                    return batches
                        .finish(&mut self.writer, path, line, plan, self.options)
                        .map_err(OutputError::Io);
                }
                text::write_record(&mut self.writer, path, record, plan, self.options)
                    .map_err(OutputError::Io)
            }
            OutputMode::JsonLines => {
                if let SearchRecord::MatchBatch(line) = record {
                    return self
                        .json_batches
                        .get_or_insert_with(Default::default)
                        .append(line, plan);
                }
                if let SearchRecord::Line(line) = record
                    && line.kind == SearchLineKind::Match
                    && let Some(batches) = self.json_batches.take()
                {
                    return batches.finish(&mut self.writer, path, line, plan, self.options.column);
                }
                json::write_record(&mut self.writer, path, record, plan, self.options)
            }
            OutputMode::Count | OutputMode::FilesWithMatches | OutputMode::Quiet => Ok(()),
        }
    }

    pub(crate) fn discard_open_line(&mut self) {
        self.json_batches = None;
        self.text_batches = None;
        self.pager_batches = None;
    }

    fn write_pager_record(
        &mut self,
        path: &Path,
        record: &SearchRecord,
        plan: &QueryPlan,
    ) -> io::Result<()> {
        let (line, complete) = match record {
            SearchRecord::MatchBatch(line) => (line, false),
            SearchRecord::Line(line) => (line, true),
            SearchRecord::ContextBreak => return self.writer.write_all(b"--\n"),
        };
        let is_match = line.kind == SearchLineKind::Match;
        let mut batches = if is_match {
            self.pager_batches.take()
        } else {
            None
        }
        .unwrap_or_default();
        text::append_pager_matches(&mut batches, line)?;
        if is_match && self.options.explain_match {
            self.text_batches
                .get_or_insert_with(Default::default)
                .append(
                    line,
                    plan,
                    OutputOptions {
                        color: ResolvedColor::Disabled,
                        ..self.options
                    },
                    line.source.len(),
                )?;
        }
        if complete {
            text::finish_pager_line(batches, &mut self.writer, path, line, self.options)?;
            if is_match && let Some(explanations) = self.text_batches.take() {
                explanations.write_explanations(&mut self.writer)?;
            }
        } else {
            self.pager_batches = Some(batches);
        }
        Ok(())
    }

    pub fn flush(&mut self) -> Result<(), OutputError> {
        self.writer.flush().map_err(OutputError::Io)
    }

    #[must_use]
    pub fn into_inner(self) -> W {
        self.writer
    }
}

#[derive(Debug)]
pub enum OutputError {
    Io(io::Error),
    Json(serde_json::Error),
}

impl OutputError {
    #[must_use]
    pub fn is_broken_pipe(&self) -> bool {
        matches!(self, Self::Io(error) if error.kind() == io::ErrorKind::BrokenPipe)
    }
}

impl Display for OutputError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => Display::fmt(error, formatter),
            Self::Json(error) => write!(formatter, "failed to serialize JSON output: {error}"),
        }
    }
}

impl Error for OutputError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
        }
    }
}

pub(crate) fn write_safe_path(writer: &mut impl Write, path: &Path) -> io::Result<()> {
    text::write_safe_bytes(writer, &text::path_bytes(path))
}

pub(crate) fn write_safe_text(writer: &mut impl Write, value: &str) -> io::Result<()> {
    text::write_safe_bytes(writer, value.as_bytes())
}
