use std::io::Write;
use std::ops::Range;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kfind_matcher::structured::AtomFragments;
use kfind_query::{QueryPlan, VerifiedSpan};
use kfind_search::{FileSearchResult, SearchLine, SearchLineKind, SearchRecord};
use serde::Serialize;

use super::explain::pos_label;
use super::text::{first_scalar_column, line_content, path_bytes};
use super::{OutputError, OutputOptions};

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
            let value = JsonLine::new(path, line, plan, options.column);
            write_json_line(writer, &value)
        }
        SearchRecord::ContextBreak => {
            let value = JsonContextBreak {
                record_type: "context_break",
                path: JsonPath::new(path),
            };
            write_json_line(writer, &value)
        }
    }
}

fn write_json_line(writer: &mut impl Write, value: &impl Serialize) -> Result<(), OutputError> {
    let mut bytes = Vec::new();
    serde_json::to_writer(&mut bytes, value).map_err(OutputError::Json)?;
    bytes.push(b'\n');
    writer.write_all(&bytes).map_err(OutputError::Io)
}

#[derive(Serialize)]
struct JsonLine {
    #[serde(rename = "type")]
    record_type: &'static str,
    #[serde(flatten)]
    path: JsonPath,
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context_kind: Option<&'static str>,
    #[serde(flatten)]
    text: JsonText,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    spans: Vec<JsonSpan>,
    offset_unit: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    absolute_byte_offset: Option<u64>,
}

impl JsonLine {
    fn new(path: &Path, line: &SearchLine, plan: &QueryPlan, include_column: bool) -> Self {
        let is_match = line.kind == SearchLineKind::Match;
        let content = line_content(&line.bytes);
        let offset_unit = if std::str::from_utf8(content).is_ok() {
            "utf8-bytes"
        } else {
            "bytes"
        };
        Self {
            record_type: if is_match { "match" } else { "context" },
            path: JsonPath::new(path),
            line: line.line_number,
            column: (include_column && is_match)
                .then(|| first_scalar_column(line))
                .flatten(),
            context_kind: context_kind(line.kind),
            text: JsonText::new(content),
            spans: json_spans(line, plan),
            offset_unit,
            absolute_byte_offset: (!line.atom_fragments.is_empty())
                .then_some(line.absolute_byte_offset),
        }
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
struct JsonText {
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text_base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    encoding: Option<&'static str>,
}

impl JsonText {
    fn new(bytes: &[u8]) -> Self {
        match std::str::from_utf8(bytes) {
            Ok(text) => Self {
                text: Some(text.to_owned()),
                text_base64: None,
                encoding: None,
            },
            Err(_) => Self {
                text: None,
                text_base64: Some(STANDARD.encode(bytes)),
                encoding: Some("bytes"),
            },
        }
    }
}

#[derive(Serialize)]
struct JsonSpan {
    atom: usize,
    core: JsonRange,
    token: JsonRange,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    core_fragments: Vec<JsonRange>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    token_fragments: Vec<JsonRange>,
    surface: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    surface_base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    surface_encoding: Option<&'static str>,
    origins: Vec<JsonOrigin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recovered: Option<bool>,
}

impl JsonSpan {
    fn new(
        atom_index: usize,
        span: &VerifiedSpan,
        fragments: Option<&AtomFragments>,
        bytes: &[u8],
        plan: &QueryPlan,
        recovered: bool,
    ) -> Self {
        let surface_bytes = bytes.get(span.token.clone()).unwrap_or_default();
        let (surface, surface_base64, surface_encoding) = match std::str::from_utf8(surface_bytes) {
            Ok(surface) => (Some(surface.to_owned()), None, None),
            Err(_) => (None, Some(STANDARD.encode(surface_bytes)), Some("bytes")),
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
                    lemma: analysis.map(|analysis| analysis.lemma.to_string()),
                    pos: analysis.map(|analysis| pos_label(analysis.coarse_pos)),
                    rules: origin
                        .rule_path
                        .iter()
                        .map(|rule| rule.as_str().to_owned())
                        .collect(),
                }
            })
            .collect();
        Self {
            atom: atom_index,
            core: JsonRange::from(span.core.clone()),
            token: JsonRange::from(span.token.clone()),
            recovered: recovered.then_some(true),
            core_fragments: fragments.map_or_else(Vec::new, |parts| {
                parts.core.iter().cloned().map(JsonRange::from).collect()
            }),
            token_fragments: fragments.map_or_else(Vec::new, |parts| {
                parts.token.iter().cloned().map(JsonRange::from).collect()
            }),
            surface,
            surface_base64,
            surface_encoding,
            origins,
        }
    }
}

fn json_spans(line: &SearchLine, plan: &QueryPlan) -> Vec<JsonSpan> {
    line.matches
        .iter()
        .enumerate()
        .flat_map(|(match_index, matched)| {
            let recovered = line
                .recovered_match_indices
                .binary_search(&match_index)
                .is_ok();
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
                        recovered,
                    )
                })
        })
        .map(|(atom_index, span, fragments, recovered)| {
            JsonSpan::new(atom_index, span, fragments, &line.bytes, plan, recovered)
        })
        .collect()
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
struct JsonOrigin {
    analysis_index: u16,
    lemma: Option<String>,
    pos: Option<&'static str>,
    rules: Vec<String>,
}

const fn context_kind(kind: SearchLineKind) -> Option<&'static str> {
    match kind {
        SearchLineKind::Match => None,
        SearchLineKind::BeforeContext => Some("before"),
        SearchLineKind::AfterContext => Some("after"),
        SearchLineKind::OtherContext => Some("other"),
    }
}
