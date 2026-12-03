use kfind::expert::QueryPlan;
use kfind::{
    AtomFragments, CoarsePos, PhraseMatch, ProjectedAnalysis, ProjectedMatch, ProjectedPrecision,
    ProjectedRecovery, RoutedMatch, RuleId, ScopedSearchResult, SearchProgress,
};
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    fragments: Vec<SpanOutput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recovered: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    recoveries: Vec<RecoveryOutput<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    precision: Vec<PrecisionOutput<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    alternatives: Vec<MatchOutput<'a>>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct PrecisionOutput<'a> {
    query_atom_index: usize,
    verification: &'static str,
    alternatives: Vec<AlternativeOutput<'a>>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct AlternativeOutput<'a> {
    role: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    predicate: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    predicate_pos: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    supports_query_origin: Option<bool>,
    frame_support: &'static str,
    subjects: Vec<Vec<SpanOutput>>,
    objects: Vec<Vec<SpanOutput>>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecoveryOutput<'a> {
    query_atom_index: usize,
    rule: &'static str,
    supporting_rules: &'a [&'static str],
    cost: u8,
    observed: &'a str,
    corrected: &'a str,
    source_edits: Vec<SpanOutput>,
    verification: &'static str,
    contextual_incomplete: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    contextual_ranges: Vec<SpanOutput>,
    #[cfg(feature = "contextual-evidence")]
    #[serde(skip_serializing_if = "Option::is_none")]
    construction: Option<ConstructionOutput>,
}

#[cfg(feature = "contextual-evidence")]
#[derive(Debug, PartialEq, Eq, Serialize)]
struct ConstructionOutput {
    requirement: &'static str,
    support: &'static str,
    anchor: Vec<SpanOutput>,
    analyzed: Vec<SpanOutput>,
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

pub fn serialize_projected_matches(
    text: &str,
    matches: &[ProjectedMatch],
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
        matches: convert_matches_with_routes(text, matches.iter().map(projected_entry), plan)
            .map_err(|message| JsError::new(&message))?,
        structural_verification_incomplete,
    };
    serde_wasm_bindgen::to_value(&output)
        .map_err(|error| JsError::new(&format!("failed to serialize matches: {error}")))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressOutput {
    enumeration: &'static str,
    verification: &'static str,
    presentation_limited: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    precision_profile: Option<&'static str>,
}

impl From<SearchProgress> for ProgressOutput {
    fn from(progress: SearchProgress) -> Self {
        Self {
            enumeration: progress.enumeration.as_str(),
            verification: progress.verification.as_str(),
            presentation_limited: progress.presentation_limited,
            precision_profile: progress
                .precision_profile
                .map(kfind::PrecisionProfile::as_str),
        }
    }
}

pub fn serialize_scoped_result(
    text: &str,
    result: &ScopedSearchResult,
    plan: &QueryPlan,
) -> Result<JsValue, JsError> {
    #[derive(Serialize)]
    struct ScopedOutput<'a> {
        matches: Vec<MatchOutput<'a>>,
        progress: ProgressOutput,
    }
    let entries = result.matches.iter().map(projected_entry);
    let output = ScopedOutput {
        matches: convert_matches_with_routes(text, entries, plan)
            .map_err(|message| JsError::new(&message))?,
        progress: result.progress.into(),
    };
    serde_wasm_bindgen::to_value(&output)
        .map_err(|error| JsError::new(&format!("failed to serialize matches: {error}")))
}

pub fn serialize_progress(progress: SearchProgress) -> Result<JsValue, JsError> {
    serde_wasm_bindgen::to_value(&ProgressOutput::from(progress))
        .map_err(|error| JsError::new(&format!("failed to serialize search progress: {error}")))
}

