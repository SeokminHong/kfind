use std::path::PathBuf;

use clap::{ArgAction, ArgGroup, Parser, ValueEnum};
use kfind_morph::CoarsePos;
use kfind_query::{
    BoundaryPolicy, CompileOptionError, CompileOptionOverrides, CompileOptions, ExpandMode,
    NormalizationMode,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum PosArg {
    Auto,
    Noun,
    Pronoun,
    Numeral,
    Verb,
    Adjective,
    Determiner,
    Adverb,
    Particle,
    Interjection,
    Literal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum ExpandArg {
    Literal,
    Inflection,
    Derivation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum BoundaryArg {
    Smart,
    Token,
    Any,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum NormalizationArg {
    Nfc,
    Canonical,
    None,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum EncodingArg {
    Auto,
    #[value(name = "utf-8")]
    Utf8,
    #[value(name = "utf-16le")]
    Utf16le,
    #[value(name = "utf-16be")]
    Utf16be,
    EucKr,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum InputFormatArg {
    Raw,
    Auto,
    Prose,
    Markdown,
    CComments,
    RustComments,
    HashComments,
    SqlComments,
    SemicolonComments,
    HtmlComments,
}

impl From<InputFormatArg> for kfind_search::InputFormatSelection {
    fn from(arg: InputFormatArg) -> Self {
        use kfind_search::{InputFormat, InputFormatSelection};
        InputFormatSelection::Explicit(match arg {
            InputFormatArg::Raw => InputFormat::Raw,
            InputFormatArg::Auto => return InputFormatSelection::Auto,
            InputFormatArg::Prose => InputFormat::Prose,
            InputFormatArg::Markdown => InputFormat::Markdown,
            InputFormatArg::CComments => InputFormat::CComments,
            InputFormatArg::RustComments => InputFormat::RustComments,
            InputFormatArg::HashComments => InputFormat::HashComments,
            InputFormatArg::SqlComments => InputFormat::SqlComments,
            InputFormatArg::SemicolonComments => InputFormat::SemicolonComments,
            InputFormatArg::HtmlComments => InputFormat::HtmlComments,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum ColorArg {
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum SortArg {
    Path,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum ExplainArg {
    Query,
    Match,
    NoMatch,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, ValueEnum)]
pub enum AgentArg {
    ClaudeCode,
    Codex,
    Gemini,
    Custom,
}

/// Fast Korean lemma and inflection search for code and documents.
#[derive(Debug, Parser)]
#[command(
    name = "kfind",
    version,
    disable_help_flag = true,
    disable_version_flag = true,
    args_conflicts_with_subcommands = true,
    group(ArgGroup::new("boundary_mode").args(["exact", "broad", "boundary"])),
    group(ArgGroup::new("source_scope").args(["text", "comments", "raw", "input_format"])),
    group(ArgGroup::new("integration_mode").args(["init", "uninstall"]))
)]
pub struct Args {
    /// Korean lemma, `|` alternatives, short phrase, or tagged query.
    #[arg(required_unless_present_any = ["init", "uninstall", "check_data", "agent_hook"])]
    pub query: Option<String>,

    /// Files and directories to search. Defaults to stdin when piped, otherwise '.'.
    #[arg(value_name = "PATH", num_args = 0..)]
    pub paths: Vec<PathBuf>,

    /// Force one part of speech. Defaults to auto inference.
    #[arg(long, value_enum, hide = true)]
    pub pos: Option<PosArg>,

    /// Choose literal, inflection, or derivation expansion. Defaults to inflection.
    #[arg(long, value_enum, hide = true)]
    pub expand: Option<ExpandArg>,

    /// Choose smart, token, or unrestricted boundaries. Defaults to smart.
    #[arg(long, value_enum, hide = true)]
    pub boundary: Option<BoundaryArg>,

    /// Match inflected forms and particles at independent word boundaries.
    #[arg(long, conflicts_with = "literal")]
    pub exact: bool,

    /// Include matches inside larger words.
    #[arg(long, conflicts_with = "literal")]
    pub broad: bool,

    /// Include forms of related derived lemmas.
    #[arg(long, conflicts_with_all = ["expand", "literal"])]
    pub derived: bool,

    /// Recover nonstandard spelling and keystroke errors.
    #[arg(long, conflicts_with = "literal")]
    pub fuzzy: bool,

    /// Verify candidates using local syntax evidence.
    #[arg(long, conflicts_with = "literal")]
    pub precise: bool,

    /// Search the exact characters of the query anywhere in the source.
    #[arg(long, conflicts_with_all = ["boundary", "max_gap", "unicode_normalization"])]
    pub literal: bool,

    /// Use only the lexicon embedded in the binary.
    #[arg(long, hide = true)]
    pub embedded: bool,

    /// Maximum Unicode scalar gap between phrase atoms. Defaults to 24.
    #[arg(long)]
    pub max_gap: Option<usize>,

    /// Choose NFC, canonical NFC+NFD, or byte-exact matching. Defaults to canonical.
    #[arg(long, value_enum, hide = true)]
    pub unicode_normalization: Option<NormalizationArg>,

    #[arg(long, value_enum, default_value_t = EncodingArg::Auto)]
    pub encoding: EncodingArg,

    /// Search the raw source, logical text, or source comments. Auto uses the path extension.
    #[arg(long, value_enum, default_value_t = InputFormatArg::Raw, hide = true)]
    pub input_format: InputFormatArg,

    /// Search document text through Markdown formatting.
    #[arg(long)]
    pub text: bool,

    /// Search source comments.
    #[arg(long)]
    pub comments: bool,

    /// Search the entire source without interpreting its format.
    #[arg(long)]
    pub raw: bool,

    #[arg(long, value_name = "GLOB", action = ArgAction::Append)]
    pub glob: Vec<String>,

    #[arg(long = "type", value_name = "TYPE", action = ArgAction::Append)]
    pub file_type: Vec<String>,

    #[arg(long, value_name = "NAME:GLOB", action = ArgAction::Append)]
    pub type_add: Vec<String>,

    #[arg(long)]
    pub hidden: bool,

    #[arg(long)]
    pub no_ignore: bool,

    #[arg(long, value_name = "NUM")]
    pub threads: Option<usize>,

    #[arg(short = 'n', long)]
    pub line_number: bool,

    #[arg(short = 'H', long, conflicts_with = "no_filename")]
    pub with_filename: bool,

    #[arg(short = 'h', long, conflicts_with = "with_filename")]
    pub no_filename: bool,

    #[arg(short = 'C', long, value_name = "NUM")]
    pub context: Option<usize>,

    #[arg(short = 'B', long, value_name = "NUM")]
    pub before_context: Option<usize>,

    #[arg(short = 'A', long, value_name = "NUM")]
    pub after_context: Option<usize>,

    #[arg(short = 'l', long, conflicts_with_all = ["count", "quiet", "json"])]
    pub files_with_matches: bool,

    #[arg(short = 'c', long, conflicts_with_all = ["quiet", "json"])]
    pub count: bool,

    #[arg(short = 'q', long, conflicts_with = "json")]
    pub quiet: bool,

    #[arg(long)]
    pub json: bool,

    #[arg(long, value_enum, default_value_t = ColorArg::Auto)]
    pub color: ColorArg,

    /// Write terminal results directly instead of opening a pager.
    #[arg(long)]
    pub no_pager: bool,

    #[arg(long)]
    pub column: bool,

    #[arg(long, value_enum, conflicts_with_all = ["explain_query", "explain_match", "explain_no_match"])]
    pub explain: Option<ExplainArg>,

    #[arg(long, conflicts_with = "json", hide = true)]
    pub explain_query: bool,

    #[arg(long, hide = true)]
    pub explain_match: bool,

    #[arg(long, conflicts_with_all = ["json", "quiet"], hide = true)]
    pub explain_no_match: bool,

    #[arg(long, value_enum)]
    pub sort: Option<SortArg>,

    #[arg(long, value_name = "PATH")]
    pub data_dir: Option<PathBuf>,

    #[arg(long, value_name = "PATH")]
    pub user_lexicon: Option<PathBuf>,

    /// Validate installed full POS and component resources, then exit.
    #[arg(
        long,
        conflicts_with_all = [
            "query",
            "paths",
            "pos",
            "expand",
            "boundary",
            "exact",
            "broad",
            "derived",
            "fuzzy",
            "precise",
            "literal",
            "embedded",
            "max_gap",
            "unicode_normalization",
            "encoding",
            "input_format",
            "source_scope",
            "glob",
            "file_type",
            "type_add",
            "hidden",
            "no_ignore",
            "threads",
            "line_number",
            "with_filename",
            "no_filename",
            "context",
            "before_context",
            "after_context",
            "files_with_matches",
            "count",
            "quiet",
            "no_pager",
            "column",
            "explain",
            "explain_query",
            "explain_match",
            "explain_no_match",
            "sort",
            "user_lexicon",
            "init",
            "uninstall",
            "agent"
        ]
    )]
    pub check_data: bool,

    /// Initialize the kfind integration for coding agents in the current directory.
    #[arg(
        long,
        conflicts_with_all = [
            "query",
            "paths",
            "pos",
            "expand",
            "boundary",
            "exact",
            "broad",
            "derived",
            "fuzzy",
            "precise",
            "literal",
            "embedded",
            "max_gap",
            "unicode_normalization",
            "encoding",
            "input_format",
            "source_scope",
            "glob",
            "file_type",
            "type_add",
            "hidden",
            "no_ignore",
            "threads",
            "line_number",
            "with_filename",
            "no_filename",
            "context",
            "before_context",
            "after_context",
            "files_with_matches",
            "count",
            "quiet",
            "json",
            "color",
            "no_pager",
            "column",
            "explain",
            "explain_query",
            "explain_match",
            "explain_no_match",
            "sort",
            "data_dir",
            "user_lexicon",
            "check_data"
        ]
    )]
    pub init: bool,

    /// Remove the kfind integration for coding agents from the current directory.
    #[arg(
        long,
        conflicts_with_all = [
            "query",
            "paths",
            "pos",
            "expand",
            "boundary",
            "exact",
            "broad",
            "derived",
            "fuzzy",
            "precise",
            "literal",
            "embedded",
            "max_gap",
            "unicode_normalization",
            "encoding",
            "input_format",
            "source_scope",
            "glob",
            "file_type",
            "type_add",
            "hidden",
            "no_ignore",
            "threads",
            "line_number",
            "with_filename",
            "no_filename",
            "context",
            "before_context",
            "after_context",
            "files_with_matches",
            "count",
            "quiet",
            "json",
            "color",
            "no_pager",
            "column",
            "explain",
            "explain_query",
            "explain_match",
            "explain_no_match",
            "sort",
            "data_dir",
            "user_lexicon",
            "check_data"
        ]
    )]
    pub uninstall: bool,

    /// Select an integration target. Repeat to manage multiple agents.
    #[arg(
        long,
        value_enum,
        action = ArgAction::Append,
        requires = "integration_mode",
        conflicts_with = "query"
    )]
    pub agent: Vec<AgentArg>,

    /// Run as a coding-agent project hook.
    #[arg(long, hide = true, exclusive = true)]
    pub agent_hook: bool,

    #[arg(long, action = ArgAction::Help)]
    pub help: Option<bool>,

    #[arg(short = 'V', long, action = ArgAction::Version)]
    pub version: Option<bool>,
}

impl Args {
    pub fn query(&self) -> Option<&str> {
        self.query.as_deref()
    }

    pub fn source_format(&self) -> kfind_search::InputFormatSelection {
        use kfind_search::{InputFormatSelection, InputScope};
        if self.text {
            InputFormatSelection::Scope(InputScope::Text)
        } else if self.comments {
            InputFormatSelection::Scope(InputScope::Comments)
        } else {
            self.input_format.into()
        }
    }

    pub fn compile_options(&self) -> Result<CompileOptions, CompileOptionError> {
        CompileOptions::resolve(CompileOptionOverrides {
            expand: if self.derived {
                Some(ExpandMode::Derivation)
            } else {
                self.expand.map(ExpandMode::from)
            },
            boundary: self.boundary_policy(),
            pos: self.pos.and_then(PosArg::coarse),
            normalization: Some(
                self.unicode_normalization
                    .map_or(NormalizationMode::Canonical, NormalizationMode::from),
            ),
            max_gap: self.max_gap,
            literal: self.literal,
            ..CompileOptionOverrides::default()
        })
    }

    pub fn boundary_policy(&self) -> Option<BoundaryPolicy> {
        if self.exact {
            Some(BoundaryPolicy::Token)
        } else if self.broad {
            Some(BoundaryPolicy::Any)
        } else {
            self.boundary.map(BoundaryPolicy::from)
        }
    }
}

impl PosArg {
    pub const fn coarse(self) -> Option<CoarsePos> {
        match self {
            Self::Auto => None,
            Self::Noun => Some(CoarsePos::Noun),
            Self::Pronoun => Some(CoarsePos::Pronoun),
            Self::Numeral => Some(CoarsePos::Numeral),
            Self::Verb => Some(CoarsePos::Verb),
            Self::Adjective => Some(CoarsePos::Adjective),
            Self::Determiner => Some(CoarsePos::Determiner),
            Self::Adverb => Some(CoarsePos::Adverb),
            Self::Particle => Some(CoarsePos::Particle),
            Self::Interjection => Some(CoarsePos::Interjection),
            Self::Literal => Some(CoarsePos::Literal),
        }
    }
}

impl From<ExpandArg> for ExpandMode {
    fn from(value: ExpandArg) -> Self {
        match value {
            ExpandArg::Literal => Self::Literal,
            ExpandArg::Inflection => Self::Inflection,
            ExpandArg::Derivation => Self::Derivation,
        }
    }
}

impl From<BoundaryArg> for BoundaryPolicy {
    fn from(value: BoundaryArg) -> Self {
        match value {
            BoundaryArg::Smart => Self::Smart,
            BoundaryArg::Token => Self::Token,
            BoundaryArg::Any => Self::Any,
        }
    }
}

impl From<NormalizationArg> for NormalizationMode {
    fn from(value: NormalizationArg) -> Self {
        match value {
            NormalizationArg::Nfc => Self::Nfc,
            NormalizationArg::Canonical => Self::Canonical,
            NormalizationArg::None => Self::None,
        }
    }
}

#[cfg(test)]
mod tests;
