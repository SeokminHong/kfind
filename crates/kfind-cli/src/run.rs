use std::borrow::Cow;
use std::env;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kfind_data::{
    COMPONENT_RESOURCE_SOURCE_DIGEST, ComponentResource, DataError, MAX_COMPONENT_RESOURCE_BYTES,
    MAX_POS_LEXICON_BYTES, PredicateFrameError, PredicateFrames, decode_component_resource,
    decode_pos_lexicon, parse_user_lexicon_toml,
};
use kfind_matcher::structured::{ComponentRequirement, SearchFeatures, SearchPolicyError};
use kfind_matcher::{MorphMatcherBuildError, SearchStatus};
use kfind_query::{
    CompileError, ExpandMode, LexiconQueryAnalyzer, Lexicons, compile_literal_query, compile_query,
    parse_query,
};
use kfind_search::{
    ExecutionOptions, InputEncoding, InputOptions, ResultOrder, SearchConfig, SearchEvent,
    SearchProgram, SearchRunError, SearchSummary, WalkOptions, execute_search_with_stdin,
    resolve_search_paths,
};
use serde::Serialize;

use crate::args::ExplainArg;
use crate::output::{FullPosNotRequiredReason, FullPosStatus, write_safe_path, write_safe_text};
use crate::{
    AgentHookError, Args, EncodingArg, InitError, Language, OutputError, OutputOptions,
    OutputWriter, SortArg,
};

const FULL_POS_FILE: &str = "lexicon.bin";
const COMPONENT_RESOURCE_FILE: &str = "morphology-component-compact.kfc";
const ENRICHED_PREDICATES_FILE: &str = "predicates.enriched.tsv";
const PREDICATE_FRAMES_FILE: &str = "krdict.kfpf";
const MAX_TEXT_RESOURCE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum ExitStatus {
    Match = 0,
    NoMatch = 1,
    Error = 2,
}

impl ExitStatus {
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }
}

pub fn run_with_io<R, W, E>(
    args: &Args,
    language: Language,
    stdin: R,
    stdout: &mut W,
    stderr: &mut E,
    stdin_is_terminal: bool,
    stdout_is_terminal: bool,
) -> Result<ExitStatus, CliError>
where
    R: Read,
    W: Write + Send,
    E: Write + Send,
{
    run_with_io_inner(
        args,
        language,
        stdin,
        stdout,
        stderr,
        stdin_is_terminal,
        stdout_is_terminal,
        false,
    )
}

