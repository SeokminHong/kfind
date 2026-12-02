use kfind::expert::QueryPlan;
use kfind::{PhraseMatch, RoutedMatch, RuleId};
use serde::{Serialize, Serializer};
use wasm_bindgen::{JsError, JsValue};

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct MatchOutput<'a> {
    start: usize,
    end: usize,
    atoms: Vec<AtomOutput<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    query_atom_indices: Option<&'a [usize]>,
}

pub fn serialize_matches(
    text: &str,
    matches: &[PhraseMatch],
    plan: &QueryPlan,
) -> Result<JsValue, JsError> {
    let output = convert_matches(text, matches, plan).map_err(|message| JsError::new(&message))?;
    serde_wasm_bindgen::to_value(&output)
        .map_err(|error| JsError::new(&format!("failed to serialize matches: {error}")))
}

pub fn serialize_match(
    text: &str,
    matched: &PhraseMatch,
    plan: &QueryPlan,
) -> Result<JsValue, JsError> {
    let mut output = convert_matches(text, std::slice::from_ref(matched), plan)
        .map_err(|message| JsError::new(&message))?;
    serde_wasm_bindgen::to_value(&output.pop().expect("one match was converted"))
        .map_err(|error| JsError::new(&format!("failed to serialize match: {error}")))
}

pub fn serialize_matches_with_diagnostics(
    text: &str,
    matches: &[PhraseMatch],
    plan: &QueryPlan,
    structural_verification_incomplete: bool,
) -> Result<JsValue, JsError> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct SearchOutput<'a> {
        matches: Vec<MatchOutput<'a>>,
        structural_verification_incomplete: bool,
    }
    let output = SearchOutput {
        matches: convert_matches(text, matches, plan).map_err(|message| JsError::new(&message))?,
        structural_verification_incomplete,
    };
    serde_wasm_bindgen::to_value(&output)
        .map_err(|error| JsError::new(&format!("failed to serialize matches: {error}")))
}

pub fn serialize_routed_matches(
    text: &str,
    routed: &[RoutedMatch],
    plan: &QueryPlan,
) -> Result<JsValue, JsError> {
    let output =
        convert_routed_matches(text, routed, plan).map_err(|message| JsError::new(&message))?;
    serde_wasm_bindgen::to_value(&output)
        .map_err(|error| JsError::new(&format!("failed to serialize matches: {error}")))
}

pub fn serialize_routed_match(
    text: &str,
    routed: &RoutedMatch,
    plan: &QueryPlan,
) -> Result<JsValue, JsError> {
    let mut output = convert_routed_matches(text, std::slice::from_ref(routed), plan)
        .map_err(|message| JsError::new(&message))?;
    serde_wasm_bindgen::to_value(&output.pop().expect("one match was converted"))
        .map_err(|error| JsError::new(&format!("failed to serialize match: {error}")))
}

pub fn serialize_routed_matches_with_diagnostics(
    text: &str,
    routed: &[RoutedMatch],
    plan: &QueryPlan,
    structural_verification_incomplete: bool,
) -> Result<JsValue, JsError> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct SearchOutput<'a> {
        matches: Vec<MatchOutput<'a>>,
        structural_verification_incomplete: bool,
    }
    let output = SearchOutput {
        matches: convert_routed_matches(text, routed, plan)
            .map_err(|message| JsError::new(&message))?,
        structural_verification_incomplete,
    };
    serde_wasm_bindgen::to_value(&output)
        .map_err(|error| JsError::new(&format!("failed to serialize matches: {error}")))
}

fn convert_routed_matches<'a>(
    text: &str,
    routed: &'a [RoutedMatch],
    plan: &'a QueryPlan,
) -> Result<Vec<MatchOutput<'a>>, String> {
    let entries = routed
        .iter()
        .map(|route| (&route.matched, Some(route.query_atom_indices.as_slice())));
    convert_matches_with_routes(text, entries, plan)
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct AtomOutput<'a> {
    core: SpanOutput,
    token: SpanOutput,
    origins: Vec<OriginOutput<'a>>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct SpanOutput {
    start: usize,
    end: usize,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct OriginOutput<'a> {
    analysis_index: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    lemma: Option<&'a str>,
    #[serde(serialize_with = "serialize_rule_path")]
    rule_path: &'a [RuleId],
}

