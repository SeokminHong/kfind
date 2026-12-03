use kfind::expert::EngineExt as _;
use kfind::{
    CompileOptions, ContextualDisposition, Engine, NormalizationMode, PredicateFrames,
    ResourceBundle,
};
use std::{fs, hint::black_box, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [
        fixture,
        lexicon,
        component,
        predicates,
        frames,
        mode,
        remaining @ ..,
    ] = args.as_slice()
    else {
        return Err(
            "usage: measure-native TEXT POS COMPONENT PREDICATES FRAMES MODE [QUERY]".into(),
        );
    };
    let query = match remaining {
        [] => "먹다",
        [query] => query,
        _ => return Err("expected one optional query".into()),
    };
    let text = fs::read_to_string(fixture)?;
    let start = Instant::now();
    let lexicon = fs::read(lexicon)?;
    let component = fs::read(component)?;
    let predicates = fs::read_to_string(predicates)?;
    let engine = Engine::with_resources(ResourceBundle {
        full_pos: Some(&lexicon),
        component: Some(component),
        enriched_predicates: Some(&predicates),
    })?;
    let engine_ns = start.elapsed().as_nanos();
    let options = CompileOptions {
        normalization: NormalizationMode::Canonical,
        ..CompileOptions::default()
    };
    let mut first_hit_ns = None;
    let (frame_ns, counts, delays) = if mode == "smart" {
        let matcher = engine.compile_morphology(query, &options)?;
        let first = Instant::now();
        black_box(matcher.find_at(text.as_bytes(), 0));
        first_hit_ns = Some(first.elapsed().as_nanos());
        let (counts, delays) = observations(|| matcher.find_all(text.as_bytes()).len());
        (0, counts, delays)
    } else {
        let frame_start = Instant::now();
        let frames = if matches!(mode.as_str(), "syntax" | "syntax-precision") {
            None
        } else {
            Some(PredicateFrames::decode(&fs::read(frames)?)?)
        };
        let frame_ns = frames
            .as_ref()
            .map_or(0, |_| frame_start.elapsed().as_nanos());
        let matcher = engine.compile_contextual(query, &options)?;
        let (counts, delays) = observations(|| {
            if mode == "syntax-precision" {
                return black_box(matcher.find_all_syntax_precision(&text).unwrap()).len();
            }
            if mode == "match-only" {
                return black_box(
                    matcher
                        .find_all_precision(&text, frames.as_ref().unwrap())
                        .unwrap(),
                )
                .len();
            }
            if mode == "summary" {
                return black_box(matcher.find_all_summary(&text, frames.as_ref()).unwrap())
                    .iter()
                    .filter(|hit| hit.disposition == ContextualDisposition::Retain)
                    .count();
            }
            let matches = matcher
                .find_all_with_construction(&text, frames.as_ref())
                .unwrap();
            let matches = black_box(matches);
            if mode == "precision" {
                matches
                    .iter()
                    .filter(|result| result.hit.disposition == ContextualDisposition::Retain)
                    .count()
            } else {
                matches.len()
            }
        });
        (frame_ns, counts, delays)
    };
    println!("{engine_ns}\t{frame_ns}\t{first_hit_ns:?}\t{counts:?}\t{delays:?}");
    Ok(())
}

fn observations(mut run: impl FnMut() -> usize) -> (Vec<usize>, Vec<u128>) {
    (0..=21)
        .map(|_| {
            let start = Instant::now();
            let count = run();
            (black_box(count), start.elapsed().as_nanos())
        })
        .unzip()
}
