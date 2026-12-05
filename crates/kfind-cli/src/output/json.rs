use std::io::{self, Write};
use std::ops::Range;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kfind_matcher::structured::{AtomFragments, ProjectedPrecision, ProjectedRecovery};
use kfind_morph::CoarsePos;
use kfind_query::{QueryPlan, VerifiedSpan};
use kfind_search::{FileSearchResult, RecordSource, SearchLine, SearchLineKind, SearchRecord};
use serde::{Serialize, Serializer};

use super::explain::pos_label;
use super::source::content_range;
use super::text::{first_scalar_column, path_bytes};
use super::{OutputError, OutputOptions};

mod batches;
mod source;

pub(super) use self::batches::MatchBatches;
use self::source::JsonSource;

pub(super) fn write_file(
    writer: &mut impl Write,
    result: &FileSearchResult,
    plan: &QueryPlan,
    options: OutputOptions,
) -> Result<(), OutputError> {
    for record in &result.records {
        write_record(writer, &result.path, record, plan, options)?;
    }
    Ok(())
}

pub(super) fn write_record(
    writer: &mut impl Write,
    path: &Path,
    record: &SearchRecord,
    plan: &QueryPlan,
    options: OutputOptions,
) -> Result<(), OutputError> {
    match record {
        SearchRecord::Line(line) => {
            let value = JsonLine::new(path, line, plan, options.column).map_err(OutputError::Io)?;
            write_json_line(writer, &value)
        }
        SearchRecord::ContextBreak => {
            let value = JsonContextBreak {
                record_type: "context_break",
                path: JsonPath::new(path),
            };
            write_json_line(writer, &value)
        }
        SearchRecord::MatchBatch(_) => Err(OutputError::Io(io::Error::other(
            "match batch requires an open record consumer",
        ))),
    }
}

fn write_json_line(writer: &mut impl Write, value: &impl Serialize) -> Result<(), OutputError> {
    write_json_value(&mut *writer, value)?;
    writer.write_all(b"\n").map_err(OutputError::Io)
}

fn write_json_value(writer: impl Write, value: &impl Serialize) -> Result<(), OutputError> {
    serde_json::to_writer(writer, value).map_err(|error| {
        if let Some(kind) = error.io_error_kind() {
            OutputError::Io(io::Error::new(kind, error))
        } else {
            OutputError::Json(error)
        }
    })
}

#[derive(Serialize)]
struct JsonLineHeader {
    #[serde(rename = "type")]
    record_type: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    input_encoding: Option<&'static str>,
    #[serde(flatten)]
    path: JsonPath,
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context_kind: Option<&'static str>,
}

#[derive(Serialize)]
struct JsonLine<'a> {
    #[serde(flatten)]
    header: JsonLineHeader,
    #[serde(flatten)]
    text: JsonText<'a>,
    #[serde(skip_serializing_if = "JsonSpans::is_empty")]
    spans: JsonSpans<'a>,
    #[serde(skip_serializing_if = "JsonAlternatives::is_empty")]
    alternate_analyses: JsonAlternatives<'a>,
    offset_unit: &'static str,
    absolute_byte_offset: u64,
}

impl<'a> JsonLine<'a> {
    fn new(
        path: &Path,
        line: &'a SearchLine,
        plan: &'a QueryPlan,
        include_column: bool,
    ) -> io::Result<Self> {
        let is_match = line.kind == SearchLineKind::Match;
        let content = JsonSource::new(&line.source, content_range(&line.source)?)?;
        let offset_unit = if content.utf8 { "utf8-bytes" } else { "bytes" };
        let text = if content.utf8 {
            JsonText {
                text: Some(content),
                text_base64: None,
                encoding: None,
            }
        } else {
            JsonText {
                text: None,
                text_base64: Some(content),
                encoding: Some("bytes"),
            }
        };
        Ok(Self {
            header: JsonLineHeader {
                input_encoding: line.source.input_encoding(),
                record_type: if is_match { "match" } else { "context" },
                path: JsonPath::new(path),
                line: line.line_number,
                column: if include_column && is_match {
                    first_scalar_column(line)?
                } else {
                    None
                },
                context_kind: context_kind(line.kind),
            },
            text,
            spans: JsonSpans { line, plan },
            alternate_analyses: JsonAlternatives { line, plan },
            offset_unit,
            absolute_byte_offset: line.absolute_byte_offset,
        })
    }
}

