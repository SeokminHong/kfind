use std::ops::Range;

use kfind::expert::{EngineExt, MatcherExt};
use kfind::{ContextualConstructionMatch, ContextualDisposition, PredicateFrames};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::{
    Kfind,
    options::parse_compile_options,
    output::{Utf16Offsets, serialize_matches},
};

#[wasm_bindgen(typescript_custom_section)]
const CONTEXTUAL_TYPES: &str = r#"
type ContextualRange = readonly [number, number];

export type ContextualDisposition = "Retain" | "CompetingFrameBetterSupported" | "CompetingArgumentAttribution" | "CompetingNominalAttribution" | "CompetingStructure";

export type FrameSupport =
    | "ResourceUnavailable"
    | "IdentityUnresolved"
    | "NoRecordedPattern"
    | "NoObservedCase"
    | "Partial"
    | "ObservedCasesSupported"
    | "ObservedCasesUnrecorded";

export interface ContextualSummary extends Span {
    readonly disposition: ContextualDisposition;
    readonly unavailable?: string;
    readonly partialSpan?: ContextualRange;
}

export interface ContextualHit extends ContextualSummary {
    readonly alternatives?: readonly ContextualAlternative[];
    readonly construction?: ContextualConstructionEvidence;
}

export interface ContextualConstructionEvidence {
    readonly requirement: "AdnominalHead" | "NominalizedClause" | "ObservedObjectAttribution";
    readonly support: "AdnominalHead" | "DeterminerHead" | "LexicalAdverb" | "NominativePredicate" | "AccusativePredicate" | "FrameAccusativePredicate";
    readonly anchor: ContextualRange;
    readonly analyzed: ContextualRange;
}

export interface ContextualAlternative {
    readonly role: string;
    readonly predicate: readonly [pos: string, lemma: string] | null;
    readonly supportsQueryOrigin: boolean | null;
    readonly subjects: readonly ContextualRange[];
    readonly objects: readonly ContextualRange[];
    readonly relativeClauses: readonly {
        readonly span: ContextualRange;
        readonly head: ContextualRange;
        readonly extentUncertain: boolean;
    }[];
    readonly compoundPredicates: readonly {
        readonly relation: string;
        readonly evidence: string;
        readonly host: ContextualRange;
        readonly auxiliary: ContextualRange;
        readonly ending: "Final" | "Connective" | "Adnominal" | "Unresolved";
    }[];
    readonly clauseArguments: readonly {
        readonly predicate: ContextualRange;
        readonly marker: string;
        readonly frameSupport: FrameSupport;
    }[];
    readonly frameSupport: FrameSupport;
}

export interface Kfind {
    compileContextual(query: string, options?: CompileOptions): ContextualMatcher;
}

export interface ContextualMatcher {
    readonly [kfindWasmInstance]: void;
}

export interface PredicateFrameResource {
    readonly [kfindWasmInstance]: void;
}
"#;

#[wasm_bindgen]
pub struct PredicateFrameResource(pub(crate) PredicateFrames);

#[wasm_bindgen]
impl PredicateFrameResource {
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8]) -> Result<PredicateFrameResource, JsError> {
        PredicateFrames::decode(bytes)
            .map(Self)
            .map_err(|error| JsError::new(&error.to_string()))
    }
}

#[wasm_bindgen]
pub struct ContextualMatcher(kfind::expert::ContextualMatcher);

#[wasm_bindgen]
impl Kfind {
    #[wasm_bindgen(js_name = compileContextual, skip_typescript)]
    pub fn compile_contextual(
        &self,
        query: &str,
        options: JsValue,
    ) -> Result<ContextualMatcher, JsError> {
        self.inner
            .compile_contextual(query, &parse_compile_options(options)?)
            .map(ContextualMatcher)
            .map_err(|error| JsError::new(&error.to_string()))
    }
}

#[wasm_bindgen]
impl ContextualMatcher {
    #[wasm_bindgen(js_name = findAll, unchecked_return_type = "readonly ContextualHit[]")]
    pub fn find_all(
        &self,
        text: &str,
        frames: &PredicateFrameResource,
        precision: Option<bool>,
    ) -> Result<JsValue, JsError> {
        self.find_all_with_resource(text, Some(&frames.0), precision == Some(true))
    }

    #[wasm_bindgen(js_name = findAllWithSyntax, unchecked_return_type = "readonly ContextualHit[]")]
    pub fn find_all_with_syntax(
        &self,
        text: &str,
        precision: Option<bool>,
    ) -> Result<JsValue, JsError> {
        self.find_all_with_resource(text, None, precision == Some(true))
    }

