use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::{Parser, ValueEnum};
use kfind_cli::{BoundaryArg, ExpandArg, NormalizationArg, PosArg};
use kfind_data::{COMPONENT_RESOURCE_SOURCE_DIGEST, decode_component_resource};
use kfind_matcher::MorphMatcher;
use kfind_matcher::robust::{RecoveryDiagnostics, RobustMatch, RobustMatcher, RobustnessPolicy};
use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};
use serde_json::json;

const SEARCH_BLOCK_BYTES: usize = 128 * 1024;

#[derive(Clone, Copy, ValueEnum)]
enum Policy {
    Off,
    Conservative,
    Exploratory,
}

#[derive(Parser)]
#[command(
    version,
    about = "UTF-8 원문에서 실험용 비표준 입력 복구를 검증합니다."
)]
struct Args {
    query: String,
    /// UTF-8 파일 경로입니다. 기본값 -는 표준 입력입니다.
    #[arg(default_value = "-")]
    input: PathBuf,
    #[arg(long, value_enum, default_value = "off")]
    policy: Policy,
    #[arg(long, value_enum, default_value = "auto")]
    pos: PosArg,
    #[arg(long, value_enum, default_value = "smart")]
    boundary: BoundaryArg,
    #[arg(long, value_enum, default_value = "inflection")]
    expand: ExpandArg,
    #[arg(long, value_enum, default_value = "nfc")]
    normalization: NormalizationArg,
    #[arg(long)]
    full_pos: Option<PathBuf>,
    #[arg(long)]
    component: Option<PathBuf>,
    #[cfg(feature = "contextual-evidence")]
    #[arg(long, conflicts_with = "frames")]
    syntax: bool,
    #[cfg(feature = "contextual-evidence")]
    #[arg(long)]
    frames: Option<PathBuf>,
    /// 상세 JSONL 대신 반환 건수를 출력합니다.
    #[arg(long)]
    count: bool,
    /// 복구 후보와 한도 진단을 표준 오류에 JSON으로 출력합니다.
    #[arg(long)]
    diagnostics: bool,
}

fn main() -> ExitCode {
    match search(Args::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("kfind-robust: {error}");
            ExitCode::from(2)
        }
    }
}

fn search(args: Args) -> Result<bool, Box<dyn std::error::Error>> {
    let full_pos = args.full_pos.as_ref().map(fs::read).transpose()?;
    let mut lexicons = Lexicons::embedded_with(full_pos.as_deref(), None)?;
    lexicons.load_enriched_predicates(
        "data/enriched/predicates.tsv",
        include_str!("../../../../data/enriched/predicates.tsv"),
    )?;
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(lexicons));
    let options = CompileOptions {
        expand: args.expand.into(),
        boundary: args.boundary.into(),
        global_pos: args.pos.coarse(),
        normalization: args.normalization.into(),
        ..CompileOptions::default()
    };
    let plan = Arc::new(compile_query(&args.query, &options, &analyzer)?);
    let component = args
        .component
        .as_ref()
        .map(|path| {
            decode_component_resource(
                &path.to_string_lossy(),
                fs::read(path)?,
                &COMPONENT_RESOURCE_SOURCE_DIGEST,
            )
            .map(Arc::new)
            .map_err(Box::<dyn std::error::Error>::from)
        })
        .transpose()?;
    let matcher = match &component {
        Some(resource)
            if plan.requires_component_resource() || plan.has_optional_component_programs() =>
        {
            MorphMatcher::with_component_resource(plan, resource.clone())?
        }
        _ => MorphMatcher::new(plan)?,
    };
    let policy = match args.policy {
        Policy::Off => RobustnessPolicy::Off,
        Policy::Conservative => RobustnessPolicy::Conservative,
        Policy::Exploratory => RobustnessPolicy::Exploratory,
    };
    let matcher = RobustMatcher::new(matcher, policy, component);
    #[cfg(feature = "contextual-evidence")]
    let frames = args
        .frames
        .as_ref()
        .map(fs::read)
        .transpose()?
        .map(|bytes| kfind_data::PredicateFrames::decode(&bytes))
        .transpose()?;

    let stdin = io::stdin();
    let mut input: Box<dyn BufRead> = if args.input.as_os_str() == "-" {
        Box::new(stdin.lock())
    } else {
        Box::new(BufReader::new(File::open(&args.input)?))
    };
    let mut out = BufWriter::new(io::stdout().lock());
    let mut block = String::new();
    let block_bytes = if args.query.contains(['\n', '\r']) {
        1
    } else {
        SEARCH_BLOCK_BYTES
    };
    let mut offset = 0;
    let mut count = 0;
    let mut counters = RecoveryDiagnostics::default();
    let mut recovery_status = matcher.initial_recovery_status();
    loop {
        while block.len() < block_bytes && input.read_line(&mut block)? != 0 {}
        if block.is_empty() {
            break;
        }
        #[cfg(feature = "contextual-evidence")]
        let (matches, report) = if args.syntax || frames.is_some() {
            matcher.find_all_precision_with_report(&block, frames.as_ref())?
        } else {
            matcher.find_all_with_report(&block)
        };
        #[cfg(not(feature = "contextual-evidence"))]
        let (matches, report) = matcher.find_all_with_report(&block);
        if args.diagnostics {
            recovery_status = recovery_status.max(report.status);
            let diagnostics = report.diagnostics;
            counters.anchor_hits += diagnostics.anchor_hits;
            counters.verification_attempts += diagnostics.verification_attempts;
            counters.window_rejections += diagnostics.window_rejections;
            counters.competing_surface_windows += diagnostics.competing_surface_windows;
            counters.plan_limit_reached |= diagnostics.plan_limit_reached;
            counters.spacing_context_unavailable |= diagnostics.spacing_context_unavailable;
            counters.contextual_window_rejections += diagnostics.contextual_window_rejections;
        }
        count += matches.len();
        if !args.count {
            for result in matches {
                write_match(&mut out, &matcher, result, offset)?;
            }
        }
        offset += block.len();
        block.clear();
    }
    if args.count {
        writeln!(out, "{count}")?;
    }
    if args.diagnostics {
        eprintln!(
            "{}",
            json!({
                "recovery_status": recovery_status.as_str(),
                "recovery_plan_error": matcher.recovery_plan_error().map(ToString::to_string),
                "anchor_hits": counters.anchor_hits,
                "verification_attempts": counters.verification_attempts,
                "window_rejections": counters.window_rejections,
                "competing_surface_windows": counters.competing_surface_windows,
                "plan_limit_reached": counters.plan_limit_reached,
                "spacing_context_unavailable": counters.spacing_context_unavailable,
                "contextual_window_rejections": counters.contextual_window_rejections,
            })
        );
    }
    out.flush()?;
    Ok(count != 0)
}