#[doc(hidden)]
pub fn run_with_terminal_pager<R, W, E>(
    args: &Args,
    language: Language,
    stdin: R,
    stdout: &mut W,
    stderr: &mut E,
    stdin_is_terminal: bool,
    stdout_is_terminal: bool,
) -> Result<ExitStatus, CliError>
where
    R: Read,
    W: Write + Send,
    E: Write + Send,
{
    run_with_io_inner(
        args,
        language,
        stdin,
        stdout,
        stderr,
        stdin_is_terminal,
        stdout_is_terminal,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_with_io_inner<R, W, E>(
    args: &Args,
    language: Language,
    stdin: R,
    stdout: &mut W,
    stderr: &mut E,
    stdin_is_terminal: bool,
    stdout_is_terminal: bool,
    terminal_pager: bool,
) -> Result<ExitStatus, CliError>
where
    R: Read,
    W: Write + Send,
    E: Write + Send,
{
    if args.check_data {
        return check_data(args, stdout);
    }
    let query = args.query().ok_or(CliError::MissingQuery)?;
    let options = args.compile_options();
    let features = SearchFeatures::validate(
        options.boundary,
        options.normalization,
        args.fuzzy,
        args.precise,
    )
    .map_err(CliError::Policy)?;
    let full_pos_mode = if args.embedded {
        FullPosMode::Disabled(FullPosNotRequiredReason::EmbeddedMode)
    } else if options.requires_full_pos_lexicon() {
        FullPosMode::Auto
    } else {
        FullPosMode::Disabled(FullPosNotRequiredReason::LiteralQuery)
    };
    let loaded_lexicons = load_lexicons(args, full_pos_mode)?;
    let full_pos_status = loaded_lexicons.full_pos;
    let lexicons = Arc::new(loaded_lexicons.lexicons);
    let analyzer = LexiconQueryAnalyzer::new(lexicons);
    let plan = if args.literal {
        compile_literal_query(query, &analyzer)
    } else {
        compile_query(query, &options, &analyzer)
    }
    .map(Arc::new)
    .map_err(CliError::Compile)?;
    features.validate_plan(&plan).map_err(CliError::Policy)?;
    let component_path = match features.component_requirement(&plan) {
        ComponentRequirement::Required => Some(resolve_component_resource(args)?),
        ComponentRequirement::Optional => component_candidates(args)
            .into_iter()
            .find(|path| path.is_file()),
        ComponentRequirement::Unused => None,
    };
    let component = component_path
        .as_deref()
        .map(load_component_resource)
        .transpose()?
        .map(Arc::new);
    let frames = if features.precise()
        && let Some(path) = resolve_predicate_frames(args)
    {
        let bytes = fs::read(&path).map_err(|source| CliError::Read {
            path: path.clone(),
            source,
        })?;
        Some(Arc::new(
            PredicateFrames::decode(&bytes).map_err(|source| CliError::Frames { path, source })?,
        ))
    } else {
        None
    };
    let matcher = SearchProgram::compile(Arc::clone(&plan), component, features, frames)
        .map_err(CliError::Matcher)?;
    let paths = resolve_search_paths(&args.paths, stdin_is_terminal);
    let output_options = OutputOptions::from_args_with_language(
        args,
        language,
        stdout_is_terminal,
        should_print_filenames(&paths),
    );
    let mut output = if terminal_pager {
        OutputWriter::new_terminal_pager(stdout, output_options)
    } else {
        OutputWriter::new(stdout, output_options)
    };

    if args.explain == Some(ExplainArg::Query)
        && let Err(error) = output.write_query_plan_with_full_pos(&plan, &full_pos_status)
    {
        if error.is_broken_pipe() {
            return Ok(ExitStatus::Match);
        }
        return Err(CliError::Output(error));
    }

    let config = search_config(args, paths, terminal_pager);
    let mut record_limited = false;
    let mut first_output_flushed = false;
    let summary = execute_search_with_stdin(matcher, config, stdin, |event| {
        let wrote_result = match event {
            SearchEvent::FileStart { .. } => false,
            SearchEvent::Record { path, record } => {
                output
                    .write_record(path, record, &plan)
                    .map_err(output_error_as_io)?;
                !matches!(record, kfind_search::SearchRecord::MatchBatch(_))
            }
            SearchEvent::FileEnd(result) => {
                use kfind_matcher::structured::SearchEnumeration;
                if !args.quiet && result.progress.enumeration == SearchEnumeration::Limited {
                    record_limited = true;
                    stderr.write_all(b"kfind: ")?;
                    write_safe_path(stderr, &result.path)?;
                    writeln!(stderr, ": limited")?;
                }
                if result.progress.presentation_limited {
                    record_limited = true;
                    stderr.write_all(b"kfind: ")?;
                    write_safe_path(stderr, &result.path)?;
                    writeln!(stderr, ": presentation-limit")?;
                }
                if result.progress.verification != SearchStatus::Complete {
                    stderr.write_all(b"kfind: ")?;
                    write_safe_path(stderr, &result.path)?;
                    writeln!(stderr, ": {}", result.progress.verification.as_str())?;
                }
                output
                    .write_file(result, &plan)
                    .map_err(output_error_as_io)?;
                args.count || (args.files_with_matches && result.has_match())
            }
            SearchEvent::Issue(issue) => {
                output.discard_open_line();
                write_issue(stderr, issue, language)?;
                false
            }
        };
        if wrote_result && !first_output_flushed {
            output.flush().map_err(output_error_as_io)?;
            first_output_flushed = true;
        }
        Ok(())
    })
    .map_err(CliError::Search)?;

    if !summary.output_closed {
        if let Err(error) = output.flush()
            && !error.is_broken_pipe()
        {
            return Err(CliError::Output(error));
        }
        if args.explain == Some(ExplainArg::NoMatch)
            && summary.searched_files > 0
            && status_from_summary(summary) == ExitStatus::NoMatch
        {
            let suggest_pos = options.expand != ExpandMode::Literal
                && parse_query(query, &options)
                    .is_ok_and(|ast| ast.atoms.iter().all(|atom| atom.forced_pos.is_none()));
            write_no_match_hints(stderr, args, &full_pos_status, suggest_pos, language)?;
        }
        stderr.flush().map_err(CliError::Stderr)?;
    }
    Ok(if record_limited {
        ExitStatus::Error
    } else {
        status_from_summary(summary)
    })
}

fn write_no_match_hints(
    writer: &mut impl Write,
    args: &Args,
    full_pos: &FullPosStatus,
    suggest_pos: bool,
    language: Language,
) -> Result<(), CliError> {
    writer
        .write_all(
            language
                .select(
                    "No matches. These retry options have not been tested:\n",
                    "검색 결과가 없습니다. 다음 재검색 방법은 결과를 확인한 것이 아닙니다:\n",
                )
                .as_bytes(),
        )
        .map_err(CliError::Stderr)?;
    if !args.broad && !args.literal {
        writer
            .write_all(
                language
                    .select(
                        "  - Try --broad to include matches inside larger words.\n",
                        "  - 어절 내부까지 검색하려면 --broad를 사용해 보세요.\n",
                    )
                    .as_bytes(),
            )
            .map_err(CliError::Stderr)?;
    }
    if suggest_pos {
        writer.write_all(language.select(
            "  - Specify the intended part of speech with a query tag such as n: or v:.\n",
            "  - 의도한 품사를 n:, v: 같은 질의 태그로 지정해 보세요.\n",
        ).as_bytes()).map_err(CliError::Stderr)?;
    }
    if args.embedded {
        writer
            .write_all(
                language
                    .select(
                        "  - Retry without --embedded to use an available full POS lexicon.\n",
                        "  - full POS 사전을 사용하려면 --embedded 없이 다시 검색해 보세요.\n",
                    )
                    .as_bytes(),
            )
            .map_err(CliError::Stderr)?;
    } else if matches!(full_pos, FullPosStatus::Preview { .. }) {
        writer
            .write_all(
                language
                    .select(
                        "  - Run kfind --check-data to inspect the unavailable full POS lexicon.\n",
                        "  - 사용할 수 없는 full POS 사전은 kfind --check-data로 확인하세요.\n",
                    )
                    .as_bytes(),
            )
            .map_err(CliError::Stderr)?;
    }
    Ok(())
}

#[derive(Serialize)]
struct DataCheckReport {
    r#type: &'static str,
    status: &'static str,
    kfind_version: &'static str,
    full_pos: FullPosCheck,
    component: ComponentCheck,
}

#[derive(Serialize)]
struct FullPosCheck {
    path: String,
    schema_version: u32,
    entry_count: usize,
}

#[derive(Serialize)]
struct ComponentCheck {
    path: String,
    schema_version: u32,
    resource_version: String,
    surface_count: u32,
    analysis_count: u32,
}

fn check_data(args: &Args, stdout: &mut impl Write) -> Result<ExitStatus, CliError> {
    let full_pos_path = match resolve_full_pos(args)? {
        FullPosStatus::Loaded { path } => path,
        FullPosStatus::Preview { candidate_paths } => {
            return Err(CliError::MissingData(
                candidate_paths
                    .first()
                    .cloned()
                    .unwrap_or_else(|| PathBuf::from(FULL_POS_FILE)),
            ));
        }
        FullPosStatus::NotRequired(_) => unreachable!("data check always requires full POS"),
    };
    let full_pos_bytes = read_resource(&full_pos_path, MAX_POS_LEXICON_BYTES)?;
    let full_pos_stats = decode_pos_lexicon(&full_pos_bytes)
        .map_err(CliError::Data)?
        .stats();

    let component_path = resolve_component_resource(args)?;
    let component_bytes = read_resource(&component_path, MAX_COMPONENT_RESOURCE_BYTES)?;
    let component = decode_component_resource(
        &component_path.to_string_lossy(),
        component_bytes,
        &COMPONENT_RESOURCE_SOURCE_DIGEST,
    )
    .map_err(CliError::Data)?;
    let component_stats = component.stats();
    let report = DataCheckReport {
        r#type: "data-check",
        status: "ok",
        kfind_version: env!("CARGO_PKG_VERSION"),
        full_pos: FullPosCheck {
            path: full_pos_path.to_string_lossy().into_owned(),
            schema_version: full_pos_stats.schema_version,
            entry_count: full_pos_stats.entry_count,
        },
        component: ComponentCheck {
            path: component_path.to_string_lossy().into_owned(),
            schema_version: component_stats.schema_version,
            resource_version: component_stats.resource_version.clone(),
            surface_count: component_stats.surface_count,
            analysis_count: component_stats.analysis_count,
        },
    };

    if args.json {
        serde_json::to_writer(&mut *stdout, &report)
            .map_err(OutputError::Json)
            .map_err(CliError::Output)?;
        stdout
            .write_all(b"\n")
            .map_err(OutputError::Io)
            .map_err(CliError::Output)?;
    } else {
        stdout
            .write_all(b"kfind data: ok\nfull POS: ")
            .map_err(OutputError::Io)
            .map_err(CliError::Output)?;
        write_safe_path(stdout, &full_pos_path)
            .map_err(OutputError::Io)
            .map_err(CliError::Output)?;
        write!(
            stdout,
            " (schema {}, {} entries)\ncomponent: ",
            full_pos_stats.schema_version, full_pos_stats.entry_count
        )
        .map_err(OutputError::Io)
        .map_err(CliError::Output)?;
        write_safe_path(stdout, &component_path)
            .map_err(OutputError::Io)
            .map_err(CliError::Output)?;
        writeln!(
            stdout,
            " (schema {}, version {}, {} surfaces)",
            component_stats.schema_version,
            component_stats.resource_version,
            component_stats.surface_count
        )
        .map_err(OutputError::Io)
        .map_err(CliError::Output)?;
    }
    Ok(ExitStatus::Match)
}

struct LoadedLexicons {
    lexicons: Lexicons,
    full_pos: FullPosStatus,
}

#[derive(Clone, Copy)]
enum FullPosMode {
    Auto,
    Disabled(FullPosNotRequiredReason),
}

fn load_lexicons(args: &Args, full_pos_mode: FullPosMode) -> Result<LoadedLexicons, CliError> {
    let mut lexicons = Lexicons::embedded().map_err(CliError::Data)?;
    if !args.embedded
        && !args.literal
        && let Some(path) = resolve_enriched_predicates(args)
    {
        let source = read_text_resource(&path, MAX_TEXT_RESOURCE_BYTES)?;
        lexicons
            .load_enriched_predicates(&path.to_string_lossy(), &source)
            .map_err(CliError::Data)?;
    }
    let full_pos = match full_pos_mode {
        FullPosMode::Auto => {
            let resolved_full_pos = resolve_full_pos(args)?;
            if let FullPosStatus::Loaded { path } = &resolved_full_pos {
                let bytes = read_resource(path, MAX_POS_LEXICON_BYTES)?;
                lexicons.load_full_pos(&bytes).map_err(CliError::Data)?;
            }
            resolved_full_pos
        }
        FullPosMode::Disabled(reason) => FullPosStatus::NotRequired(reason),
    };
    if !args.literal
        && let Some(path) = user_lexicon_path(args)
    {
        let source = read_text_resource(&path, MAX_TEXT_RESOURCE_BYTES)?;
        let user = parse_user_lexicon_toml(&path.to_string_lossy(), &source, lexicons.rules())
            .map_err(CliError::Data)?;
        lexicons.merge_user(&user);
    }
    Ok(LoadedLexicons { lexicons, full_pos })
}

fn resolve_enriched_predicates(args: &Args) -> Option<PathBuf> {
    if let Some(directory) = &args.data_dir {
        return directory
            .join(ENRICHED_PREDICATES_FILE)
            .is_file()
            .then(|| directory.join(ENRICHED_PREDICATES_FILE));
    }
    let mut candidates = Vec::new();
    if let Some(directory) = env::var_os("KFIND_DATA_DIR") {
        push_candidate(
            &mut candidates,
            PathBuf::from(directory).join(ENRICHED_PREDICATES_FILE),
        );
    }
    candidates.extend(auto_data_candidates(ENRICHED_PREDICATES_FILE));
    push_candidate(
        &mut candidates,
        PathBuf::from("data/enriched").join("predicates.tsv"),
    );
    candidates.into_iter().find(|path| path.is_file())
}

fn load_component_resource(path: &Path) -> Result<ComponentResource, CliError> {
    let bytes = read_resource(path, MAX_COMPONENT_RESOURCE_BYTES)?;
    decode_component_resource(
        &path.to_string_lossy(),
        bytes,
        &COMPONENT_RESOURCE_SOURCE_DIGEST,
    )
    .map_err(CliError::Data)
}

fn resolve_component_resource(args: &Args) -> Result<PathBuf, CliError> {
    require_component_candidate(component_candidates(args))
}

fn resolve_predicate_frames(args: &Args) -> Option<PathBuf> {
    let directory = args
        .data_dir
        .clone()
        .or_else(|| env::var_os("KFIND_DATA_DIR").map(PathBuf::from));
    if let Some(directory) = directory {
        let path = directory.join(PREDICATE_FRAMES_FILE);
        return path.is_file().then_some(path);
    }
    auto_data_candidates(PREDICATE_FRAMES_FILE)
        .into_iter()
        .find(|path| path.is_file())
}

fn component_candidates(args: &Args) -> Vec<PathBuf> {
    if let Some(directory) = &args.data_dir {
        return vec![directory.join(COMPONENT_RESOURCE_FILE)];
    }
    if let Some(directory) = env::var_os("KFIND_DATA_DIR") {
        return vec![PathBuf::from(directory).join(COMPONENT_RESOURCE_FILE)];
    }
    auto_component_candidates()
}

fn read_resource(path: &Path, limit: usize) -> Result<Vec<u8>, CliError> {
    let file = fs::File::open(path).map_err(|source| CliError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let metadata = file.metadata().map_err(|source| CliError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    if metadata.len() > limit as u64 {
        return Err(CliError::ResourceTooLarge {
            path: path.to_path_buf(),
            limit,
        });
    }

    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(metadata.len() as usize)
        .map_err(|source| CliError::Read {
            path: path.to_path_buf(),
            source: io::Error::other(source),
        })?;
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| CliError::Read {
            path: path.to_path_buf(),
            source,
        })?;
    if bytes.len() > limit {
        return Err(CliError::ResourceTooLarge {
            path: path.to_path_buf(),
            limit,
        });
    }
    Ok(bytes)
}

fn read_text_resource(path: &Path, limit: usize) -> Result<String, CliError> {
    String::from_utf8(read_resource(path, limit)?).map_err(|source| CliError::Read {
        path: path.to_path_buf(),
        source: io::Error::new(io::ErrorKind::InvalidData, source),
    })
}

fn require_component_candidate(candidates: Vec<PathBuf>) -> Result<PathBuf, CliError> {
    candidates
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .ok_or_else(|| CliError::MissingComponent(candidates.into_boxed_slice()))
}

fn auto_component_candidates() -> Vec<PathBuf> {
    auto_data_candidates(COMPONENT_RESOURCE_FILE)
}

fn resolve_full_pos(args: &Args) -> Result<FullPosStatus, CliError> {
    if let Some(directory) = &args.data_dir {
        let path = directory.join(FULL_POS_FILE);
        return if path.is_file() {
            Ok(FullPosStatus::Loaded { path })
        } else {
            Err(CliError::MissingData(path))
        };
    }

    Ok(select_full_pos(auto_full_pos_candidates()))
}

fn auto_full_pos_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(directory) = env::var_os("KFIND_DATA_DIR") {
        push_candidate(
            &mut candidates,
            PathBuf::from(directory).join(FULL_POS_FILE),
        );
    }
    if let Ok(executable) = env::current_exe()
        && let Some(prefix) = executable.parent().and_then(Path::parent)
    {
        push_candidate(
            &mut candidates,
            prefix.join("share/kfind").join(FULL_POS_FILE),
        );
    }
    if let Some(directory) = env::var_os("XDG_DATA_HOME") {
        push_candidate(
            &mut candidates,
            PathBuf::from(directory).join("kfind").join(FULL_POS_FILE),
        );
    } else if let Some(home) = env::var_os("HOME") {
        push_candidate(
            &mut candidates,
            PathBuf::from(home)
                .join(".local/share/kfind")
                .join(FULL_POS_FILE),
        );
    }
    for path in [
        PathBuf::from("data/generated/full-pos").join(FULL_POS_FILE),
        PathBuf::from("data/generated").join(FULL_POS_FILE),
        PathBuf::from("/opt/homebrew/share/kfind").join(FULL_POS_FILE),
        PathBuf::from("/usr/local/share/kfind").join(FULL_POS_FILE),
    ] {
        push_candidate(&mut candidates, path);
    }
    candidates
}

fn auto_data_candidates(file: &str) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(executable) = env::current_exe()
        && let Some(prefix) = executable.parent().and_then(Path::parent)
    {
        push_candidate(&mut candidates, prefix.join("share/kfind").join(file));
    }
    if let Some(directory) = env::var_os("XDG_DATA_HOME") {
        push_candidate(
            &mut candidates,
            PathBuf::from(directory).join("kfind").join(file),
        );
    } else if let Some(home) = env::var_os("HOME") {
        push_candidate(
            &mut candidates,
            PathBuf::from(home).join(".local/share/kfind").join(file),
        );
    }
    for path in [
        PathBuf::from("data/generated/component").join(file),
        PathBuf::from("data/generated").join(file),
        PathBuf::from("/opt/homebrew/share/kfind").join(file),
        PathBuf::from("/usr/local/share/kfind").join(file),
    ] {
        push_candidate(&mut candidates, path);
    }
    candidates
}

fn push_candidate(candidates: &mut Vec<PathBuf>, path: PathBuf) {
    if !candidates.contains(&path) {
        candidates.push(path);
    }
}

fn select_full_pos(candidates: Vec<PathBuf>) -> FullPosStatus {
    candidates
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .map_or_else(
            || FullPosStatus::Preview {
                candidate_paths: candidates.into_boxed_slice(),
            },
            |path| FullPosStatus::Loaded { path },
        )
}

fn user_lexicon_path(args: &Args) -> Option<PathBuf> {
    if let Some(path) = &args.user_lexicon {
        return Some(path.clone());
    }
    if let Some(path) = env::var_os("KFIND_USER_LEXICON") {
        return Some(PathBuf::from(path));
    }
    let path = if let Some(directory) = env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(directory).join("kfind/lexicon.toml")
    } else {
        PathBuf::from(env::var_os("HOME")?).join(".config/kfind/lexicon.toml")
    };
    path.is_file().then_some(path)
}