    #[wasm_bindgen(js_name = findAllPrecision, unchecked_return_type = "readonly Match[]")]
    pub fn find_all_precision(
        &self,
        text: &str,
        frames: &PredicateFrameResource,
    ) -> Result<JsValue, JsError> {
        let matches = self
            .0
            .find_all_precision(text, &frames.0)
            .map_err(|error| JsError::new(&error.to_string()))?;
        serialize_matches(text, &matches, self.0.plan())
    }

    #[wasm_bindgen(js_name = findAllSyntaxPrecision, unchecked_return_type = "readonly Match[]")]
    pub fn find_all_syntax_precision(&self, text: &str) -> Result<JsValue, JsError> {
        let matches = self
            .0
            .find_all_syntax_precision(text)
            .map_err(|error| JsError::new(&error.to_string()))?;
        serialize_matches(text, &matches, self.0.plan())
    }

    #[wasm_bindgen(js_name = findAllSummary, unchecked_return_type = "readonly ContextualSummary[]")]
    pub fn find_all_summary(
        &self,
        text: &str,
        frames: &PredicateFrameResource,
        precision: Option<bool>,
    ) -> Result<JsValue, JsError> {
        self.find_all_summary_with_resource(text, Some(&frames.0), precision == Some(true))
    }

    #[wasm_bindgen(js_name = findAllSyntaxSummary, unchecked_return_type = "readonly ContextualSummary[]")]
    pub fn find_all_syntax_summary(
        &self,
        text: &str,
        precision: Option<bool>,
    ) -> Result<JsValue, JsError> {
        self.find_all_summary_with_resource(text, None, precision == Some(true))
    }
}