pub fn serialize_visited_match(
    text: &str,
    matched: &ProjectedMatch,
    plan: &QueryPlan,
    cursor: &mut (usize, usize),
) -> Result<JsValue, JsError> {
    let entry = projected_entry(matched);
    let offsets = Utf16Offsets::from_entries(text, std::iter::once(entry), *cursor)
        .map_err(|message| JsError::new(&message))?;
    // Keep the first boundary so overlapping matches reuse the preceding source scan.
    if let Some(first) = offsets.values.first() {
        *cursor = *first;
    }
    let output = convert_match(entry, plan, &offsets).map_err(|message| JsError::new(&message))?;
    serde_wasm_bindgen::to_value(&output)
        .map_err(|error| JsError::new(&format!("failed to serialize match: {error}")))
}

fn projected_entry(matched: &ProjectedMatch) -> MatchEntry<'_> {
    (
        &matched.routed.matched,
        Some(matched.routed.query_atom_indices.as_slice()),
        Some(Projection {
            fragments: &matched.fragments,
            atoms: &matched.atoms,
            recovered: matched.recovered,
            recoveries: &matched.recoveries,
            precision: &matched.precision,
            alternatives: &matched.alternatives,
        }),
    )
}

fn convert_routed_matches<'a>(
    text: &str,
    routed: &'a [RoutedMatch],
    plan: &'a QueryPlan,
) -> Result<Vec<MatchOutput<'a>>, String> {
    let entries = routed.iter().map(|route| {
        (
            &route.matched,
            Some(route.query_atom_indices.as_slice()),
            None,
        )
    });
    convert_matches_with_routes(text, entries, plan)
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct AtomOutput<'a> {
    core: SpanOutput,
    token: SpanOutput,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    origins: Vec<OriginOutput<'a>>,
    #[serde(rename = "coreFragments", skip_serializing_if = "Vec::is_empty")]
    core_fragments: Vec<SpanOutput>,
    #[serde(rename = "tokenFragments", skip_serializing_if = "Vec::is_empty")]
    token_fragments: Vec<SpanOutput>,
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
    pos: &'static str,
    source: &'static str,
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
    convert_matches_with_routes(
        text,
        matches.iter().map(|matched| (matched, None, None)),
        plan,
    )
}

type MatchEntry<'a> = (&'a PhraseMatch, Option<&'a [usize]>, Option<Projection<'a>>);

#[derive(Clone, Copy)]
struct Projection<'a> {
    fragments: &'a [std::ops::Range<usize>],
    atoms: &'a [AtomFragments],
    recovered: bool,
    recoveries: &'a [ProjectedRecovery],
    precision: &'a [ProjectedPrecision],
    alternatives: &'a [ProjectedAnalysis],
}

fn alternative_entries(projection: Option<Projection<'_>>) -> impl Iterator<Item = MatchEntry<'_>> {
    projection
        .into_iter()
        .flat_map(|hit| hit.alternatives)
        .map(|hit| {
            (
                &hit.routed.matched,
                Some(hit.routed.query_atom_indices.as_slice()),
                Some(Projection {
                    fragments: &hit.fragments,
                    atoms: &hit.atoms,
                    recovered: hit.recovered,
                    recoveries: &hit.recoveries,
                    precision: &hit.precision,
                    alternatives: &[],
                }),
            )
        })
}

fn convert_matches_with_routes<'a>(
    text: &str,
    matches: impl Iterator<Item = MatchEntry<'a>> + Clone,
    plan: &'a QueryPlan,
) -> Result<Vec<MatchOutput<'a>>, String> {
    let offsets = Utf16Offsets::from_entries(text, matches.clone(), (0, 0))?;
    matches
        .map(|entry| convert_match(entry, plan, &offsets))
        .collect()
}

