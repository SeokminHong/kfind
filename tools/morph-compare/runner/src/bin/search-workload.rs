use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use kfind::expert::{
    ContextualMatcher, EngineExt as _, MorphologyMatcher, RobustMatcher, RobustnessPolicy,
};
use kfind::{
    BoundaryPolicy, CoarsePos, CompileOptions, Engine, ExpandMode, NormalizationMode, PhraseMatch,
    PredicateFrames, ResourceBundle, SearchDiagnostics,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Deserialize)]
struct Document {
    text: String,
}

#[derive(Deserialize)]
struct Query {
    query: String,
    pos: Option<String>,
    document: Option<usize>,
    untagged_query: Option<String>,
}

#[derive(Deserialize)]
struct Workload {
    documents: Vec<Document>,
    queries: Vec<Query>,
    schedule: Vec<usize>,
}

#[derive(Serialize)]
struct Sample {
    query: usize,
    compile_ns: Option<u128>,
    search_ns: u128,
    result_ns: u128,
    total_ns: u128,
    candidate_documents: usize,
    hits: Option<Vec<[usize; 3]>>,
    structural_verification_incomplete: bool,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    recovery_rules: BTreeMap<&'static str, usize>,
}

struct Configuration {
    options: CompileOptions,
    untagged: bool,
    robustness: Option<RobustnessPolicy>,
    syntax: bool,
    frames: Option<PredicateFrames>,
}

enum Prepared {
    Standard(MorphologyMatcher),
    Contextual(ContextualMatcher),
    Robust(RobustMatcher),
}

impl Configuration {
    fn compile(&self, engine: &Engine, query: &Query) -> Result<Prepared> {
        let mut options = self.options.clone();
        if !self.untagged && options.expand != ExpandMode::Literal {
            options.global_pos = query
                .pos
                .as_deref()
                .map(|pos| {
                    Ok(match pos {
                        "noun" => CoarsePos::Noun,
                        "pronoun" => CoarsePos::Pronoun,
                        "numeral" => CoarsePos::Numeral,
                        "verb" => CoarsePos::Verb,
                        "adjective" => CoarsePos::Adjective,
                        "determiner" => CoarsePos::Determiner,
                        "adverb" => CoarsePos::Adverb,
                        "particle" => CoarsePos::Particle,
                        "interjection" => CoarsePos::Interjection,
                        "literal" => CoarsePos::Literal,
                        _ => bail!("unknown POS {pos}"),
                    })
                })
                .transpose()?;
        }
        let text = if self.untagged {
            query.untagged_query.as_deref().unwrap_or(&query.query)
        } else {
            &query.query
        };
        let matcher = if let Some(policy) = self.robustness {
            Prepared::Robust(engine.compile_robust(text, &options, policy)?)
        } else if self.syntax || self.frames.is_some() {
            Prepared::Contextual(engine.compile_contextual(text, &options)?)
        } else {
            Prepared::Standard(engine.compile_morphology(text, &options)?)
        };
        Ok(matcher)
    }

    fn search(
        &self,
        matcher: &Prepared,
        text: &str,
        incomplete: &mut bool,
        rules: &mut BTreeMap<&'static str, usize>,
    ) -> Result<Vec<PhraseMatch>> {
        Ok(match matcher {
            Prepared::Standard(matcher) => {
                let diagnostics = SearchDiagnostics::default();
                let matches = matcher.find_all_with_diagnostics(text.as_bytes(), &diagnostics);
                *incomplete |= diagnostics.structural_verification_incomplete();
                matches
            }
            Prepared::Contextual(matcher) => match &self.frames {
                Some(frames) => matcher.find_all_precision(text, frames)?,
                None => matcher.find_all_syntax_precision(text)?,
            },
            Prepared::Robust(matcher) => {
                let (matches, diagnostics) = if self.syntax || self.frames.is_some() {
                    matcher.find_all_precision(text, self.frames.as_ref())?
                } else {
                    matcher.find_all(text)
                };
                *incomplete |=
                    diagnostics.plan_limit_reached || diagnostics.spacing_context_unavailable;
                matches
                    .into_iter()
                    .map(|hit| {
                        if let Some(recovery) = hit.recovery {
                            *rules.entry(recovery.rule.id()).or_default() += 1;
                        }
                        hit.matched
                    })
                    .collect()
            }
        })
    }
}

fn resource(name: &str) -> Result<Option<Vec<u8>>> {
    std::env::var_os(name)
        .map(fs::read)
        .transpose()
        .with_context(|| name.to_owned())
}

