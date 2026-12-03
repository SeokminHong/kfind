use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use kfind::{
    Engine, InputScope, PhraseMatch, ResourceBundle, SearchMatcher, SearchMode, SearchQueryOptions,
    SearchStatus, SourceOptions,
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
    verification: &'static str,
}

struct Configuration {
    options: SearchQueryOptions,
    untagged: bool,
}

impl Configuration {
    fn compile(&self, engine: &Engine, query: &Query) -> Result<SearchMatcher> {
        let text = if self.untagged || self.options.mode == SearchMode::Literal {
            query.untagged_query.as_deref().unwrap_or(&query.query)
        } else {
            &query.query
        };
        let pos = if self.untagged || self.options.mode == SearchMode::Literal {
            None
        } else {
            query.pos.as_deref()
        };
        let tagged = match pos {
            Some("noun") => "n",
            Some("pronoun") => "pro",
            Some("numeral") => "num",
            Some("verb") => "v",
            Some("adjective") => "adj",
            Some("determiner") => "det",
            Some("adverb") => "adv",
            Some("particle") => "j",
            Some("interjection") => "intj",
            Some("literal") => "lit",
            Some(pos) => bail!("unknown POS {pos}"),
            None => return Ok(engine.compile(text, self.options)?),
        };
        Ok(engine.compile(&format!("{tagged}:{text}"), self.options)?)
    }

    fn search(
        matcher: &SearchMatcher,
        text: &str,
        verification: &mut SearchStatus,
    ) -> Vec<PhraseMatch> {
        let found = matcher.search(
            text,
            SourceOptions {
                scope: InputScope::Raw,
                ..SourceOptions::default()
            },
        );
        *verification = (*verification).max(found.progress.verification);
        found
            .matches
            .into_iter()
            .map(|hit| hit.routed.matched)
            .collect()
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
    let enriched = resource("KFIND_ENRICHED_PREDICATES")?;
    let frame_bytes = match precision.as_str() {
        "frame" => {
            Some(resource("KFIND_PREDICATE_FRAMES")?.context("KFIND_PREDICATE_FRAMES required")?)
        }
        "off" | "syntax" => None,
        _ => bail!("unknown precision {precision}"),
    };
    let resource_read_ns = resource_started.elapsed().as_nanos();
    let init_started = Instant::now();
    let mut engine = Engine::with_resources(ResourceBundle {
        full_pos: full_pos.as_deref(),
        component,
        enriched_predicates: enriched.as_deref().map(std::str::from_utf8).transpose()?,
    })?;
    if let Some(bytes) = &frame_bytes {
        engine.load_predicate_frames(bytes)?;
    }
    let initialization_ns = init_started.elapsed().as_nanos();
    let config = Configuration {
        options: SearchQueryOptions {
            mode: match (expand.as_str(), boundary.as_str()) {
                ("literal", _) => SearchMode::Literal,
                ("inflection" | "derivation", "smart") => SearchMode::Smart,
                ("inflection" | "derivation", "token") => SearchMode::Exact,
                ("inflection" | "derivation", "any") => SearchMode::Broad,
                _ => bail!("unknown search mode: {expand} {boundary}"),
            },
            fuzzy: match robust.as_str() {
                "off" => false,
                "exploratory" => true,
                _ => bail!("unknown recovery {robust}"),
            },
            precise: precision != "off",
            derived: expand == "derivation",
            ..SearchQueryOptions::default()
        },
        untagged: match tagging.as_str() {
            "untagged" => true,
            "explicit" => false,
            _ => bail!("unknown tagging mode {tagging}"),
        },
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
        let mut verification = SearchStatus::Complete;
        for document in documents {
            let started = Instant::now();
            let found = Configuration::search(
                matcher,
                &workload.documents[document].text,
                &mut verification,
            );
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
            structural_verification_incomplete: verification != SearchStatus::Complete,
            verification: verification.as_str(),
        });
    }
    let mut output = io::stdout().lock();
    let metadata = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "stages_ns": {
                "input": input_ns,
                "resource_read": resource_read_ns,
                "initialization": initialization_ns,
            },
    });
    let metadata = metadata.to_string();
    write!(
        output,
        "{},\"samples\":",
        metadata.strip_suffix('}').expect("JSON object")
    )?;
    let started = Instant::now();
    serde_json::to_writer(&mut output, &samples)?;
    write!(
        output,
        ",\"serialization_ns\":{}}}",
        started.elapsed().as_nanos()
    )?;
    Ok(())
}