fn convert_match<'a>(
    (matched, route, projection): MatchEntry<'a>,
    plan: &'a QueryPlan,
    offsets: &Utf16Offsets,
) -> Result<MatchOutput<'a>, String> {
    let fragments = |ranges: &[std::ops::Range<usize>]| {
        ranges
            .iter()
            .map(|range| {
                Ok(SpanOutput {
                    start: offsets.get(range.start)?,
                    end: offsets.get(range.end)?,
                })
            })
            .collect::<Result<Vec<_>, String>>()
    };
    Ok(MatchOutput {
                start: offsets.get(matched.span.start)?,
                end: offsets.get(matched.span.end)?,
                query_atom_indices: if plan.graph.is_some() { route } else { None },
                fragments: fragments(projection.map_or(&[], |matched| matched.fragments))?,
                recovered: projection.is_some_and(|matched| matched.recovered).then_some(true),
                recoveries: projection.into_iter().flat_map(|hit| hit.recoveries)
                    .map(|recovery| {
                        Ok(RecoveryOutput {
                            query_atom_index: recovery.query_atom_index,
                            rule: recovery.rule,
                            supporting_rules: &recovery.supporting_rules,
                            cost: recovery.cost,
                            observed: &recovery.observed,
                            corrected: &recovery.corrected,
                            source_edits: fragments(&recovery.source_edits)?,
                            verification: recovery.verification,
                            contextual_incomplete: recovery.contextual_incomplete,
                            contextual_ranges: fragments(&recovery.contextual_ranges)?,
                            #[cfg(feature = "contextual-evidence")]
                            construction: recovery.construction.as_ref().map(|construction| -> Result<_, String> {
                                Ok(ConstructionOutput {
                                    requirement: construction.requirement.as_str(),
                                    support: construction.support.as_str(),
                                    anchor: fragments(&construction.anchor)?,
                                    analyzed: fragments(&construction.analyzed)?,
                                })
                            }).transpose()?,
                        })
                    })
                    .collect::<Result<_, String>>()?,
                precision: projection.into_iter().flat_map(|hit| hit.precision)
                    .map(|decision| -> Result<_, String> {
                        let alternatives = decision.alternatives.iter().map(|alternative| -> Result<_, String> {
                            let arguments = |ranges: &[Vec<std::ops::Range<usize>>]| ranges.iter()
                                .map(|argument| fragments(argument)).collect::<Result<_, String>>();
                            Ok(AlternativeOutput {
                                role: alternative.role,
                                predicate: alternative.predicate.as_deref(),
                                predicate_pos: alternative.predicate_pos,
                                supports_query_origin: alternative.supports_query_origin,
                                frame_support: alternative.frame_support,
                                subjects: arguments(&alternative.subjects)?,
                                objects: arguments(&alternative.objects)?,
                            })
                        }).collect::<Result<_, _>>()?;
                        Ok(PrecisionOutput {
                            query_atom_index: decision.query_atom_index,
                            verification: decision.verification.as_str(),
                            alternatives,
                        })
                    }).collect::<Result<_, String>>()?,
                alternatives: alternative_entries(projection)
                    .map(|entry| convert_match(entry, plan, offsets))
                    .collect::<Result<_, _>>()?,
                atoms: matched
                    .atoms
                    .iter()
                    .enumerate()
                    .map(|(position, atom)| {
                        let atom_index = route.and_then(|route| route.get(position)).copied().unwrap_or(position);
                        let parts = projection.and_then(|matched| matched.atoms.get(position));
                        Ok(AtomOutput {
                            core: SpanOutput {
                                start: offsets.get(atom.core.start)?,
                                end: offsets.get(atom.core.end)?,
                            },
                            token: SpanOutput {
                                start: offsets.get(atom.token.start)?,
                                end: offsets.get(atom.token.end)?,
                            },
                            core_fragments: fragments(parts.map_or(&[], |parts| parts.core.as_slice()))?,
                            token_fragments: fragments(parts.map_or(&[], |parts| parts.token.as_slice()))?,
                            origins: atom
                                .origins
                                .iter()
                                .map(|origin| {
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
                                    Ok(OriginOutput {
                                        analysis_index: origin.analysis_index,
                                        lemma: (analysis.coarse_pos != CoarsePos::Literal).then_some(analysis.lemma.as_ref()),
                                        pos: analysis.coarse_pos.as_str(),
                                        source: analysis.source.as_str(),
                                        rule_path: &origin.rule_path,
                                    })
                                })
                                .collect::<Result<_, String>>()?,
                        })
                    })
                    .collect::<Result<_, String>>()?,
            })
}