fn serialize_rule_path<S: Serializer>(rules: &[RuleId], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(rules.iter().map(RuleId::as_str))
}

pub fn utf16_offset_to_byte(text: &str, offset: usize) -> Result<Option<usize>, JsError> {
    let mut utf16_offset = 0;
    for (byte_offset, character) in text.char_indices() {
        if utf16_offset == offset {
            return Ok(Some(byte_offset));
        }
        utf16_offset += character.len_utf16();
        if utf16_offset > offset {
            return Err(JsError::new("findAt offset splits a UTF-16 surrogate pair"));
        }
    }
    Ok((utf16_offset == offset).then_some(text.len()))
}

fn convert_matches<'a>(
    text: &str,
    matches: &'a [PhraseMatch],
    plan: &'a QueryPlan,
) -> Result<Vec<MatchOutput<'a>>, String> {
    convert_matches_with_routes(text, matches.iter().map(|matched| (matched, None)), plan)
}

fn convert_matches_with_routes<'a>(
    text: &str,
    matches: impl Iterator<Item = (&'a PhraseMatch, Option<&'a [usize]>)> + Clone,
    plan: &'a QueryPlan,
) -> Result<Vec<MatchOutput<'a>>, String> {
    let offsets = Utf16Offsets::new(text, matches.clone().map(|(matched, _)| matched))?;
    matches
        .map(|(matched, route)| {
            Ok(MatchOutput {
                start: offsets.get(matched.span.start)?,
                end: offsets.get(matched.span.end)?,
                query_atom_indices: if plan.graph.is_some() { route } else { None },
                atoms: matched
                    .atoms
                    .iter()
                    .enumerate()
                    .map(|(position, atom)| {
                        let atom_index = route.and_then(|route| route.get(position)).copied().unwrap_or(position);
                        Ok(AtomOutput {
                            core: SpanOutput {
                                start: offsets.get(atom.core.start)?,
                                end: offsets.get(atom.core.end)?,
                            },
                            token: SpanOutput {
                                start: offsets.get(atom.token.start)?,
                                end: offsets.get(atom.token.end)?,
                            },
                            origins: atom
                                .origins
                                .iter()
                                .map(|origin| {
                                    let lemma = if origin.rule_path.is_empty() {
                                        None
                                    } else {
                                        let analysis = plan
                                            .atoms
                                            .get(atom_index)
                                            .and_then(|atom| {
                                                atom.analyses
                                                    .get(usize::from(origin.analysis_index))
                                            })
                                            .ok_or_else(|| {
                                                format!(
                                                    "match origin references missing analysis {} for atom {atom_index}",
                                                    origin.analysis_index
                                                )
                                            })?;
                                        Some(analysis.lemma.as_ref())
                                    };
                                    Ok(OriginOutput {
                                        analysis_index: origin.analysis_index,
                                        lemma,
                                        rule_path: &origin.rule_path,
                                    })
                                })
                                .collect::<Result<_, String>>()?,
                        })
                    })
                    .collect::<Result<_, String>>()?,
            })
        })
        .collect()
}

pub(crate) struct Utf16Offsets {
    values: Vec<(usize, usize)>,
}

