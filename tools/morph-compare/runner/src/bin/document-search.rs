use std::fs;
use std::hint::black_box;
use std::time::Instant;

use anyhow::{Context, Result, ensure};
use kfind::expert::EngineExt as _;
use kfind::{BoundaryPolicy, CompileOptions, Engine, NormalizationMode, ResourceBundle};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
struct Workload {
    id: String,
    query: String,
    text: String,
}

#[derive(Serialize)]
struct Observation {
    id: String,
    bytes: usize,
    text_sha256: String,
    compile_ms: f64,
    first_hit_ms: f64,
    first_full_ms: f64,
    full_ms: Vec<f64>,
    hits: usize,
    ranges_sha256: String,
}

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [fixture, lexicon, component, predicates] = args.as_slice() else {
        anyhow::bail!("usage: document-search FIXTURE FULL_POS COMPONENT PREDICATES");
    };
    let workloads: Vec<Workload> = serde_json::from_slice(&fs::read(fixture)?)?;
    let start = Instant::now();
    let lexicon = fs::read(lexicon)?;
    let predicates = fs::read_to_string(predicates)?;
    let engine = Engine::with_resources(ResourceBundle {
        full_pos: Some(&lexicon),
        component: Some(fs::read(component)?),
        enriched_predicates: Some(&predicates),
    })?;
    let initialization_ms = start.elapsed().as_secs_f64() * 1000.0;
    let options = CompileOptions {
        boundary: BoundaryPolicy::Smart,
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let mut observations = Vec::with_capacity(workloads.len());
    for work in workloads {
        let bytes = work.text.as_bytes();
        let start = Instant::now();
        let matcher = engine
            .compile_morphology(&work.query, &options)
            .with_context(|| work.id.clone())?;
        let compile_ms = start.elapsed().as_secs_f64() * 1000.0;
        let start = Instant::now();
        let first = matcher.find_at(bytes, 0);
        let first_hit_ms = start.elapsed().as_secs_f64() * 1000.0;
        let start = Instant::now();
        let matches = matcher.find_all(bytes);
        let first_full_ms = start.elapsed().as_secs_f64() * 1000.0;
        ensure!(
            first.as_ref() == matches.first(),
            "inconsistent first hit for {}",
            work.id
        );

        let mut full_ms = Vec::with_capacity(21);
        for _ in 0..21 {
            let start = Instant::now();
            let found = black_box(matcher.find_all(black_box(bytes)));
            full_ms.push(start.elapsed().as_secs_f64() * 1000.0);
            ensure!(found == matches, "unstable full return for {}", work.id);
        }
        let ranges = matches
            .iter()
            .map(|record| [record.span.start, record.span.end])
            .collect::<Vec<_>>();
        observations.push(Observation {
            id: work.id,
            bytes: bytes.len(),
            text_sha256: format!("{:x}", Sha256::digest(bytes)),
            compile_ms,
            first_hit_ms,
            first_full_ms,
            full_ms,
            hits: ranges.len(),
            ranges_sha256: format!("{:x}", Sha256::digest(serde_json::to_vec(&ranges)?)),
        });
    }
    let report =
        serde_json::json!({"initialization_ms": initialization_ms, "observations": observations});
    println!("{report}");
    Ok(())
}