fn search_config(args: &Args, paths: Vec<PathBuf>, terminal_pager: bool) -> SearchConfig {
    let context = args.context.unwrap_or(0);
    let summary_mode = args.count || args.files_with_matches || args.quiet;
    SearchConfig {
        paths,
        walk: WalkOptions {
            hidden: args.hidden,
            no_ignore: args.no_ignore,
            threads: args.threads,
            globs: args.glob.clone(),
            selected_types: args.file_type.clone(),
            type_definitions: args.type_add.clone(),
            ..WalkOptions::default()
        },
        input: InputOptions {
            encoding: input_encoding(args.encoding),
            format: args.source_format(),
            before_context: args.before_context.unwrap_or(context),
            after_context: args.after_context.unwrap_or(context),
            capture_records: !summary_mode,
            capture_details: args.json,
            stream_matches: !terminal_pager,
            stop_after_first_match: args.files_with_matches || args.quiet,
        },
        execution: ExecutionOptions {
            quiet: args.quiet,
            order: match args.sort {
                Some(SortArg::Path) => ResultOrder::Path,
                None => ResultOrder::Unspecified,
            },
            ..ExecutionOptions::default()
        },
    }
}

const fn input_encoding(encoding: EncodingArg) -> InputEncoding {
    match encoding {
        EncodingArg::Auto => InputEncoding::Auto,
        EncodingArg::Utf8 => InputEncoding::Utf8,
        EncodingArg::Utf16le => InputEncoding::Utf16Le,
        EncodingArg::Utf16be => InputEncoding::Utf16Be,
        EncodingArg::EucKr => InputEncoding::EucKr,
    }
}

