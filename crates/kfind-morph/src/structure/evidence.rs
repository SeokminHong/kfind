use crate::structure::graph::{EdgeGraph, Unit, UnitGraph};
use crate::structure::lexical::{has_grammatical_particle_chain, numeric_unit_path};
use crate::structure::paths::nominal::{
    adnominal_derivation_suffix_starts, derivational_suffix_starts, nominal_copula_hosts,
    nominal_derivation_predicate_prefixes, runtime_nominal_derivation_spans,
};
use crate::structure::paths::numeral::{hangul_numeral_spans, numeral_sequence_spans};
use crate::structure::paths::predicate::{
    PredicateComponent, attached_auxiliary_head_end, attached_auxiliary_spans,
    compound_predicate_components, leading_predicate_spans,
};
use crate::structure::paths::{
    CommonPathFacts, complete_edges, forward_positions, forward_positions_with_prefix,
};
use crate::structure::{ConstraintUnavailable, StructuralEvidence};
use kfind_data::{ComponentPos as StructuralPos, ComponentResource, DataFinePos};
use std::ops::Range;

const LEXICAL_TEMPORAL_NOUNS: &[&str] =
    include!("../../../../data/rules/nikl-lexical-temporal-nouns.rs");

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct NominalSourceComponent {
    host_start: usize,
    host_end: usize,
    component_start: usize,
    component_end: usize,
    pos: DataFinePos,
}

#[derive(Debug, Default)]
pub(super) struct TokenEvidence {
    pub(super) units: UnitGraph,
    nominal_source_components: Box<[(NominalSourceComponent, bool)]>,
    pub(super) nominal_particle_hosts: Box<[Range<usize>]>,
    pub(super) complete_nominal_particle_host: Option<Range<usize>>,
    pub(super) has_whole_nominal_path: bool,
    pub(super) has_whole_nominal_source_components: bool,
    pub(super) runtime_spans: Vec<Range<usize>>,
    pub(super) grammatical_nominal_suffixes: Box<[Range<usize>]>,
    pub(super) nominal_honorific_suffix_start: Option<usize>,
    compound_predicate_components: Box<[PredicateComponent]>,
    pub(super) attached_auxiliary_spans: Box<[Range<usize>]>,
    pub(super) nominal_copula_hosts: Box<[Range<usize>]>,
    pub(super) adnominal_ends: Vec<usize>,
    pub(super) inflected_predicate_ends: Box<[usize]>,
    pub(super) terminal_ending_positions: Box<[usize]>,
    pub(super) has_complete_path: bool,
    pub(super) has_bound_go: bool,
    pub(super) terminal_predicate_edge_start: Option<usize>,
    pub(super) leading_predicate_spans: Box<[Range<usize>]>,
    pub(super) runtime_nominal_derivation_spans: Box<[Range<usize>]>,
    pub(super) nominal_derivation_predicate_prefixes: Box<[Range<usize>]>,
    pub(super) derivational_suffix_starts: Box<[usize]>,
    pub(super) adnominal_derivation_suffix_starts: Box<[usize]>,
    pub(super) numeric_spans: Box<[Range<usize>]>,
    pub(super) ordinal_counter_starts: Box<[usize]>,
    pub(super) numeric_dependent_tail: Option<Range<usize>>,
    pub(super) has_numeral_sequence: bool,
}