impl Utf16Offsets {
    fn new<'a>(text: &str, matches: impl Iterator<Item = &'a PhraseMatch>) -> Result<Self, String> {
        let mut byte_offsets = Vec::new();
        for matched in matches {
            byte_offsets.extend([matched.span.start, matched.span.end]);
            for atom in &matched.atoms {
                byte_offsets.extend([
                    atom.core.start,
                    atom.core.end,
                    atom.token.start,
                    atom.token.end,
                ]);
            }
        }
        Self::from_byte_offsets(text, byte_offsets)
    }

    pub(crate) fn from_byte_offsets(
        text: &str,
        mut byte_offsets: Vec<usize>,
    ) -> Result<Self, String> {
        byte_offsets.sort_unstable();
        byte_offsets.dedup();

        let mut previous_byte = 0;
        let mut utf16_offset = 0;
        let mut values = Vec::with_capacity(byte_offsets.len());
        for byte_offset in byte_offsets {
            if byte_offset > text.len() || !text.is_char_boundary(byte_offset) {
                return Err(format!(
                    "matcher returned invalid UTF-8 byte offset {byte_offset} for {} byte input",
                    text.len()
                ));
            }
            utf16_offset += text[previous_byte..byte_offset].encode_utf16().count();
            values.push((byte_offset, utf16_offset));
            previous_byte = byte_offset;
        }
        Ok(Self { values })
    }

    pub(crate) fn get(&self, byte_offset: usize) -> Result<usize, String> {
        self.values
            .binary_search_by_key(&byte_offset, |(byte, _)| *byte)
            .map(|index| self.values[index].1)
            .map_err(|_| format!("missing UTF-16 mapping for byte offset {byte_offset}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kfind::expert::MatcherExt;

    #[test]
    fn grouped_matches_include_the_chosen_query_atom_indices() {
        let engine = kfind::Engine::new().unwrap();
        let matcher = engine
            .compile(
                "(사과 | 배) 가격",
                &kfind::CompileOptions {
                    expand: kfind::ExpandMode::Literal,
                    boundary: kfind::BoundaryPolicy::Token,
                    phrase: kfind::PhrasePolicy { max_gap: 1 },
                    ..kfind::CompileOptions::default()
                },
            )
            .unwrap();
        let text = "배 가격";
        let routed = matcher.find_all_with_routes(text.as_bytes());
        let output = convert_routed_matches(text, &routed, matcher.plan()).unwrap();
        assert_eq!(output[0].query_atom_indices, Some([1, 2].as_slice()));
    }

    #[test]
    fn converts_utf8_byte_offsets_to_utf16_code_units() {
        let text = "😀 길을 걸어 갔다.";
        let start = "😀 길을 ".len();
        let end = start + "걸어".len();
        let engine = kfind::Engine::new().unwrap();
        let matcher = engine
            .compile("걷다", &kfind::CompileOptions::default())
            .unwrap();
        let matched = [PhraseMatch {
            span: start..end,
            atoms: Vec::new(),
        }];
        let output = convert_matches(text, &matched, matcher.plan()).unwrap();

        assert_eq!(output[0].start, "😀 길을 ".encode_utf16().count());
        assert_eq!(output[0].end, "😀 길을 걸어".encode_utf16().count());
    }

    #[test]
    fn includes_the_generated_lemma_in_each_match_origin() {
        let text = "길을 걸었다.";
        let engine = kfind::Engine::new().unwrap();
        let matcher = engine
            .compile("걷다", &kfind::CompileOptions::default())
            .unwrap();
        let matched = matcher.find_all(text.as_bytes());
        let output = convert_matches(text, &matched, matcher.plan()).unwrap();

        assert!(
            output[0].atoms[0]
                .origins
                .iter()
                .all(|origin| origin.lemma == Some("걷다"))
        );
    }

    #[test]
    fn omits_the_lemma_for_direct_match_origins() {
        let text = "기준표식";
        let engine = kfind::Engine::new().unwrap();
        let matcher = engine
            .compile(
                "기준표식",
                &kfind::CompileOptions {
                    boundary: kfind::BoundaryPolicy::Any,
                    expand: kfind::ExpandMode::Literal,
                    global_pos: Some(kfind::CoarsePos::Literal),
                    ..kfind::CompileOptions::default()
                },
            )
            .unwrap();
        let matched = matcher.find_all(text.as_bytes());
        let output = convert_matches(text, &matched, matcher.plan()).unwrap();

        assert!(
            output[0].atoms[0]
                .origins
                .iter()
                .all(|origin| origin.lemma.is_none())
        );
    }
}