pub(crate) struct Utf16Offsets {
    values: Vec<(usize, usize)>,
}

impl Utf16Offsets {
    fn from_entries<'a>(
        text: &str,
        matches: impl Iterator<Item = MatchEntry<'a>>,
        cursor: (usize, usize),
    ) -> Result<Self, String> {
        let mut byte_offsets = Vec::new();
        for (matched, _, projection) in
            matches.flat_map(|entry| std::iter::once(entry).chain(alternative_entries(entry.2)))
        {
            byte_offsets.extend([matched.span.start, matched.span.end]);
            for atom in &matched.atoms {
                byte_offsets.extend([
                    atom.core.start,
                    atom.core.end,
                    atom.token.start,
                    atom.token.end,
                ]);
            }
            if let Some(projection) = projection {
                let ranges = projection.fragments.iter().chain(
                    projection
                        .atoms
                        .iter()
                        .flat_map(|atom| atom.core.iter().chain(&atom.token)),
                );
                byte_offsets.extend(ranges.flat_map(|range| [range.start, range.end]));
                byte_offsets.extend(
                    projection
                        .precision
                        .iter()
                        .flat_map(|decision| &decision.alternatives)
                        .flat_map(|alternative| {
                            alternative.subjects.iter().chain(&alternative.objects)
                        })
                        .flatten()
                        .flat_map(|range| [range.start, range.end]),
                );
                byte_offsets.extend(
                    projection
                        .recoveries
                        .iter()
                        .flat_map(|recovery| {
                            recovery
                                .source_edits
                                .iter()
                                .chain(&recovery.contextual_ranges)
                        })
                        .flat_map(|range| [range.start, range.end]),
                );
                #[cfg(feature = "contextual-evidence")]
                byte_offsets.extend(
                    projection
                        .recoveries
                        .iter()
                        .filter_map(|recovery| recovery.construction.as_ref())
                        .flat_map(|construction| {
                            construction.anchor.iter().chain(&construction.analyzed)
                        })
                        .flat_map(|range| [range.start, range.end]),
                );
            }
        }
        Self::from_byte_offsets_at(text, byte_offsets, cursor)
    }

    pub(crate) fn from_byte_offsets(text: &str, byte_offsets: Vec<usize>) -> Result<Self, String> {
        Self::from_byte_offsets_at(text, byte_offsets, (0, 0))
    }

    fn from_byte_offsets_at(
        text: &str,
        mut byte_offsets: Vec<usize>,
        (mut previous_byte, mut utf16_offset): (usize, usize),
    ) -> Result<Self, String> {
        byte_offsets.sort_unstable();
        byte_offsets.dedup();

        let mut values = Vec::with_capacity(byte_offsets.len());
        for byte_offset in byte_offsets {
            if byte_offset > text.len() || !text.is_char_boundary(byte_offset) {
                return Err(format!(
                    "matcher returned invalid UTF-8 byte offset {byte_offset} for {} byte input",
                    text.len()
                ));
            }
            if byte_offset >= previous_byte {
                utf16_offset += text[previous_byte..byte_offset].encode_utf16().count();
            } else {
                utf16_offset -= text[byte_offset..previous_byte].encode_utf16().count();
            }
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
    use kfind::expert::{EngineExt, MatcherExt};

    #[test]
    fn grouped_matches_include_the_chosen_query_atom_indices() {
        let engine = kfind::Engine::new().unwrap();
        let matcher = engine
            .compile_morphology(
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
            .compile_morphology("걷다", &kfind::CompileOptions::default())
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
            .compile_morphology("걷다", &kfind::CompileOptions::default())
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
            .compile_morphology(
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