fn write_match(
    output: &mut impl Write,
    matcher: &RobustMatcher,
    result: RobustMatch,
    offset: usize,
) -> io::Result<()> {
    let span = &result.matched.span;
    let mut record = json!({"byte_start": offset + span.start, "byte_end": offset + span.end});
    if let Some(evidence) = result.recovery {
        let shifted = |range: std::ops::Range<usize>| offset + range.start..offset + range.end;
        let origins = evidence.analysis_match.atoms.iter().flat_map(|atom| &atom.origins)
            .map(|origin| {
                let analysis = &matcher.plan().atoms[0].analyses[usize::from(origin.analysis_index)];
                json!({
                    "lemma": analysis.lemma,
                    "pos": format!("{:?}", analysis.fine_pos),
                    "rule_path": origin.rule_path.iter().map(|rule| rule.as_str()).collect::<Vec<_>>(),
                })
            }).collect::<Vec<_>>();
        record["recovery"] = json!({
            "rule_id": evidence.rule.id(),
            "supporting_rule_ids": evidence.supporting_rules.iter().map(|rule| rule.id()).collect::<Vec<_>>(),
            "edit_cost": evidence.edit_cost,
            "raw_window": shifted(evidence.raw_window),
            "raw_edit": shifted(evidence.raw_edit),
            "analysis_input": evidence.analysis_input,
            "analysis_edit": evidence.analysis_edit,
            "analysis_match": evidence.analysis_match.span,
            "origins": origins,
            "verification": format!("{:?}", evidence.verification),
            "contextual_incomplete": evidence.contextual_incomplete,
            "raw_contextual_range": evidence.raw_contextual_range.map(shifted),
            "atoms": result.matched.atoms.iter().zip(&evidence.analysis_match.atoms)
                .map(|(raw, analysis)| json!({
                    "raw_core": shifted(raw.core.clone()),
                    "raw_token": shifted(raw.token.clone()),
                    "analysis_core": analysis.core,
                    "analysis_token": analysis.token,
                })).collect::<Vec<_>>(),
        });
        #[cfg(feature = "contextual-evidence")]
        if let Some(proof) = evidence.raw_construction {
            record["recovery"]["raw_construction"] = json!({
                "requirement": format!("{:?}", proof.requirement),
                "support": format!("{:?}", proof.support),
                "anchor": shifted(proof.anchor),
                "analyzed": shifted(proof.analyzed),
            });
        }
    }
    serde_json::to_writer(&mut *output, &record)?;
    writeln!(output)
}
