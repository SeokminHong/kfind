use std::fs;
use std::io::{self, BufRead, Write};
use std::sync::Arc;

use kfind_data::{COMPONENT_RESOURCE_SOURCE_DIGEST, PredicateFrames, decode_component_resource};
use kfind_matcher::{ContextualDisposition, MorphMatcher};
use kfind_morph::{CoarsePos, ConstraintResolver};
use kfind_query::{
    CompileOptions, LexiconQueryAnalyzer, Lexicons, NormalizationMode, compile_query,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Task {
    id: String,
    query: String,
    pos: Option<String>,
    text: String,
    #[serde(default)]
    precision: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [full_pos, component, frames] = args.as_slice() else {
        return Err(
            "사용법 kfind-contextual-evidence FULL_POS COMPONENT FRAMES|-
표준 입력으로 id, query, text 필드가 있는 JSONL을 읽습니다."
                .into(),
        );
    };
    let mut lexicons = Lexicons::embedded_with(Some(&fs::read(full_pos)?), None)?;
    lexicons.load_enriched_predicates(
        "data/enriched/predicates.tsv",
        include_str!("../../../../data/enriched/predicates.tsv"),
    )?;
    let analyzer = LexiconQueryAnalyzer::new(Arc::new(lexicons));
    let component = Arc::new(decode_component_resource(
        component,
        fs::read(component)?,
        &COMPONENT_RESOURCE_SOURCE_DIGEST,
    )?);
    let resolver = ConstraintResolver::new(Arc::clone(&component));
    let frames = if frames == "-" {
        None
    } else {
        Some(PredicateFrames::decode(&fs::read(frames)?)?)
    };
    let mut output = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let task: Task = serde_json::from_str(&line?)?;
        let options = CompileOptions {
            normalization: NormalizationMode::Canonical,
            global_pos: match task.pos.as_deref() {
                None => None,
                Some("verb") => Some(CoarsePos::Verb),
                Some("adjective") => Some(CoarsePos::Adjective),
                Some("noun") => Some(CoarsePos::Noun),
                Some("adverb") => Some(CoarsePos::Adverb),
                Some("determiner") => Some(CoarsePos::Determiner),
                Some("numeral") => Some(CoarsePos::Numeral),
                Some("pronoun") => Some(CoarsePos::Pronoun),
                Some("particle") => Some(CoarsePos::Particle),
                Some("interjection") => Some(CoarsePos::Interjection),
                Some("literal") => Some(CoarsePos::Literal),
                Some(_) => return Err("지원하지 않는 품사입니다".into()),
            },
            ..CompileOptions::default()
        };
        let plan = Arc::new(compile_query(&task.query, &options, &analyzer)?);
        let matcher =
            if plan.requires_component_resource() || plan.has_optional_component_programs() {
                MorphMatcher::with_component_resource(plan, Arc::clone(&component))?
            } else {
                MorphMatcher::new(plan)?
            };
        let results = matcher
            .find_all_with_contextual_construction(&task.text, Some(&resolver), frames.as_ref())?
            .into_iter()
            .filter(|result| !task.precision || result.hit.disposition == ContextualDisposition::Retain)
            .map(|result| {
                let hit = result.hit;
                let construction = result.construction;
                let span = hit.matched.span;
                let disposition = format!("{:?}", hit.disposition);
                match hit.alternatives {
                    Ok(alternatives) => {
                        let mut result = json!({
                        "start": span.start, "end": span.end, "disposition": disposition,
                        "alternatives": alternatives.into_iter().map(|alt| json!({
                            "role": format!("{:?}", alt.role),
                            "predicate": alt.predicate.map(|p| [p.pos.as_str(), &p.lemma].map(str::to_owned)),
                            "supportsQueryOrigin": alt.supports_query_origin,
                            "subjects": alt.observed_subjects.into_iter().map(|span| [span.start, span.end]).collect::<Vec<_>>(),
                            "objects": alt.observed_objects.into_iter().map(|span| [span.start, span.end]).collect::<Vec<_>>(),
                            "relativeClauses": alt.relative_clauses.into_iter().map(|clause| json!({
                                "span": [clause.span.start, clause.span.end],
                                "head": [clause.head.start, clause.head.end],
                                "extentUncertain": clause.extent_uncertain,
                            })).collect::<Vec<_>>(),
                            "compoundPredicates": alt.compound_predicates.into_iter().map(|compound| json!({
                                "relation": format!("{:?}", compound.relation),
                                "evidence": format!("{:?}", compound.evidence),
                                "host": [compound.host.start, compound.host.end],
                                "auxiliary": [compound.auxiliary.start, compound.auxiliary.end],
                                "ending": format!("{:?}", compound.ending),
                            })).collect::<Vec<_>>(),
                            "frameSupport": format!("{:?}", alt.frame_support),
                            "clauseArguments": alt.clause_arguments.into_iter().map(|argument| json!({
                                "predicate": [argument.predicate.start, argument.predicate.end],
                                "marker": argument.marker,
                                "frameSupport": format!("{:?}", argument.frame_support),
                            })).collect::<Vec<_>>(),
                        })).collect::<Vec<_>>(),
                        });
                        if let Some(scope) = hit.partial_span {
                            result["partialSpan"] = json!([scope.start, scope.end]);
                        }
                        if let Some(proof) = construction {
                            result["construction"] = json!({
                                "requirement": format!("{:?}", proof.requirement),
                                "support": format!("{:?}", proof.support),
                                "anchor": [proof.anchor.start, proof.anchor.end],
                                "analyzed": [proof.analyzed.start, proof.analyzed.end],
                            });
                        }
                        result
                    }
                    Err(reason) => json!({
                        "start": span.start, "end": span.end, "disposition": disposition,
                        "unavailable": format!("{reason:?}"),
                    }),
                }
            })
            .collect::<Vec<_>>();
        serde_json::to_writer(&mut output, &json!({ "id": task.id, "results": results }))?;
        writeln!(output)?;
    }
    Ok(())
}