#[derive(Serialize)]
struct JsonContextBreak {
    #[serde(rename = "type")]
    record_type: &'static str,
    #[serde(flatten)]
    path: JsonPath,
}

#[derive(Serialize)]
struct JsonPath {
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path_base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path_encoding: Option<&'static str>,
}

impl JsonPath {
    fn new(path: &Path) -> Self {
        let bytes = path_bytes(path);
        match std::str::from_utf8(&bytes) {
            Ok(path) => Self {
                path: Some(path.to_owned()),
                path_base64: None,
                path_encoding: None,
            },
            Err(_) => Self {
                path: None,
                path_base64: Some(STANDARD.encode(&bytes)),
                path_encoding: Some("bytes"),
            },
        }
    }
}

#[derive(Serialize)]
struct JsonText<'a> {
    text: Option<JsonSource<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text_base64: Option<JsonSource<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    encoding: Option<&'static str>,
}

#[derive(Serialize)]
struct JsonSpan<'a> {
    atom: usize,
    core: JsonRange,
    token: JsonRange,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    core_fragments: Vec<JsonRange>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    token_fragments: Vec<JsonRange>,
    surface: Option<JsonSource<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    surface_base64: Option<JsonSource<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    surface_encoding: Option<&'static str>,
    origins: Vec<JsonOrigin<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recovered: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    recoveries: Vec<JsonRecovery<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    precision: Option<JsonPrecision<'a>>,
}

#[derive(Clone, Copy, Default)]
struct MatchEvidence<'a> {
    recovered: bool,
    edits: &'a [ProjectedRecovery],
    precision: &'a [ProjectedPrecision],
}

impl<'a> JsonSpan<'a> {
    fn new(
        atom_index: usize,
        span: &'a VerifiedSpan,
        fragments: Option<&AtomFragments>,
        source: &'a RecordSource,
        plan: &'a QueryPlan,
        evidence: MatchEvidence<'a>,
    ) -> io::Result<Self> {
        let range = if span.token.start <= span.token.end && span.token.end <= source.len() {
            span.token.clone()
        } else {
            0..0
        };
        let surface = JsonSource::new(source, range)?;
        let (surface, surface_base64, surface_encoding) = if surface.utf8 {
            (Some(surface), None, None)
        } else {
            (None, Some(surface), Some("bytes"))
        };
        let origins = span
            .origins
            .iter()
            .map(|origin| {
                let analysis = plan
                    .atoms
                    .get(atom_index)
                    .and_then(|atom| atom.analyses.get(usize::from(origin.analysis_index)));
                JsonOrigin {
                    analysis_index: origin.analysis_index,
                    lemma: analysis
                        .filter(|analysis| analysis.coarse_pos != CoarsePos::Literal)
                        .map(|analysis| analysis.lemma.as_ref()),
                    pos: analysis.map(|analysis| pos_label(analysis.coarse_pos)),
                    source: analysis.map(|analysis| analysis.source.as_str()),
                    rules: origin.rule_path.iter().map(|rule| rule.as_str()).collect(),
                }
            })
            .collect();
        Ok(Self {
            atom: atom_index,
            core: JsonRange::from(span.core.clone()),
            token: JsonRange::from(span.token.clone()),
            recovered: evidence.recovered.then_some(true),
            recoveries: evidence
                .edits
                .iter()
                .filter(|edit| edit.query_atom_index == atom_index)
                .map(JsonRecovery::from)
                .collect(),
            precision: evidence
                .precision
                .iter()
                .find(|item| item.query_atom_index == atom_index)
                .map(JsonPrecision::from),
            core_fragments: fragments.map_or_else(Vec::new, |parts| {
                parts.core.iter().cloned().map(JsonRange::from).collect()
            }),
            token_fragments: fragments.map_or_else(Vec::new, |parts| {
                parts.token.iter().cloned().map(JsonRange::from).collect()
            }),
            surface_encoding,
            surface,
            surface_base64,
            origins,
        })
    }
}