impl ContextualMatcher {
    fn find_all_summary_with_resource(
        &self,
        text: &str,
        frames: Option<&PredicateFrames>,
        precision: bool,
    ) -> Result<JsValue, JsError> {
        let summaries = self
            .0
            .find_all_summary(text, frames)
            .map_err(|error| JsError::new(&error.to_string()))?;
        let summaries: Vec<_> = summaries
            .into_iter()
            .filter(|hit| !precision || hit.disposition == ContextualDisposition::Retain)
            .collect();
        let offsets = Utf16Offsets::from_byte_offsets(
            text,
            summaries
                .iter()
                .flat_map(|hit| {
                    [hit.matched.span.start, hit.matched.span.end]
                        .into_iter()
                        .chain(
                            hit.partial_span
                                .iter()
                                .flat_map(|span| [span.start, span.end]),
                        )
                })
                .collect(),
        )
        .map_err(|error| JsError::new(&error))?;
        let output = summaries
            .into_iter()
            .map(|hit| {
                Ok::<_, String>(Summary {
                    start: offsets.get(hit.matched.span.start)?,
                    end: offsets.get(hit.matched.span.end)?,
                    disposition: format!("{:?}", hit.disposition),
                    unavailable: hit.unavailable.map(|reason| format!("{reason:?}")),
                    partial_span: hit
                        .partial_span
                        .map(|span| {
                            Ok::<_, String>([offsets.get(span.start)?, offsets.get(span.end)?])
                        })
                        .transpose()?,
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| JsError::new(&error))?;
        output
            .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
            .map_err(|error| JsError::new(&error.to_string()))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    start: usize,
    end: usize,
    disposition: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    unavailable: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    partial_span: Option<[usize; 2]>,
}

impl ContextualMatcher {
    fn find_all_with_resource(
        &self,
        text: &str,
        frames: Option<&PredicateFrames>,
        precision: bool,
    ) -> Result<JsValue, JsError> {
        let mut results = self
            .0
            .find_all_with_construction(text, frames)
            .map_err(|error| JsError::new(&error.to_string()))?;
        if precision {
            results.retain(|result| result.hit.disposition == ContextualDisposition::Retain);
        }
        let output = convert(text, results).map_err(|error| JsError::new(&error))?;
        output
            .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
            .map_err(|error| JsError::new(&error.to_string()))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
    start: usize,
    end: usize,
    disposition: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    alternatives: Option<Vec<Alternative>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unavailable: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    partial_span: Option<[usize; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    construction: Option<Construction>,
}

#[derive(Serialize)]
struct Construction {
    requirement: String,
    support: String,
    anchor: [usize; 2],
    analyzed: [usize; 2],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Alternative {
    role: String,
    predicate: Option<[Box<str>; 2]>,
    supports_query_origin: Option<bool>,
    subjects: Vec<[usize; 2]>,
    objects: Vec<[usize; 2]>,
    relative_clauses: Vec<RelativeClause>,
    compound_predicates: Vec<CompoundPredicate>,
    clause_arguments: Vec<ClauseArgument>,
    frame_support: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RelativeClause {
    span: [usize; 2],
    head: [usize; 2],
    extent_uncertain: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CompoundPredicate {
    relation: String,
    evidence: String,
    host: [usize; 2],
    auxiliary: [usize; 2],
    ending: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClauseArgument {
    predicate: [usize; 2],
    marker: Box<str>,
    frame_support: String,
}

fn convert(text: &str, results: Vec<ContextualConstructionMatch>) -> Result<Vec<Hit>, String> {
    let mut offsets = Vec::new();
    for ContextualConstructionMatch { hit, construction } in &results {
        offsets.extend([hit.matched.span.start, hit.matched.span.end]);
        if let Some(span) = &hit.partial_span {
            offsets.extend([span.start, span.end]);
        }
        if let Some(proof) = construction {
            offsets.extend([
                proof.anchor.start,
                proof.anchor.end,
                proof.analyzed.start,
                proof.analyzed.end,
            ]);
        }
        if let Ok(alternatives) = &hit.alternatives {
            for span in alternatives.iter().flat_map(|alt| {
                alt.observed_subjects
                    .iter()
                    .chain(&alt.observed_objects)
                    .chain(
                        alt.clause_arguments
                            .iter()
                            .map(|argument| &argument.predicate),
                    )
                    .chain(
                        alt.relative_clauses
                            .iter()
                            .flat_map(|clause| [&clause.span, &clause.head]),
                    )
                    .chain(
                        alt.compound_predicates
                            .iter()
                            .flat_map(|compound| [&compound.host, &compound.auxiliary]),
                    )
            }) {
                offsets.extend([span.start, span.end]);
            }
        }
    }
    let offsets = Utf16Offsets::from_byte_offsets(text, offsets)?;
    let unit =
        |span: Range<usize>| Ok::<_, String>([offsets.get(span.start)?, offsets.get(span.end)?]);
    results
        .into_iter()
        .map(|ContextualConstructionMatch { hit, construction }| {
            let [start, end] = unit(hit.matched.span)?;
            let disposition = format!("{:?}", hit.disposition);
            match hit.alternatives {
                Ok(alternatives) => Ok(Hit {
                    start,
                    end,
                    disposition,
                    alternatives: Some(
                        alternatives
                            .into_iter()
                            .map(|alternative| {
                                Ok::<_, String>(Alternative {
                                    role: format!("{:?}", alternative.role),
                                    predicate: alternative
                                        .predicate
                                        .map(|p| [p.pos.as_str().into(), p.lemma]),
                                    supports_query_origin: alternative.supports_query_origin,
                                    subjects: alternative
                                        .observed_subjects
                                        .into_iter()
                                        .map(unit)
                                        .collect::<Result<_, _>>()?,
                                    objects: alternative
                                        .observed_objects
                                        .into_iter()
                                        .map(unit)
                                        .collect::<Result<_, _>>()?,
                                    relative_clauses: alternative
                                        .relative_clauses
                                        .into_iter()
                                        .map(|clause| {
                                            Ok::<_, String>(RelativeClause {
                                                span: unit(clause.span)?,
                                                head: unit(clause.head)?,
                                                extent_uncertain: clause.extent_uncertain,
                                            })
                                        })
                                        .collect::<Result<_, _>>()?,
                                    compound_predicates: alternative
                                        .compound_predicates
                                        .into_iter()
                                        .map(|compound| {
                                            Ok::<_, String>(CompoundPredicate {
                                                relation: format!("{:?}", compound.relation),
                                                evidence: format!("{:?}", compound.evidence),
                                                host: unit(compound.host)?,
                                                auxiliary: unit(compound.auxiliary)?,
                                                ending: format!("{:?}", compound.ending),
                                            })
                                        })
                                        .collect::<Result<_, _>>()?,
                                    frame_support: format!("{:?}", alternative.frame_support),
                                    clause_arguments: alternative
                                        .clause_arguments
                                        .into_iter()
                                        .map(|argument| {
                                            Ok::<_, String>(ClauseArgument {
                                                predicate: unit(argument.predicate)?,
                                                marker: argument.marker,
                                                frame_support: format!(
                                                    "{:?}",
                                                    argument.frame_support
                                                ),
                                            })
                                        })
                                        .collect::<Result<_, _>>()?,
                                })
                            })
                            .collect::<Result<_, _>>()?,
                    ),
                    unavailable: None,
                    partial_span: hit.partial_span.map(unit).transpose()?,
                    construction: construction
                        .map(|proof| {
                            Ok::<_, String>(Construction {
                                requirement: format!("{:?}", proof.requirement),
                                support: format!("{:?}", proof.support),
                                anchor: unit(proof.anchor)?,
                                analyzed: unit(proof.analyzed)?,
                            })
                        })
                        .transpose()?,
                }),
                Err(reason) => Ok(Hit {
                    start,
                    end,
                    disposition,
                    alternatives: None,
                    unavailable: Some(format!("{reason:?}")),
                    partial_span: None,
                    construction: None,
                }),
            }
        })
        .collect()
}