fn should_print_filenames(paths: &[PathBuf]) -> bool {
    paths.len() > 1
        || paths
            .iter()
            .any(|path| path != Path::new("-") && path.is_dir())
}

fn write_issue(
    writer: &mut impl Write,
    issue: &kfind_search::SearchIssue,
    language: Language,
) -> io::Result<()> {
    writer.write_all(b"kfind: ")?;
    if let Some(path) = &issue.path {
        write_safe_path(writer, path)?;
        writer.write_all(b": ")?;
    }
    write_safe_text(writer, search_issue_context(language, issue.kind))?;
    writer.write_all(b": ")?;
    write_safe_text(writer, &search_issue_detail(&issue.message, language))?;
    writer.write_all(b"\n")
}

const fn search_issue_context(
    language: Language,
    kind: kfind_search::SearchIssueKind,
) -> &'static str {
    match kind {
        kfind_search::SearchIssueKind::Walk => {
            language.select("file traversal failed", "파일 탐색 실패")
        }
        kfind_search::SearchIssueKind::Input => {
            language.select("input search failed", "입력 검색 실패")
        }
        kfind_search::SearchIssueKind::WorkerPanic => {
            language.select("search worker panicked", "검색 worker가 중단됨")
        }
    }
}

fn search_issue_detail(message: &str, language: Language) -> Cow<'_, str> {
    if language == Language::Korean {
        if let Some(detail) = message.strip_prefix("invalid input encoding: ") {
            return Cow::Owned(format!("입력 인코딩이 올바르지 않습니다: {detail}"));
        }
        if let Some(limit) = message.strip_prefix("matches per line exceed limit ") {
            return Cow::Owned(format!("줄별 match 수가 제한 {limit}을 초과했습니다"));
        }
        if message == "panic without a string payload" {
            return Cow::Borrowed("문자열 정보 없이 panic이 발생했습니다");
        }
        if message == "file search stream closed before completion" {
            return Cow::Borrowed("파일 검색 stream이 완료 전에 닫혔습니다");
        }
    }
    Cow::Borrowed(message)
}