struct JsonSpans<'a> {
    line: &'a SearchLine,
    plan: &'a QueryPlan,
}

impl JsonSpans<'_> {
    fn is_empty(&self) -> bool {
        self.line
            .matches
            .iter()
            .all(|matched| matched.atoms.is_empty())
    }
}

impl Serialize for JsonSpans<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(json_spans(self.line, self.plan))
    }
}

fn json_spans<'a>(
    line: &'a SearchLine,
    plan: &'a QueryPlan,
) -> impl Iterator<Item = SourceValue<JsonSpan<'a>>> {
    line.matches
        .iter()
        .enumerate()
        .flat_map(move |(match_index, matched)| {
            let evidence = line
                .evidence
                .binary_search_by_key(&match_index, |item| item.match_index)
                .ok()
                .map(|index| &line.evidence[index])
                .map_or_else(MatchEvidence::default, |evidence| MatchEvidence {
                    recovered: evidence.recovered,
                    edits: &evidence.edits,
                    precision: &evidence.precision,
                });
            matched
                .atoms
                .iter()
                .enumerate()
                .map(move |(position, span)| {
                    (
                        line.query_atom_indices
                            .get(match_index)
                            .and_then(|route| route.get(position))
                            .copied()
                            .unwrap_or(position),
                        span,
                        line.atom_fragments
                            .get(match_index)
                            .and_then(|atoms| atoms.get(position)),
                        evidence,
                    )
                })
        })
        .map(move |(atom_index, span, fragments, evidence)| {
            SourceValue(JsonSpan::new(
                atom_index,
                span,
                fragments,
                &line.source,
                plan,
                evidence,
            ))
        })
}

#[derive(Serialize)]
struct JsonAnalysis<'a> {
    range: JsonRange,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    fragments: Vec<JsonRange>,
    spans: Vec<SourceValue<JsonSpan<'a>>>,
}

struct SourceValue<T>(io::Result<T>);

impl<T: Serialize> Serialize for SourceValue<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0
            .as_ref()
            .map_err(serde::ser::Error::custom)?
            .serialize(serializer)
    }
}

struct JsonAlternatives<'a> {
    line: &'a SearchLine,
    plan: &'a QueryPlan,
}

impl JsonAlternatives<'_> {
    fn is_empty(&self) -> bool {
        self.line
            .evidence
            .iter()
            .all(|item| item.alternatives.is_empty())
    }
}

impl Serialize for JsonAlternatives<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(json_alternatives(self.line, self.plan))
    }
}

fn json_alternatives<'a>(
    line: &'a SearchLine,
    plan: &'a QueryPlan,
) -> impl Iterator<Item = JsonAnalysis<'a>> {
    line.evidence
        .iter()
        .flat_map(|evidence| &evidence.alternatives)
        .map(move |analysis| {
            let evidence = MatchEvidence {
                recovered: analysis.recovered,
                edits: &analysis.recoveries,
                precision: &analysis.precision,
            };
            JsonAnalysis {
                range: analysis.routed.matched.span.clone().into(),
                fragments: analysis
                    .fragments
                    .iter()
                    .cloned()
                    .map(JsonRange::from)
                    .collect(),
                spans: analysis
                    .routed
                    .matched
                    .atoms
                    .iter()
                    .enumerate()
                    .map(|(position, span)| {
                        let atom = analysis
                            .routed
                            .query_atom_indices
                            .get(position)
                            .copied()
                            .unwrap_or(position);
                        SourceValue(JsonSpan::new(
                            atom,
                            span,
                            analysis.atoms.get(position),
                            &line.source,
                            plan,
                            evidence,
                        ))
                    })
                    .collect(),
            }
        })
}

#[derive(Serialize)]
struct JsonPrecision<'a> {
    verification: &'static str,
    alternatives: Vec<JsonAlternative<'a>>,
}