impl TokenEvidence {
    pub(super) fn memory_usage(&self) -> usize {
        self.units.memory_usage()
            + self.nominal_source_components.len()
                * std::mem::size_of::<(NominalSourceComponent, bool)>()
            + self.nominal_particle_hosts.len() * std::mem::size_of::<Range<usize>>()
            + self.runtime_spans.capacity() * std::mem::size_of::<Range<usize>>()
            + self.grammatical_nominal_suffixes.len() * std::mem::size_of::<Range<usize>>()
            + self.compound_predicate_components.len() * std::mem::size_of::<PredicateComponent>()
            + self.attached_auxiliary_spans.len() * std::mem::size_of::<Range<usize>>()
            + self.nominal_copula_hosts.len() * std::mem::size_of::<Range<usize>>()
            + self.adnominal_ends.capacity() * std::mem::size_of::<usize>()
            + self.inflected_predicate_ends.len() * std::mem::size_of::<usize>()
            + self.terminal_ending_positions.len() * std::mem::size_of::<usize>()
            + self.leading_predicate_spans.len() * std::mem::size_of::<Range<usize>>()
            + self.runtime_nominal_derivation_spans.len() * std::mem::size_of::<Range<usize>>()
            + self.nominal_derivation_predicate_prefixes.len() * std::mem::size_of::<Range<usize>>()
            + self.derivational_suffix_starts.len() * std::mem::size_of::<usize>()
            + self.adnominal_derivation_suffix_starts.len() * std::mem::size_of::<usize>()
            + self.numeric_spans.len() * std::mem::size_of::<Range<usize>>()
            + self.ordinal_counter_starts.len() * std::mem::size_of::<usize>()
    }