fn main() -> Result<()> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [expand, boundary, tagging, robust, precision] = arguments.as_slice() else {
        bail!("usage: search-workload EXPAND BOUNDARY TAGGING ROBUST PRECISION < workload.json");
    };
    let configuration_started = Instant::now();
    let workload: Workload = serde_json::from_reader(io::stdin().lock())?;
    let input_ns = configuration_started.elapsed().as_nanos();
    let resource_started = Instant::now();
    let component = resource("KFIND_COMPONENT_RESOURCE")?;
    let full_pos = resource("KFIND_FULL_POS_LEXICON")?;
    let frame_bytes = match precision.as_str() {
        "frame" => {
            Some(resource("KFIND_PREDICATE_FRAMES")?.context("KFIND_PREDICATE_FRAMES required")?)
        }
        "off" | "syntax" => None,
        _ => bail!("unknown precision {precision}"),
    };
    let resource_read_ns = resource_started.elapsed().as_nanos();
    let init_started = Instant::now();
    let engine = Engine::with_resources(ResourceBundle {
        full_pos: full_pos.as_deref(),
        component,
        ..ResourceBundle::default()
    })?;
    let frames = frame_bytes
        .as_deref()
        .map(PredicateFrames::decode)
        .transpose()?;
    let initialization_ns = init_started.elapsed().as_nanos();
    let config = Configuration {
        options: CompileOptions {
            expand: match expand.as_str() {
                "literal" => ExpandMode::Literal,
                "inflection" => ExpandMode::Inflection,
                "derivation" => ExpandMode::Derivation,
                _ => bail!("unknown expansion {expand}"),
            },
            boundary: match boundary.as_str() {
                "smart" => BoundaryPolicy::Smart,
                "token" => BoundaryPolicy::Token,
                "any" => BoundaryPolicy::Any,
                _ => bail!("unknown boundary {boundary}"),
            },
            normalization: NormalizationMode::Canonical,
            ..CompileOptions::default()
        },
        untagged: match tagging.as_str() {
            "untagged" => true,
            "explicit" => false,
            _ => bail!("unknown tagging mode {tagging}"),
        },
        robustness: match robust.as_str() {
            "off" => None,
            "compiled-off" => Some(RobustnessPolicy::Off),
            "exploratory" => Some(RobustnessPolicy::Exploratory),
            _ => bail!("unknown recovery {robust}"),
        },
        syntax: precision == "syntax",
        frames,
    };

    let mut prepared = BTreeMap::new();
    let mut last_use = vec![None; workload.queries.len()];
    for (sample, &query) in workload.schedule.iter().enumerate() {
        last_use[query] = Some(sample);
    }
    let mut samples = Vec::with_capacity(workload.schedule.len());
    for (sample, index) in workload.schedule.into_iter().enumerate() {
        let query = &workload.queries[index];
        let total_started = Instant::now();
        let mut compile_ns = None;
        let first = !prepared.contains_key(&index);
        if let std::collections::btree_map::Entry::Vacant(entry) = prepared.entry(index) {
            let started = Instant::now();
            entry.insert(
                config
                    .compile(&engine, query)
                    .with_context(|| query.query.clone())?,
            );
            compile_ns = Some(started.elapsed().as_nanos());
        }
        let matcher = &prepared[&index];
        let documents = query
            .document
            .map_or(0..workload.documents.len(), |id| id..id + 1);
        let candidate_documents = documents.len();
        let mut search_ns = 0;
        let mut result_ns = 0;
        let mut hits = Vec::new();
        let mut incomplete = false;
        let mut rules = BTreeMap::new();
        for document in documents {
            let started = Instant::now();
            let found = config.search(
                matcher,
                &workload.documents[document].text,
                &mut incomplete,
                &mut rules,
            )?;
            search_ns += started.elapsed().as_nanos();
            let started = Instant::now();
            hits.extend(
                found
                    .into_iter()
                    .map(|hit| [document, hit.span.start, hit.span.end]),
            );
            result_ns += started.elapsed().as_nanos();
        }
        if last_use[index] == Some(sample) {
            prepared.remove(&index);
        }
        let total_ns = total_started.elapsed().as_nanos();
        samples.push(Sample {
            query: index,
            compile_ns,
            search_ns,
            result_ns,
            total_ns,
            candidate_documents,
            hits: first.then_some(hits),
            structural_verification_incomplete: incomplete,
            recovery_rules: rules,
        });
    }
    serde_json::to_writer(
        io::stdout().lock(),
        &json!({
            "version": env!("CARGO_PKG_VERSION"),
            "stages_ns": {
                "input": input_ns,
                "resource_read": resource_read_ns,
                "initialization": initialization_ns,
            },
            "samples": samples,
        }),
    )?;
    Ok(())
}