#[derive(Serialize)]
struct JsonAlternative<'a> {
    role: &'static str,
    predicate: Option<&'a str>,
    predicate_pos: Option<&'static str>,
    supports_query_origin: Option<bool>,
    frame_support: &'static str,
    absolute_subjects: Vec<Vec<JsonRange>>,
    absolute_objects: Vec<Vec<JsonRange>>,
}

impl<'a> From<&'a ProjectedPrecision> for JsonPrecision<'a> {
    fn from(precision: &'a ProjectedPrecision) -> Self {
        let arguments = |ranges: &[Vec<Range<usize>>]| {
            ranges
                .iter()
                .map(|argument| argument.iter().cloned().map(JsonRange::from).collect())
                .collect()
        };
        Self {
            verification: precision.verification.as_str(),
            alternatives: precision
                .alternatives
                .iter()
                .map(|alternative| JsonAlternative {
                    role: alternative.role,
                    predicate: alternative.predicate.as_deref(),
                    predicate_pos: alternative.predicate_pos,
                    supports_query_origin: alternative.supports_query_origin,
                    frame_support: alternative.frame_support,
                    absolute_subjects: arguments(&alternative.subjects),
                    absolute_objects: arguments(&alternative.objects),
                })
                .collect(),
        }
    }
}

#[derive(Serialize)]
struct JsonRecovery<'a> {
    rule: &'static str,
    supporting_rules: &'a [&'static str],
    cost: u8,
    observed: &'a str,
    corrected: &'a str,
    absolute_source_edits: Vec<JsonRange>,
    verification: &'static str,
    contextual_incomplete: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    absolute_contextual_ranges: Vec<JsonRange>,
    #[cfg(feature = "contextual-evidence")]
    #[serde(skip_serializing_if = "Option::is_none")]
    construction: Option<JsonConstruction>,
}

#[cfg(feature = "contextual-evidence")]
#[derive(Serialize)]
struct JsonConstruction {
    requirement: &'static str,
    support: &'static str,
    absolute_anchor: Vec<JsonRange>,
    absolute_analyzed: Vec<JsonRange>,
}

impl<'a> From<&'a ProjectedRecovery> for JsonRecovery<'a> {
    fn from(recovery: &'a ProjectedRecovery) -> Self {
        let spans = |ranges: &[Range<usize>]| ranges.iter().cloned().map(JsonRange::from).collect();
        Self {
            rule: recovery.rule,
            supporting_rules: &recovery.supporting_rules,
            cost: recovery.cost,
            observed: &recovery.observed,
            corrected: &recovery.corrected,
            absolute_source_edits: spans(&recovery.source_edits),
            verification: recovery.verification,
            contextual_incomplete: recovery.contextual_incomplete,
            absolute_contextual_ranges: spans(&recovery.contextual_ranges),
            #[cfg(feature = "contextual-evidence")]
            construction: recovery
                .construction
                .as_ref()
                .map(|construction| JsonConstruction {
                    requirement: construction.requirement.as_str(),
                    support: construction.support.as_str(),
                    absolute_anchor: spans(&construction.anchor),
                    absolute_analyzed: spans(&construction.analyzed),
                }),
        }
    }
}

#[derive(Serialize)]
struct JsonRange {
    start: usize,
    end: usize,
}

impl From<Range<usize>> for JsonRange {
    fn from(range: Range<usize>) -> Self {
        Self {
            start: range.start,
            end: range.end,
        }
    }
}

#[derive(Serialize)]
struct JsonOrigin<'a> {
    analysis_index: u16,
    lemma: Option<&'a str>,
    pos: Option<&'static str>,
    source: Option<&'static str>,
    rules: Vec<&'a str>,
}

const fn context_kind(kind: SearchLineKind) -> Option<&'static str> {
    match kind {
        SearchLineKind::Match => None,
        SearchLineKind::BeforeContext => Some("before"),
        SearchLineKind::AfterContext => Some("after"),
        SearchLineKind::OtherContext => Some("other"),
    }
}