    pub(super) fn collect(
        resource: &ComponentResource,
        text: &str,
        node_limit: usize,
        include_attached_auxiliary: bool,
        include_nominal_copula: bool,
        include_nominal_derivation_predicate: bool,
    ) -> Result<Self, ConstraintUnavailable> {
        if text.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            Self::collect_mode::<true>(
                resource,
                text,
                node_limit,
                include_attached_auxiliary,
                include_nominal_copula,
                include_nominal_derivation_predicate,
            )
        } else {
            Self::collect_mode::<false>(
                resource,
                text,
                node_limit,
                include_attached_auxiliary,
                include_nominal_copula,
                include_nominal_derivation_predicate,
            )
        }
    }

    fn collect_mode<const NUMERIC: bool>(
        resource: &ComponentResource,
        text: &str,
        node_limit: usize,
        include_attached_auxiliary: bool,
        include_nominal_copula: bool,
        include_nominal_derivation_predicate: bool,
    ) -> Result<Self, ConstraintUnavailable> {
        let numeric_end = if NUMERIC {
            text.bytes().take_while(u8::is_ascii_digit).count()
        } else {
            0
        };
        let numeric_path = if NUMERIC {
            numeric_unit_path(resource, text)
        } else {
            None
        };
        let numeric_unit = numeric_path.as_ref().map(|path| path.unit.clone());
        let graph = EdgeGraph::collect(resource, text, node_limit)?;
        let path_facts = CommonPathFacts::collect(text, &graph);
        let nominal_paths = path_facts.nominal_paths(text);
        let edges = graph.edges();
        let mixed_numeral_spans = if NUMERIC
            && numeric_unit.is_none()
            && graph
                .starting_at(numeric_end)
                .iter()
                .any(|edge| graph.positions(edge) == [StructuralPos::NR])
        {
            numeral_sequence_spans(text.len(), numeric_end, &graph, true)
        } else {
            Vec::new()
        };
        let numeric_prefix = numeric_unit
            .as_ref()
            .map(|unit| unit.start)
            .or_else(|| (!mixed_numeral_spans.is_empty()).then_some(numeric_end));
        let forward = numeric_prefix.map_or_else(
            || forward_positions(text.len(), &graph),
            |prefix_end| forward_positions_with_prefix(text.len(), &graph, prefix_end),
        );
        let complete = complete_edges(text.len(), &graph, &forward);
        let has_complete_path = forward[text.len()];
        let has_modifier_prefix = graph
            .starting_at(0)
            .iter()
            .any(|edge| edge.span.end < text.len() && graph.positions(edge) == [StructuralPos::MM]);
        let attached_head = if include_attached_auxiliary
            || (has_modifier_prefix
                && edges
                    .iter()
                    .any(|edge| graph.positions(edge).contains(&StructuralPos::VX)))
        {
            attached_auxiliary_head_end(text.len(), &graph, StructuralPos::is_ending)
        } else {
            None
        };
        let leading_predicate_spans = leading_predicate_spans(
            &graph,
            &path_facts.ending_suffix,
            attached_head.filter(|_| has_modifier_prefix),
        );
        let compound_predicate_components = compound_predicate_components(
            text.len(),
            &graph,
            &path_facts.predicate_boundaries,
            &path_facts.terminal_ending_positions,
        );
        let runtime_nominal_derivation_spans =
            runtime_nominal_derivation_spans(&graph, &complete, &path_facts.ending_suffix);
        let nominal_derivation_predicate_prefixes = if include_nominal_derivation_predicate {
            nominal_derivation_predicate_prefixes(text.len(), &graph, &path_facts.ending_suffix)
        } else {
            Box::default()
        };
        let derivational_suffix_starts = derivational_suffix_starts(text, &graph, &complete);
        let adnominal_derivation_suffix_starts =
            adnominal_derivation_suffix_starts(text.len(), &graph, &path_facts.nominal_prefix);
        let attached_auxiliary_spans = if include_attached_auxiliary {
            attached_auxiliary_spans(
                text.len(),
                &graph,
                &path_facts.predicate_boundaries,
                &path_facts.ending_suffix,
                attached_head.is_some(),
            )
        } else {
            Box::default()
        };
        let nominal_copula_hosts = if include_nominal_copula {
            nominal_copula_hosts(
                text,
                &graph,
                &path_facts,
                &nominal_paths.particle_hosts,
                leading_predicate_spans.last(),
            )
        } else {
            Box::default()
        };
        let mut units = Vec::new();
        let mut atomic_nominal_analyses = Vec::new();
        let mut nominal_source_component_candidates = Vec::new();
        let mut has_whole_nominal_source_components = false;
        let mut runtime_spans = Vec::new();
        let mut grammatical_nominal_suffixes = Vec::new();
        let mut nominal_honorific_suffix_start = None;
        let mut ordinal_counter_starts = Vec::new();
        let mut adnominal_ends = Vec::new();
        let mut inflected_predicate_ends = path_facts.split_predicate_ends;
        let mut whole_lexical_nominal = None;
        for (index, edge) in edges.iter().enumerate() {
            let eligible = if has_complete_path {
                complete[index]
            } else {
                forward[edge.span.start]
            };
            if !eligible {
                continue;
            }
            runtime_spans.push(edge.span.clone());
            let positions = graph.positions(edge);
            if positions == [StructuralPos::XSN]
                && edge.span.start > 0
                && path_facts.nominal_prefix[edge.span.start][1]
                && path_facts.particle_suffix[edge.span.end]
            {
                match &text[edge.span.clone()] {
                    "들" | "씩" => grammatical_nominal_suffixes.push(edge.span.clone()),
                    "분" if has_grammatical_particle_chain(
                        &text[..edge.span.end],
                        &text[edge.span.end..],
                    ) =>
                    {
                        nominal_honorific_suffix_start = Some(edge.span.start);
                    }
                    _ => {}
                }
            }
            if positions == [StructuralPos::NNBC]
                && let Some(tail) = text[edge.span.end..].strip_prefix('째')
                && graph.starting_at(edge.span.end).iter().any(|suffix| {
                    suffix.span.end == text.len() - tail.len()
                        && graph.positions(suffix) == [StructuralPos::XSN]
                        && path_facts.particle_suffix[suffix.span.end]
                        && (tail.is_empty()
                            || has_grammatical_particle_chain(
                                &text[edge.span.start..suffix.span.end],
                                tail,
                            ))
                })
            {
                ordinal_counter_starts.push(edge.span.start);
            }
            if positions.last() == Some(&StructuralPos::ETM) {
                adnominal_ends.push(edge.span.end);
            }
            if edge.span.end < text.len()
                && let [
                    stem,
                    middle @ ..,
                    StructuralPos::EC | StructuralPos::EF | StructuralPos::ETM,
                ] = positions
                && (matches!(*stem, StructuralPos::XSV | StructuralPos::XSA)
                    || (stem.is_predicate() && text[edge.span.clone()].chars().nth(1).is_some()))
                && middle.iter().all(|pos| *pos == StructuralPos::EP)
            {
                inflected_predicate_ends.push(edge.span.end);
            }
            let whole_edge = edge.span == (0..text.len());
            let has_one_position = positions
                .iter()
                .filter_map(|position| position.fine_pos())
                .count()
                == 1;
            let nominal_analysis_pos = has_one_position
                .then(|| positions.iter().find_map(|position| position.fine_pos()))
                .flatten()
                .filter(|pos| pos.is_nominal());
            let whole_nominal_analysis = whole_edge && nominal_analysis_pos.is_some();
            let declared_nominal = nominal_analysis_pos.is_some()
                || (!positions.is_empty() && positions.iter().all(|pos| pos.is_nominal_tag()));
            let components = graph.components(edge);
            // A suffix analysis belongs to its lexical host. An enclosing word
            // needs its own declaration, while a particle can extend that host.
            let prefix_nominal_component_is_scoped = nominal_analysis_pos.is_some()
                && edge.span.start == 0
                && !whole_edge
                && components.clone().any(|component| component.pos == "XSN")
                && *whole_lexical_nominal.get_or_insert_with(|| {
                    graph.starting_at(0).iter().any(|edge| {
                        edge.span.end == text.len()
                            && matches!(
                                graph.positions(edge),
                                [StructuralPos::NNG | StructuralPos::NNP]
                            )
                    })
                })
                && !super::lexical::has_grammatical_particle_chain(
                    &text[..edge.span.end],
                    &text[edge.span.end..],
                );
            let has_bound_root = nominal_analysis_pos.is_some()
                && components.clone().any(|component| component.pos == "XR");
            if let Some(pos) = nominal_analysis_pos
                && components.clone().next().is_none()
            {
                atomic_nominal_analyses.push((edge.span.start, edge.span.end, pos));
            }
            for pos in positions.iter().filter_map(|position| position.fine_pos()) {
                units.push(Unit {
                    span: edge.span.clone(),
                    pos,
                    evidence: if whole_edge && has_one_position {
                        StructuralEvidence::Whole
                    } else {
                        StructuralEvidence::RuntimeComponent
                    },
                    from_whole_nominal: false,
                    aligned_pos: positions.len() == 1,
                });
            }
            for component in components {
                if component.pos == "ETM" {
                    adnominal_ends.push(edge.span.start + component.span.end);
                }
                let Some(pos) = DataFinePos::parse(component.pos) else {
                    continue;
                };
                if pos.is_nominal() && prefix_nominal_component_is_scoped {
                    continue;
                }
                let span =
                    edge.span.start + component.span.start..edge.span.start + component.span.end;
                let from_whole_nominal = whole_nominal_analysis && pos.is_nominal();
                has_whole_nominal_source_components |= from_whole_nominal;
                if pos.is_nominal() && declared_nominal {
                    nominal_source_component_candidates.push((
                        NominalSourceComponent {
                            host_start: edge.span.start,
                            host_end: edge.span.end,
                            component_start: span.start,
                            component_end: span.end,
                            pos,
                        },
                        nominal_analysis_pos,
                        has_bound_root,
                    ));
                }
                units.push(Unit {
                    span,
                    pos,
                    evidence: StructuralEvidence::SourceComponent,
                    from_whole_nominal,
                    aligned_pos: true,
                });
            }
        }
        if let Some(unit) = numeric_unit.as_ref() {
            for (index, edge) in edges.iter().enumerate() {
                let eligible = if has_complete_path {
                    complete[index]
                } else {
                    forward[edge.span.start]
                };
                if !eligible {
                    continue;
                }
                if edge.span == *unit && graph.positions(edge).contains(&StructuralPos::NNBC) {
                    units.push(Unit {
                        span: unit.clone(),
                        pos: DataFinePos::Nnb,
                        evidence: if edge.span == (0..text.len()) {
                            StructuralEvidence::Whole
                        } else {
                            StructuralEvidence::RuntimeComponent
                        },
                        from_whole_nominal: false,
                        aligned_pos: graph.positions(edge) == [StructuralPos::NNBC],
                    });
                }
                for component in graph.components(edge).filter(|part| {
                    part.pos == "NNBC"
                        && edge.span.start + part.span.start == unit.start
                        && edge.span.start + part.span.end == unit.end
                }) {
                    units.push(Unit {
                        span: edge.span.start + component.span.start
                            ..edge.span.start + component.span.end,
                        pos: DataFinePos::Nnb,
                        evidence: StructuralEvidence::SourceComponent,
                        from_whole_nominal: false,
                        aligned_pos: true,
                    });
                }
            }
        }
        let (numeric_spans, has_numeral_sequence) = if let Some(unit) = numeric_unit {
            (vec![unit].into_boxed_slice(), false)
        } else if !mixed_numeral_spans.is_empty() {
            (mixed_numeral_spans.into_boxed_slice(), true)
        } else if !NUMERIC
            && graph
                .starting_at(0)
                .iter()
                .any(|edge| graph.positions(edge) == [StructuralPos::NR])
            && !LEXICAL_TEMPORAL_NOUNS.iter().any(|&noun| {
                text.starts_with(noun)
                    && path_facts.exact_nominal_end[noun.len()]
                    && path_facts.particle_suffix[noun.len()]
            })
        {
            let spans = hangul_numeral_spans(text.len(), &graph);
            let has_numeral_sequence = !spans.is_empty();
            (spans.into_boxed_slice(), has_numeral_sequence)
        } else {
            (Vec::new().into_boxed_slice(), false)
        };
        units.sort_unstable_by_key(|unit| {
            (
                unit.span.start,
                unit.span.end,
                unit.pos,
                unit.evidence as u8,
            )
        });
        units.dedup_by(|current, previous| {
            let same_unit = current.span == previous.span
                && current.pos == previous.pos
                && current.evidence == previous.evidence;
            if same_unit {
                previous.from_whole_nominal |= current.from_whole_nominal;
                previous.aligned_pos |= current.aligned_pos;
            }
            same_unit
        });
        runtime_spans.sort_unstable_by_key(|span| (span.start, span.end));
        runtime_spans.dedup();
        grammatical_nominal_suffixes.dedup();
        ordinal_counter_starts.dedup();
        adnominal_ends.sort_unstable();
        adnominal_ends.dedup();
        inflected_predicate_ends.sort_unstable();
        inflected_predicate_ends.dedup();
        atomic_nominal_analyses.sort_unstable();
        atomic_nominal_analyses.dedup();
        let mut nominal_source_components = nominal_source_component_candidates
            .into_iter()
            .map(|(component, host_pos, has_bound_root)| {
                if has_bound_root {
                    return (component, true);
                }
                let Some(host_pos) = host_pos else {
                    return (component, false);
                };
                let host_span = (component.host_start, component.host_end);
                let competing_atomic = if component.component_start == component.host_start {
                    atomic_nominal_analyses.binary_search(&(host_span.0, host_span.1, host_pos))
                } else {
                    atomic_nominal_analyses
                        .binary_search_by_key(&host_span, |&(start, end, _)| (start, end))
                };
                (component, competing_atomic.is_err())
            })
            .collect::<Vec<_>>();
        nominal_source_components.sort_unstable_by_key(|(component, _)| *component);
        nominal_source_components.dedup_by(|current, previous| {
            if current.0 == previous.0 {
                previous.1 |= current.1;
                true
            } else {
                false
            }
        });
        Ok(Self {
            units: UnitGraph::from_sorted_by(text.len(), units, |unit| unit.span.start),
            nominal_source_components: nominal_source_components.into_boxed_slice(),
            nominal_particle_hosts: nominal_paths.particle_hosts,
            complete_nominal_particle_host: nominal_paths.complete_particle_host,
            has_whole_nominal_path: path_facts.nominal_prefix[text.len()][1],
            has_whole_nominal_source_components,
            runtime_spans,
            grammatical_nominal_suffixes: grammatical_nominal_suffixes.into_boxed_slice(),
            nominal_honorific_suffix_start,
            compound_predicate_components,
            attached_auxiliary_spans,
            nominal_copula_hosts,
            adnominal_ends,
            inflected_predicate_ends: inflected_predicate_ends.into_boxed_slice(),
            terminal_ending_positions: path_facts.terminal_ending_positions.into_boxed_slice(),
            has_complete_path,
            has_bound_go: path_facts.has_bound_go,
            terminal_predicate_edge_start: path_facts.terminal_predicate_edge_start,
            leading_predicate_spans,
            runtime_nominal_derivation_spans,
            nominal_derivation_predicate_prefixes,
            derivational_suffix_starts,
            adnominal_derivation_suffix_starts,
            numeric_spans,
            ordinal_counter_starts: ordinal_counter_starts.into_boxed_slice(),
            numeric_dependent_tail: numeric_path.and_then(|path| path.dependent_tail),
            has_numeral_sequence,
        })
    }

    pub(super) fn has_whole(&self, pos: DataFinePos) -> bool {
        self.units
            .all()
            .iter()
            .any(|unit| unit.evidence == StructuralEvidence::Whole && unit.pos == pos)
    }

    pub(super) fn has_whole_modifier(&self) -> bool {
        [DataFinePos::Mm, DataFinePos::Mag, DataFinePos::Maj]
            .into_iter()
            .any(|pos| self.has_whole(pos))
    }

    pub(super) fn supports_compound_predicate_component(
        &self,
        span: &Range<usize>,
        accepts_pos: impl Fn(DataFinePos) -> bool,
    ) -> bool {
        let start = self
            .compound_predicate_components
            .partition_point(|component| (component.start, component.end) < (span.start, span.end));
        self.compound_predicate_components[start..]
            .iter()
            .take_while(|component| component.start == span.start && component.end == span.end)
            .any(|component| {
                accepts_pos(component.pos) && (component.declared || !self.has_whole_modifier())
            })
    }

    pub(super) fn has_whole_predicate(&self) -> bool {
        self.units
            .all()
            .iter()
            .any(|unit| unit.evidence == StructuralEvidence::Whole && unit.pos.is_predicate())
    }

    pub(super) fn has_whole_analysis(&self, span: &Range<usize>) -> bool {
        self.units
            .all()
            .iter()
            .any(|unit| unit.evidence == StructuralEvidence::Whole && unit.span == *span)
    }

    pub(super) fn has_nominal_source_component(&self, span: &Range<usize>) -> bool {
        self.units.all().iter().any(|unit| {
            unit.span == *span
                && unit.pos.is_nominal()
                && unit.evidence == StructuralEvidence::SourceComponent
        })
    }

    pub(super) fn has_longer_aligned_nominal_tail(&self, core: &Range<usize>) -> bool {
        self.nominal_source_components
            .iter()
            .any(|(component, unambiguous)| {
                *unambiguous
                    && component.host_start == 0
                    && component.host_end == core.end
                    && component.component_end == core.end
                    && component.component_start < core.start
            })
    }

    pub(super) fn has_pronoun_host_for_nominal_tail(&self, spans: &crate::CandidateSpans) -> bool {
        let host = spans.token.start..spans.core.end;
        let mut pronoun = false;
        for unit in self.units.starting_at(host.start) {
            if unit.span != host || !unit.aligned_pos {
                continue;
            }
            if matches!(
                unit.pos,
                DataFinePos::Nng | DataFinePos::Nnp | DataFinePos::Nnb
            ) {
                return false;
            }
            pronoun |= unit.pos == DataFinePos::Np;
        }
        pronoun
            && (host == spans.token
                || self.nominal_particle_hosts.contains(&host)
                || self.grammatical_nominal_suffixes.iter().any(|suffix| {
                    suffix.start == host.end
                        && (suffix.end == spans.token.end
                            || self
                                .complete_nominal_particle_host
                                .as_ref()
                                .is_some_and(|with_suffix| with_suffix.end == suffix.end))
                }))
    }

    pub(super) fn has_whole_nominal_source_component(
        &self,
        span: &Range<usize>,
        pos: DataFinePos,
    ) -> bool {
        self.units.all().iter().any(|unit| {
            unit.from_whole_nominal
                && unit.span == *span
                && unit.pos == pos
                && unit.evidence == StructuralEvidence::SourceComponent
        })
    }

    pub(super) fn has_unambiguous_nominal_source_component(
        &self,
        host: &Range<usize>,
        component: &Range<usize>,
        pos: DataFinePos,
    ) -> bool {
        self.nominal_source_component(host, component, pos) == Some(true)
    }

    pub(super) fn has_declared_nominal_source_component(
        &self,
        host: &Range<usize>,
        component: &Range<usize>,
        pos: DataFinePos,
    ) -> bool {
        self.nominal_source_component(host, component, pos)
            .is_some()
    }

    pub(super) fn crosses_declared_nominal_boundary(
        &self,
        token: &Range<usize>,
        core: &Range<usize>,
    ) -> bool {
        let host = self
            .nominal_particle_hosts
            .last()
            .filter(|host| core.end <= host.end)
            .unwrap_or(token);
        let mut starts_across_component = false;
        let mut ends_across_component = false;
        let mut aligned_start = false;
        let mut aligned_end = false;
        for (component, _) in &self.nominal_source_components {
            if component.host_start != host.start || component.host_end != host.end {
                continue;
            }
            let start = component.component_start;
            let end = component.component_end;
            starts_across_component |= start < core.start && core.start < end && end < core.end;
            ends_across_component |= core.start < start && start < core.end && core.end < end;
            aligned_start |= start == core.start || end == core.start;
            aligned_end |= start == core.end || end == core.end;
        }
        (starts_across_component && !aligned_start) || (ends_across_component && !aligned_end)
    }

    pub(super) fn has_nominal_path_through_component_host(
        &self,
        selected: &Range<usize>,
        span: &Range<usize>,
        pos: DataFinePos,
    ) -> bool {
        self.nominal_source_components.iter().any(|(component, _)| {
            component.component_start == span.start
                && component.component_end == span.end
                && component.pos == pos
                && self.units.contains_on_component_path(
                    &(component.host_start..component.host_end),
                    selected,
                    |unit| unit.pos.is_nominal(),
                )
        })
    }

    pub(super) fn nominal_source_host_is_disconnected(
        &self,
        span: &Range<usize>,
        pos: DataFinePos,
        text: &str,
    ) -> bool {
        let mut has_declared_host = false;
        for (component, _) in &self.nominal_source_components {
            if component.component_start != span.start
                || component.component_end != span.end
                || component.pos != pos
            {
                continue;
            }
            if component.host_start == 0
                || (component.host_end < text.len()
                    && self.has_adnominal_ending_at(component.host_start)
                    && has_grammatical_particle_chain(
                        &text[component.host_start..component.host_end],
                        &text[component.host_end..],
                    ))
                || self.units.contains_on_component_path(
                    &(component.host_start..component.host_end),
                    &(0..component.host_end),
                    |unit| unit.pos.is_nominal(),
                )
            {
                return false;
            }
            has_declared_host = true;
        }
        has_declared_host
    }

    fn nominal_source_component(
        &self,
        host: &Range<usize>,
        component: &Range<usize>,
        pos: DataFinePos,
    ) -> Option<bool> {
        self.nominal_source_components
            .binary_search_by_key(
                &NominalSourceComponent {
                    host_start: host.start,
                    host_end: host.end,
                    component_start: component.start,
                    component_end: component.end,
                    pos,
                },
                |(component, _)| *component,
            )
            .ok()
            .map(|index| self.nominal_source_components[index].1)
    }

    pub(super) fn has_predicate_ending_at(&self, end: usize) -> bool {
        self.units
            .all()
            .iter()
            .any(|unit| unit.span.end == end && unit.pos.is_predicate())
    }

    pub(super) fn has_adnominal_ending_at(&self, end: usize) -> bool {
        self.adnominal_ends.binary_search(&end).is_ok()
    }

    pub(super) fn has_nominal_copula_host(&self, span: &Range<usize>) -> bool {
        self.nominal_copula_hosts
            .binary_search_by_key(&(span.start, span.end), |host| (host.start, host.end))
            .is_ok()
    }
}

pub(super) fn minimum_unit_path(
    span: &Range<usize>,
    evidence: &TokenEvidence,
    accepts: impl Copy + Fn(DataFinePos) -> bool,
) -> Option<usize> {
    evidence.units.minimum_path_len(span, accepts)
}