fn output_error_as_io(error: OutputError) -> io::Error {
    match error {
        OutputError::Io(error) => error,
        OutputError::Json(error) => io::Error::other(error),
    }
}

const fn status_from_summary(summary: SearchSummary) -> ExitStatus {
    if summary.errors > 0 || summary.structurally_incomplete_files > 0 {
        ExitStatus::Error
    } else if summary.has_match || summary.output_closed {
        ExitStatus::Match
    } else {
        ExitStatus::NoMatch
    }
}

#[derive(Debug)]
pub enum CliError {
    AgentHook(AgentHookError),
    Init(InitError),
    MissingQuery,
    Policy(SearchPolicyError),
    Data(DataError),
    Frames {
        path: PathBuf,
        source: PredicateFrameError,
    },
    Compile(CompileError),
    Matcher(MorphMatcherBuildError),
    Search(SearchRunError),
    Output(OutputError),
    Read {
        path: PathBuf,
        source: io::Error,
    },
    ResourceTooLarge {
        path: PathBuf,
        limit: usize,
    },
    MissingData(PathBuf),
    MissingComponent(Box<[PathBuf]>),
    Stderr(io::Error),
}

impl Display for CliError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::AgentHook(error) => Display::fmt(error, formatter),
            Self::Init(error) => Display::fmt(error, formatter),
            Self::MissingQuery => formatter.write_str("a search query is required"),
            Self::Policy(error) => Display::fmt(error, formatter),
            Self::Data(error) => Display::fmt(error, formatter),
            Self::Frames { path, source } => write!(formatter, "{}: {source}", path.display()),
            Self::Compile(error) => Display::fmt(error, formatter),
            Self::Matcher(error) => Display::fmt(error, formatter),
            Self::Search(error) => Display::fmt(error, formatter),
            Self::Output(error) => Display::fmt(error, formatter),
            Self::Read { path, source } => {
                write!(formatter, "failed to read {}: {source}", path.display())
            }
            Self::ResourceTooLarge { path, limit } => write!(
                formatter,
                "resource {} exceeds the {limit}-byte size limit",
                path.display()
            ),
            Self::MissingData(path) => {
                write!(formatter, "full POS lexicon is missing: {}", path.display())
            }
            Self::MissingComponent(paths) => {
                formatter.write_str("component resource is missing")?;
                for path in paths {
                    write!(formatter, ": {}", path.display())?;
                }
                Ok(())
            }
            Self::Stderr(error) => write!(formatter, "failed to write diagnostics: {error}"),
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::AgentHook(error) => Some(error),
            Self::Init(error) => Some(error),
            Self::MissingQuery => None,
            Self::Policy(error) => Some(error),
            Self::Data(error) => Some(error),
            Self::Frames { source, .. } => Some(source),
            Self::Compile(error) => Some(error),
            Self::Matcher(error) => Some(error),
            Self::Search(error) => Some(error),
            Self::Output(error) => Some(error),
            Self::Read { source, .. } | Self::Stderr(source) => Some(source),
            Self::ResourceTooLarge { .. } | Self::MissingData(_) | Self::MissingComponent(_) => {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests;
