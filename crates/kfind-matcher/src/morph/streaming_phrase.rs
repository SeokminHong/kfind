use std::borrow::Cow;
use std::cmp::Ordering;
#[cfg(feature = "robust")]
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::rc::Rc;

use kfind_query::{
    BoundaryPolicy, CandidateConsumption, PhraseMatch, PhrasePolicy, QueryGraph, RoutedMatch,
    VerifiedSpan,
};

use crate::{AnchorHit, SearchDiagnostics};

use super::fused_copula::MorphAnchorHits;
use super::phrase::{PhraseMatchLimit, PhraseSelection};
use super::{
    MatchMetadata, MorphMatcher, StructuralCache, merge_origins, phrase_join_text, same_span,
};

pub(super) fn select(
    matcher: &MorphMatcher,
    haystack: &[u8],
    at: usize,
    metadata: MatchMetadata,
    limit: PhraseMatchLimit,
) -> PhraseSelection {
    select_with_diagnostics(matcher, haystack, at, metadata, limit, None)
}

pub(super) fn select_with_diagnostics<'a>(
    matcher: &MorphMatcher,
    haystack: &'a [u8],
    at: usize,
    metadata: MatchMetadata,
    limit: PhraseMatchLimit,
    diagnostics: Option<&'a SearchDiagnostics>,
) -> PhraseSelection {
    let mut selection = empty_selection();
    select_each(
        matcher,
        haystack,
        at,
        metadata,
        diagnostics,
        |matched, route| collect_match(&mut selection, limit, matched, route),
    );
    selection
}

pub(super) fn select_each<'a>(
    matcher: &MorphMatcher,
    haystack: &'a [u8],
    at: usize,
    metadata: MatchMetadata,
    diagnostics: Option<&'a SearchDiagnostics>,
    mut emit: impl FnMut(PhraseMatch, Vec<usize>) -> bool,
) -> bool {
    select_each_with_routes(
        matcher,
        haystack,
        at,
        metadata,
        diagnostics,
        false,
        |hit, route, _| emit(hit, route),
    )
}

pub(super) fn select_each_with_routes<'a>(
    matcher: &MorphMatcher,
    haystack: &'a [u8],
    at: usize,
    metadata: MatchMetadata,
    diagnostics: Option<&'a SearchDiagnostics>,
    preserve_routes: bool,
    emit: impl FnMut(PhraseMatch, Vec<usize>, Vec<RoutedMatch>) -> bool,
) -> bool {
    let mut candidates = CandidateStream::new(matcher, haystack, at, metadata, diagnostics);
    select_groups(
        &matcher.plan,
        &phrase_join_text(haystack),
        at,
        |group| candidates.next_group(group, |_| true),
        preserve_routes,
        emit,
    )
}

fn select_groups<'spans>(
    plan: &kfind_query::QueryPlan,
    text: &str,
    at: usize,
    next_group: impl FnMut(&mut Vec<IndexedCandidate<'spans>>) -> Option<usize>,
    preserve_routes: bool,
    emit: impl FnMut(PhraseMatch, Vec<usize>, Vec<RoutedMatch>) -> bool,
) -> bool {
    if preserve_routes && plan.graph.is_some() {
        select_groups_with_policy::<true>(plan, text, at, next_group, emit)
    } else {
        select_groups_with_policy::<false>(plan, text, at, next_group, emit)
    }
}

fn select_groups_with_policy<'spans, const KEEP_ROUTES: bool>(
    plan: &kfind_query::QueryPlan,
    text: &str,
    at: usize,
    mut next_group: impl FnMut(&mut Vec<IndexedCandidate<'spans>>) -> Option<usize>,
    mut emit: impl FnMut(PhraseMatch, Vec<usize>, Vec<RoutedMatch>) -> bool,
) -> bool {
    let mut group = Vec::new();
    let mut metrics = MetricCursor::new(text);
    let mut selector = StreamingSelector::new(
        plan.atoms.len(),
        plan.graph.as_ref(),
        plan.phrase_policy,
        at,
        KEEP_ROUTES,
    );

    while let Some(group_start) = next_group(&mut group) {
        let start = metrics.advance_to(group_start);
        selector.advance_to(start);
        if !selector.settle::<KEEP_ROUTES>(true, &mut emit) {
            return false;
        }
        for candidate in group.drain(..) {
            let Some(token) = text.get(candidate.span.token.clone()) else {
                continue;
            };
            let end = start.advance(token);
            selector.push(candidate, end);
        }
        selector.finish_group(text, group_start, start);
        if !selector.settle::<KEEP_ROUTES>(true, &mut emit) {
            return false;
        }
    }

    selector.settle::<KEEP_ROUTES>(false, &mut emit)
}

#[cfg(feature = "robust")]
pub(crate) fn verified_atoms(
    matcher: &MorphMatcher,
    text: &str,
    representatives: &[usize],
    diagnostics: &SearchDiagnostics,
    workspace: usize,
) -> Option<Vec<Vec<VerifiedSpan>>> {
    let mut remaining =
        workspace.checked_sub(matcher.plan.atoms.len() * size_of::<Vec<VerifiedSpan>>())?;
    let atoms = collect_verified_atoms(matcher, text, representatives, diagnostics, &mut remaining);
    diagnostics.observe_candidate_batch(workspace - remaining);
    atoms
}

#[cfg(feature = "robust")]
fn collect_verified_atoms(
    matcher: &MorphMatcher,
    text: &str,
    representatives: &[usize],
    diagnostics: &SearchDiagnostics,
    remaining: &mut usize,
) -> Option<Vec<Vec<VerifiedSpan>>> {
    let mut candidates = CandidateStream::new(
        matcher,
        text.as_bytes(),
        0,
        MatchMetadata::Provenance,
        Some(diagnostics),
    );
    let mut atoms = vec![Vec::new(); matcher.plan.atoms.len()];
    let mut group = Vec::new();
    while candidates
        .next_group(&mut group, |index| representatives[index] == index)
        .is_some()
    {
        for candidate in group.drain(..) {
            let spans = &mut atoms[candidate.atom_index];
            if spans.len() == spans.capacity() {
                let next = spans.capacity().max(2) * 2;
                *remaining =
                    remaining.checked_sub((next - spans.capacity()) * size_of::<VerifiedSpan>())?;
                spans.try_reserve_exact(next - spans.len()).ok()?;
            }
            let nested = crate::robust::retained_origin_bytes(&candidate.span.origins);
            *remaining = remaining.checked_sub(nested + size_of::<PhraseMatch>())?;
            spans.push(candidate.span.into_owned());
        }
    }
    Some(atoms)
}

#[cfg(all(feature = "contextual-evidence", feature = "robust"))]
pub(crate) fn select_with_candidate_verification(
    matcher: &MorphMatcher,
    text: &str,
    selection: VerifiedSelection<'_>,
    diagnostics: &SearchDiagnostics,
    mut verify: impl FnMut(usize, &VerifiedSpan) -> bool,
    emit: impl FnMut(PhraseMatch, Vec<usize>, Vec<RoutedMatch>) -> bool,
) -> bool {
    let VerifiedSelection {
        representatives,
        start,
        preserve_routes,
    } = selection;
    let mut candidates = CandidateStream::new(
        matcher,
        text.as_bytes(),
        0,
        MatchMetadata::Provenance,
        Some(diagnostics),
    );
    let include = |index| representatives[index] == index;
    let mut verified = Vec::new();
    let completed = select_groups(
        &matcher.plan,
        text,
        start,
        |group| {
            loop {
                let start = candidates.next_group(&mut verified, include)?;
                for candidate in verified.drain(..) {
                    if verify(candidate.atom_index, &candidate.span) {
                        for (index, &representative) in representatives.iter().enumerate() {
                            if representative == candidate.atom_index {
                                let mut selected = candidate.clone();
                                selected.atom_index = index;
                                group.push(selected);
                            }
                        }
                    }
                }
                if !group.is_empty() {
                    group.sort_by_key(|candidate| candidate.atom_index);
                    return Some(start);
                }
            }
        },
        preserve_routes,
        emit,
    );
    // Complete verification for the region whose candidate stream was opened.
    if !completed {
        while candidates.next_group(&mut verified, include).is_some() {
            for candidate in verified.drain(..) {
                verify(candidate.atom_index, &candidate.span);
            }
        }
    }
    completed
}

#[cfg(feature = "robust")]
pub(crate) struct VerifiedSelection<'a> {
    pub representatives: &'a [usize],
    pub start: usize,
    pub preserve_routes: bool,
}

#[cfg(feature = "robust")]
pub(crate) fn select_verified(
    plan: &kfind_query::QueryPlan,
    text: &str,
    atoms: &[Vec<VerifiedSpan>],
    selection: VerifiedSelection<'_>,
    emit: impl FnMut(PhraseMatch, Vec<usize>, Vec<RoutedMatch>) -> bool,
) -> bool {
    let VerifiedSelection {
        representatives,
        start,
        preserve_routes,
    } = selection;
    let mut atoms: Vec<_> = representatives
        .iter()
        .map(|&index| {
            let spans = &atoms[index];
            let index = spans.partition_point(|span| span.token.start < start);
            spans.iter().enumerate().skip(index).peekable()
        })
        .collect();
    let mut queue: BinaryHeap<_> = atoms
        .iter_mut()
        .enumerate()
        .filter_map(|(index, spans)| {
            spans
                .peek()
                .map(|(_, span)| Reverse((span.token.start, index)))
        })
        .collect();
    select_groups(
        plan,
        text,
        start,
        |group| {
            let Reverse((start, _)) = *queue.peek()?;
            while queue.peek().is_some_and(|next| next.0.0 == start) {
                let Reverse((_, atom_index)) = queue.pop().expect("queued candidate");
                let spans = &mut atoms[atom_index];
                while spans
                    .peek()
                    .is_some_and(|(_, span)| span.token.start == start)
                {
                    let (sequence, span) = spans.next().expect("queued span");
                    group.push(IndexedCandidate {
                        atom_index,
                        sequence,
                        span: Cow::Borrowed(span),
                    });
                }
                if let Some((_, span)) = spans.peek() {
                    queue.push(Reverse((span.token.start, atom_index)));
                }
            }
            Some(start)
        },
        preserve_routes,
        emit,
    )
}

fn empty_selection() -> PhraseSelection {
    PhraseSelection {
        matches: Vec::new(),
        routes: Vec::new(),
        limit_exceeded: false,
    }
}

fn collect_match(
    selection: &mut PhraseSelection,
    limit: PhraseMatchLimit,
    matched: PhraseMatch,
    route: Vec<usize>,
) -> bool {
    if matches!(limit, PhraseMatchLimit::Bounded(maximum) if selection.matches.len() == maximum) {
        selection.limit_exceeded = true;
        return false;
    }
    selection.matches.push(matched);
    if !route.is_empty() {
        selection.routes.push(route);
    }
    limit != PhraseMatchLimit::First
}

struct CandidateStream<'matcher, 'haystack> {
    matcher: &'matcher MorphMatcher,
    haystack: &'haystack [u8],
    hits: MorphAnchorHits<'matcher, 'haystack>,
    next_hit: Option<AnchorHit>,
    pending: Vec<PendingCandidate>,
    group: Vec<PendingCandidate>,
    next_sequence: Vec<usize>,
    structural_cache: StructuralCache<'haystack>,
    metadata: MatchMetadata,
}

impl<'matcher, 'haystack> CandidateStream<'matcher, 'haystack> {
    fn new(
        matcher: &'matcher MorphMatcher,
        haystack: &'haystack [u8],
        at: usize,
        metadata: MatchMetadata,
        diagnostics: Option<&'haystack SearchDiagnostics>,
    ) -> Self {
        let mut hits = matcher.anchor_hits(haystack, at);
        let next_hit = hits.next();
        Self {
            matcher,
            haystack,
            hits,
            next_hit,
            pending: Vec::new(),
            group: Vec::new(),
            next_sequence: vec![0; matcher.plan.atoms.len()],
            structural_cache: StructuralCache::new(diagnostics),
            metadata,
        }
    }

    fn next_group(
        &mut self,
        candidates: &mut Vec<IndexedCandidate<'static>>,
        includes: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        candidates.clear();
        loop {
            // Anchor hits are end-ordered. Once the next hit ends beyond this window,
            // no later anchor can produce an earlier token start.
            if let Some(start) = self
                .pending
                .iter()
                .map(|candidate| candidate.span.token.start)
                .min()
                && self.next_hit.as_ref().is_none_or(|hit| {
                    hit.span.end
                        > start.saturating_add(self.matcher.max_anchor_end_from_token_start)
                })
            {
                self.take_group(start, candidates);
                return Some(start);
            }

            let hit = self.next_hit.take()?;
            self.next_hit = self.hits.next();
            for branch_ref in self.matcher.anchor_programs.get(hit.anchor_index) {
                if !includes(branch_ref.atom_index) {
                    continue;
                }
                let atom = &self.matcher.plan.atoms[branch_ref.atom_index];
                let branch = &atom.programs[branch_ref.program_index];
                if let Some(span) = self.matcher.execute_program_with_metadata(
                    self.haystack,
                    &hit,
                    branch,
                    atom,
                    self.metadata,
                    &mut self.structural_cache,
                ) {
                    if atom.boundary == BoundaryPolicy::Any
                        && matches!(
                            branch.consumption,
                            CandidateConsumption::NominalParticleChain { .. }
                        )
                        && span.core.end == hit.span.end
                        && span.core.end < span.token.end
                        && !crate::boundary::is_boundary_after(self.haystack, span.token.end)
                        && self.has_adjacent_nominal_successor(branch_ref.atom_index, span.core.end)
                    {
                        self.pending.push(PendingCandidate {
                            atom_index: branch_ref.atom_index,
                            span: VerifiedSpan {
                                core: span.core.clone(),
                                token: span.core.clone(),
                                origins: if matches!(self.metadata, MatchMetadata::Provenance) {
                                    branch.origins.clone()
                                } else {
                                    Vec::new()
                                },
                            },
                        });
                    }
                    self.pending.push(PendingCandidate {
                        atom_index: branch_ref.atom_index,
                        span,
                    });
                }
            }
        }
    }

    fn has_adjacent_nominal_successor(&self, current: usize, start: usize) -> bool {
        let has_nominal_anchor = |index: usize| {
            self.matcher.plan.atoms.get(index).is_some_and(|atom| {
                atom.programs.iter().any(|program| {
                    matches!(
                        program.consumption,
                        CandidateConsumption::NominalParticleChain { .. }
                    ) && self.haystack[start..].starts_with(&program.anchor)
                })
            })
        };
        if let Some(graph) = &self.matcher.plan.graph {
            graph
                .predecessors
                .iter()
                .enumerate()
                .any(|(index, predecessors)| {
                    predecessors.contains(&current) && has_nominal_anchor(index)
                })
        } else {
            has_nominal_anchor(current + 1)
        }
    }

    fn take_group(&mut self, start: usize, candidates: &mut Vec<IndexedCandidate<'static>>) {
        self.group.clear();
        let mut index = 0;
        while index < self.pending.len() {
            if self.pending[index].span.token.start == start {
                self.group.push(self.pending.swap_remove(index));
            } else {
                index += 1;
            }
        }
        self.group.sort_by_key(|candidate| {
            (
                candidate.atom_index,
                candidate.span.token.end,
                candidate.span.core.start,
                candidate.span.core.end,
            )
        });

        for candidate in self.group.drain(..) {
            if let Some(previous) = candidates.last_mut().filter(|previous| {
                previous.atom_index == candidate.atom_index
                    && same_span(&previous.span, &candidate.span)
            }) {
                merge_origins(&mut previous.span.to_mut().origins, candidate.span.origins);
            } else {
                let sequence = self.next_sequence[candidate.atom_index];
                self.next_sequence[candidate.atom_index] += 1;
                candidates.push(IndexedCandidate {
                    atom_index: candidate.atom_index,
                    sequence,
                    span: Cow::Owned(candidate.span),
                });
            }
        }
    }
}

struct PendingCandidate {
    atom_index: usize,
    span: VerifiedSpan,
}

#[derive(Clone)]
struct IndexedCandidate<'spans> {
    atom_index: usize,
    sequence: usize,
    span: Cow<'spans, VerifiedSpan>,
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
struct Position {
    line_breaks: usize,
    scalars: usize,
}

impl Position {
    fn advance(mut self, text: &str) -> Self {
        for character in text.chars() {
            self.scalars += 1;
            self.line_breaks += usize::from(matches!(character, '\n' | '\r'));
        }
        self
    }
}

struct MetricCursor<'text> {
    text: &'text str,
    byte: usize,
    position: Position,
}

impl<'text> MetricCursor<'text> {
    fn new(text: &'text str) -> Self {
        Self {
            text,
            byte: 0,
            position: Position::default(),
        }
    }

    fn advance_to(&mut self, byte: usize) -> Position {
        debug_assert!(byte >= self.byte);
        if let Some(text) = self.text.get(self.byte..byte) {
            self.position = self.position.advance(text);
            self.byte = byte;
        }
        self.position
    }
}

struct StreamingSelector<'a, 'spans> {
    graph: Option<&'a QueryGraph>,
    policy: PhrasePolicy,
    layers: Vec<ActiveLayer<'spans>>,
    completed: BTreeMap<usize, PathState<'spans>>,
    alternate_routes: Option<BTreeMap<usize, Vec<PathState<'spans>>>>,
    // Candidates are harvested only after a group remains beyond a pending match end.
    // They let a cursor advance recover prefixes that lost to an overlapping match.
    history: Vec<HistoryCandidate<'spans>>,
    history_floor: Option<usize>,
    position: Position,
    cursor: usize,
}

impl<'a, 'spans> StreamingSelector<'a, 'spans> {
    fn new(
        atom_count: usize,
        graph: Option<&'a QueryGraph>,
        policy: PhrasePolicy,
        at: usize,
        preserve_routes: bool,
    ) -> Self {
        Self {
            graph,
            policy,
            layers: (0..if graph.is_some() {
                atom_count
            } else {
                atom_count.saturating_sub(1)
            })
                .map(|_| ActiveLayer::default())
                .collect(),
            completed: BTreeMap::new(),
            alternate_routes: (preserve_routes && graph.is_some()).then(BTreeMap::new),
            history: Vec::new(),
            history_floor: None,
            position: Position::default(),
            cursor: at,
        }
    }

    fn push(&mut self, candidate: IndexedCandidate<'spans>, end: Position) {
        self.push_state(candidate, end);
    }

    fn push_state(&mut self, candidate: IndexedCandidate<'spans>, end: Position) {
        if let Some(graph) = &self.graph {
            let index = candidate.atom_index;
            let is_start = graph.starts[index];
            let is_end = graph.ends[index];
            let predecessors = graph.predecessors[index].clone();
            if is_start && candidate.span.token.start >= self.cursor {
                let path = PathState::one(candidate.clone());
                if is_end {
                    self.record_complete(path);
                } else {
                    self.layers[index].insert(end, path);
                }
            }
            for predecessor in predecessors {
                if let Some(path) = self.layers[predecessor].best() {
                    let extended = path.extend(candidate.clone(), is_end);
                    if is_end {
                        self.record_complete(extended);
                    } else {
                        self.layers[index].insert(end, extended);
                    }
                }
            }
            return;
        }
        if candidate.atom_index == 0 {
            if candidate.span.token.start < self.cursor {
                return;
            }
            let path = PathState::one(candidate);
            if self.layers.is_empty() {
                self.record_complete(path);
            } else {
                self.layers[0].insert(end, path);
            }
            return;
        }

        let predecessor_index = candidate.atom_index - 1;
        let Some(predecessor) = self
            .layers
            .get(predecessor_index)
            .and_then(ActiveLayer::best)
        else {
            return;
        };
        let final_step = candidate.atom_index == self.layers.len();
        let path = predecessor.extend(candidate, final_step);
        if path.len() == self.layers.len() + 1 {
            self.record_complete(path);
        } else if let Some(layer) = self.layers.get_mut(path.len() - 1) {
            layer.insert(end, path);
        }
    }

    fn record_complete(&mut self, path: PathState<'spans>) {
        let start = path.first_start();
        match self.completed.entry(start) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(path);
            }
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                let current = entry.get();
                match path.final_end().cmp(&current.final_end()) {
                    Ordering::Greater => {
                        entry.insert(path);
                        if let Some(routes) = &mut self.alternate_routes {
                            routes.remove(&start);
                        }
                    }
                    Ordering::Equal => {
                        let order = path.compare_precedence(current);
                        let secondary = if order.is_lt() {
                            entry.insert(path)
                        } else {
                            path
                        };
                        if !order.is_eq()
                            && let Some(routes) = &mut self.alternate_routes
                        {
                            let routes = routes.entry(start).or_default();
                            if !routes
                                .iter()
                                .any(|route| route.compare_precedence(&secondary).is_eq())
                            {
                                routes.push(secondary);
                            }
                        }
                    }
                    Ordering::Less => {}
                }
            }
        }
        self.refresh_history_floor();
    }

    fn finish_group(&mut self, text: &str, group_start: usize, start: Position) {
        if !self.history_floor.is_some_and(|floor| group_start >= floor) {
            return;
        }

        let mut candidates = Vec::new();
        for layer in &self.layers {
            layer.collect_group_candidates(group_start, &mut candidates);
        }
        for path in self.completed.values() {
            path.collect_group_candidates(group_start, &mut candidates);
        }
        candidates.sort_by_key(|candidate| (candidate.atom_index, candidate.sequence));
        candidates.dedup_by_key(|candidate| (candidate.atom_index, candidate.sequence));
        self.history
            .extend(candidates.into_iter().filter_map(|candidate| {
                let token = text.get(candidate.span.token.clone())?;
                Some(HistoryCandidate {
                    candidate,
                    start,
                    end: start.advance(token),
                })
            }));
    }

    fn advance_to(&mut self, start: Position) {
        for layer in &mut self.layers {
            layer.advance_to(start, self.policy.max_gap);
        }
        self.position = start;
    }

    fn settle<const KEEP_ROUTES: bool>(
        &mut self,
        has_more_input: bool,
        emit: &mut impl FnMut(PhraseMatch, Vec<usize>, Vec<RoutedMatch>) -> bool,
    ) -> bool {
        loop {
            let Some((&complete_start, _)) = self.completed.first_key_value() else {
                return true;
            };
            if has_more_input
                && self
                    .layers
                    .iter()
                    .filter_map(ActiveLayer::minimum_first_start)
                    .min()
                    .is_some_and(|active| active <= complete_start)
            {
                return true;
            }

            let Some(path) = self.completed.remove(&complete_start) else {
                continue;
            };
            if complete_start < self.cursor {
                continue;
            }
            let route = if self.graph.is_some() {
                path.atom_indices()
            } else {
                Vec::new()
            };
            let matched = path.into_match();
            self.cursor = matched.span.end;
            let mut alternatives = Vec::new();
            if KEEP_ROUTES
                && let Some(mut routes) = self
                    .alternate_routes
                    .as_mut()
                    .and_then(|routes| routes.remove(&complete_start))
            {
                routes.sort_by(PathState::compare_precedence);
                alternatives.extend(routes.into_iter().map(|path| RoutedMatch {
                    query_atom_indices: path.atom_indices(),
                    matched: path.into_match(),
                }));
            }
            if !emit(matched, route, alternatives) {
                return false;
            }
            self.rebuild_from_history();
        }
    }

    fn rebuild_from_history(&mut self) {
        let current_position = self.position;
        self.history
            .retain(|candidate| candidate.candidate.span.token.start >= self.cursor);
        let replay = self.history.clone();
        for layer in &mut self.layers {
            layer.clear();
        }
        self.completed.clear();
        if let Some(routes) = &mut self.alternate_routes {
            routes.clear();
        }
        self.history_floor = None;

        for candidate in replay {
            self.advance_to(candidate.start);
            self.push_state(candidate.candidate, candidate.end);
        }
        self.advance_to(current_position);
        self.refresh_history_floor();
    }

    fn refresh_history_floor(&mut self) {
        let next_floor = self
            .completed
            .first_key_value()
            .map(|(_, path)| path.final_end());
        if self.history_floor == next_floor {
            return;
        }
        self.history_floor = next_floor;
        if self.history.is_empty() {
            return;
        }
        if let Some(floor) = self.history_floor {
            self.history
                .retain(|candidate| candidate.candidate.span.token.start >= floor);
        } else {
            self.history.clear();
        }
    }
}

#[derive(Clone)]
struct HistoryCandidate<'spans> {
    candidate: IndexedCandidate<'spans>,
    start: Position,
    end: Position,
}

#[derive(Default)]
struct ActiveLayer<'spans> {
    // Token ends become eligible as the candidate-start cursor reaches them.
    future: Vec<ActivePath<'spans>>,
    // The preferred compatible prefix is always at the heap root.
    eligible: BinaryHeap<ActivePath<'spans>>,
    // Same-end losers do not affect the current match, but remain replay sources.
    alternates: Vec<ActivePath<'spans>>,
}

impl<'spans> ActiveLayer<'spans> {
    fn advance_to(&mut self, start: Position, max_gap: usize) {
        let mut index = 0;
        while index < self.future.len() {
            if self.future[index].end <= start {
                let path = self.future.swap_remove(index);
                self.eligible.push(path);
            } else {
                index += 1;
            }
        }

        self.remove_expired_top(start, max_gap);
        let compact_at = max_gap.saturating_add(1).saturating_mul(2).max(64);
        if self.eligible.len() > compact_at {
            self.eligible
                .retain(|path| path.can_precede(start, max_gap));
        }
        self.alternates
            .retain(|path| path.end > start || path.can_precede(start, max_gap));
    }

    fn insert(&mut self, end: Position, path: PathState<'spans>) {
        if let Some(index) = self.future.iter().position(|current| current.end == end) {
            let discarded = if path.compare_precedence(&self.future[index].path).is_lt() {
                std::mem::replace(&mut self.future[index].path, path)
            } else {
                path
            };
            self.alternates.push(ActivePath {
                end,
                path: discarded,
            });
        } else {
            self.future.push(ActivePath { end, path });
        }
    }

    fn best(&self) -> Option<&PathState<'spans>> {
        self.eligible.peek().map(|path| &path.path)
    }

    fn minimum_first_start(&self) -> Option<usize> {
        self.eligible
            .peek()
            .map(|path| path.path.first_start())
            .into_iter()
            .chain(self.future.iter().map(|path| path.path.first_start()))
            .min()
    }

    fn clear(&mut self) {
        self.future.clear();
        self.eligible.clear();
        self.alternates.clear();
    }

    fn collect_group_candidates(
        &self,
        group_start: usize,
        output: &mut Vec<IndexedCandidate<'spans>>,
    ) {
        for path in self
            .future
            .iter()
            .chain(self.eligible.iter())
            .chain(&self.alternates)
        {
            path.path.collect_group_candidates(group_start, output);
        }
    }

    fn remove_expired_top(&mut self, start: Position, max_gap: usize) {
        while self
            .eligible
            .peek()
            .is_some_and(|path| !path.can_precede(start, max_gap))
        {
            self.eligible.pop();
        }
    }
}

struct ActivePath<'spans> {
    end: Position,
    path: PathState<'spans>,
}

impl ActivePath<'_> {
    fn can_precede(&self, start: Position, max_gap: usize) -> bool {
        self.end.line_breaks == start.line_breaks
            && self.end.scalars.saturating_add(max_gap) >= start.scalars
    }
}

impl PartialEq for ActivePath<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.end == other.end && self.path.compare_precedence(&other.path).is_eq()
    }
}

impl Eq for ActivePath<'_> {}

impl PartialOrd for ActivePath<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ActivePath<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .path
            .compare_precedence(&self.path)
            .then_with(|| other.end.cmp(&self.end))
    }
}

struct PathStep<'spans> {
    span: Cow<'spans, VerifiedSpan>,
    atom_index: usize,
    sequence: usize,
}

enum PathState<'spans> {
    One(PathStep<'spans>),
    Pair(PathStep<'spans>, PathStep<'spans>),
    Many {
        tail: Rc<PathNode<'spans>>,
        len: usize,
        first_start: usize,
        final_end: usize,
    },
}

enum PathNode<'spans> {
    // Prefix nodes share verified spans instead of cloning the full prefix per extension.
    Pair(PathStep<'spans>, PathStep<'spans>),
    More {
        previous: Rc<PathNode<'spans>>,
        step: PathStep<'spans>,
    },
}

impl<'spans> PathState<'spans> {
    fn one(candidate: IndexedCandidate<'spans>) -> Self {
        Self::One(PathStep {
            span: candidate.span,
            atom_index: candidate.atom_index,
            sequence: candidate.sequence,
        })
    }

    fn extend(&self, candidate: IndexedCandidate<'spans>, final_step: bool) -> Self {
        let step = PathStep {
            span: candidate.span,
            atom_index: candidate.atom_index,
            sequence: candidate.sequence,
        };
        match self {
            Self::One(first) if final_step => Self::Pair(
                PathStep {
                    span: first.span.clone(),
                    atom_index: first.atom_index,
                    sequence: first.sequence,
                },
                step,
            ),
            Self::One(first) => Self::Many {
                first_start: first.span.token.start,
                final_end: step.span.token.end,
                len: 2,
                tail: Rc::new(PathNode::Pair(
                    PathStep {
                        span: first.span.clone(),
                        atom_index: first.atom_index,
                        sequence: first.sequence,
                    },
                    step,
                )),
            },
            Self::Pair(first, second) => Self::Many {
                first_start: first.span.token.start,
                final_end: step.span.token.end,
                len: 3,
                tail: Rc::new(PathNode::More {
                    previous: Rc::new(PathNode::Pair(
                        PathStep {
                            span: first.span.clone(),
                            atom_index: first.atom_index,
                            sequence: first.sequence,
                        },
                        PathStep {
                            span: second.span.clone(),
                            atom_index: second.atom_index,
                            sequence: second.sequence,
                        },
                    )),
                    step,
                }),
            },
            Self::Many {
                tail,
                len,
                first_start,
                ..
            } => Self::Many {
                first_start: *first_start,
                final_end: step.span.token.end,
                len: len + 1,
                tail: Rc::new(PathNode::More {
                    previous: Rc::clone(tail),
                    step,
                }),
            },
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::One(_) => 1,
            Self::Pair(_, _) => 2,
            Self::Many { len, .. } => *len,
        }
    }

    fn first_start(&self) -> usize {
        match self {
            Self::One(step) => step.span.token.start,
            Self::Pair(first, _) => first.span.token.start,
            Self::Many { first_start, .. } => *first_start,
        }
    }

    fn final_end(&self) -> usize {
        match self {
            Self::One(step) => step.span.token.end,
            Self::Pair(_, second) => second.span.token.end,
            Self::Many { final_end, .. } => *final_end,
        }
    }

    fn sequence(&self, index: usize) -> usize {
        match self {
            Self::One(step) => {
                debug_assert_eq!(index, 0);
                step.sequence
            }
            Self::Pair(first, second) => {
                if index == 0 {
                    first.sequence
                } else {
                    second.sequence
                }
            }
            Self::Many { tail, len, .. } => sequence_at(tail, *len, index),
        }
    }

    fn atom_index(&self, index: usize) -> usize {
        match self {
            Self::One(step) => step.atom_index,
            Self::Pair(first, second) => {
                if index == 0 {
                    first.atom_index
                } else {
                    second.atom_index
                }
            }
            Self::Many { tail, len, .. } => atom_index_at(tail, *len, index),
        }
    }

    fn atom_indices(&self) -> Vec<usize> {
        (0..self.len())
            .map(|index| self.atom_index(index))
            .collect()
    }

    fn compare_precedence(&self, other: &Self) -> Ordering {
        let ordering = self.first_start().cmp(&other.first_start());
        if !ordering.is_eq() {
            return ordering;
        }
        if let (
            Self::Many {
                tail: left,
                len: left_len,
                ..
            },
            Self::Many {
                tail: right,
                len: right_len,
                ..
            },
        ) = (self, other)
            && left_len == right_len
        {
            return compare_node_steps(left, right);
        }
        let mut ordering = Ordering::Equal;
        let compared = self.len().min(other.len());
        for index in 0..compared {
            ordering = ordering
                .then_with(|| self.atom_index(index).cmp(&other.atom_index(index)))
                .then_with(|| self.sequence(index).cmp(&other.sequence(index)));
        }
        ordering.then_with(|| self.len().cmp(&other.len()))
    }

    fn into_match(self) -> PhraseMatch {
        let atoms = match self {
            Self::One(step) => vec![step.span.into_owned()],
            Self::Pair(first, second) => vec![first.span.into_owned(), second.span.into_owned()],
            Self::Many { tail, len, .. } => {
                let mut reversed = Vec::with_capacity(len);
                let mut node = tail.as_ref();
                loop {
                    match node {
                        PathNode::Pair(first, second) => {
                            reversed.push(&second.span);
                            reversed.push(&first.span);
                            break;
                        }
                        PathNode::More { previous, step } => {
                            reversed.push(&step.span);
                            node = previous.as_ref();
                        }
                    }
                }
                reversed
                    .into_iter()
                    .rev()
                    .map(|span| span.as_ref().clone())
                    .collect()
            }
        };
        let start = atoms.first().map_or(0, |atom| atom.token.start);
        let end = atoms.last().map_or(start, |atom| atom.token.end);
        PhraseMatch {
            span: start..end,
            atoms,
        }
    }

    fn collect_group_candidates(
        &self,
        group_start: usize,
        output: &mut Vec<IndexedCandidate<'spans>>,
    ) {
        match self {
            Self::One(step) => collect_step_candidate(step, group_start, output),
            Self::Pair(first, second) => {
                collect_step_candidate(first, group_start, output);
                collect_step_candidate(second, group_start, output);
            }
            Self::Many { tail, len, .. } => {
                let mut reversed = Vec::with_capacity(*len);
                let mut node = tail.as_ref();
                loop {
                    match node {
                        PathNode::Pair(first, second) => {
                            reversed.push(second);
                            reversed.push(first);
                            break;
                        }
                        PathNode::More { previous, step } => {
                            reversed.push(step);
                            node = previous.as_ref();
                        }
                    }
                }
                for step in reversed.into_iter().rev() {
                    collect_step_candidate(step, group_start, output);
                }
            }
        }
    }
}

fn collect_step_candidate<'spans>(
    step: &PathStep<'spans>,
    group_start: usize,
    output: &mut Vec<IndexedCandidate<'spans>>,
) {
    if step.span.token.start == group_start {
        output.push(IndexedCandidate {
            atom_index: step.atom_index,
            sequence: step.sequence,
            span: step.span.clone(),
        });
    }
}

fn compare_node_steps(left: &PathNode<'_>, right: &PathNode<'_>) -> Ordering {
    match (left, right) {
        (PathNode::Pair(left_first, left_second), PathNode::Pair(right_first, right_second)) => {
            compare_step(left_first, right_first)
                .then_with(|| compare_step(left_second, right_second))
        }
        (
            PathNode::More {
                previous: left_previous,
                step: left_step,
            },
            PathNode::More {
                previous: right_previous,
                step: right_step,
            },
        ) => compare_node_steps(left_previous, right_previous)
            .then_with(|| compare_step(left_step, right_step)),
        _ => Ordering::Equal,
    }
}

fn compare_step(left: &PathStep<'_>, right: &PathStep<'_>) -> Ordering {
    left.atom_index
        .cmp(&right.atom_index)
        .then_with(|| left.sequence.cmp(&right.sequence))
}

fn sequence_at(node: &PathNode<'_>, len: usize, index: usize) -> usize {
    debug_assert!(index < len);
    match node {
        PathNode::Pair(first, second) => {
            debug_assert_eq!(len, 2);
            if index == 0 {
                first.sequence
            } else {
                second.sequence
            }
        }
        PathNode::More { previous, step } => {
            if index + 1 == len {
                step.sequence
            } else {
                sequence_at(previous, len - 1, index)
            }
        }
    }
}

fn atom_index_at(node: &PathNode<'_>, len: usize, index: usize) -> usize {
    debug_assert!(index < len);
    match node {
        PathNode::Pair(first, second) => {
            if index == 0 {
                first.atom_index
            } else {
                second.atom_index
            }
        }
        PathNode::More { previous, step } => {
            if index == len - 1 {
                step.atom_index
            } else {
                atom_index_at(previous, len - 1, index)
            }
        }
    }
}

#[cfg(test)]
pub(super) fn select_verified_spans(
    text: &str,
    atom_spans: &[Vec<VerifiedSpan>],
    policy: PhrasePolicy,
    limit: PhraseMatchLimit,
) -> PhraseSelection {
    let mut candidates = atom_spans
        .iter()
        .enumerate()
        .flat_map(|(atom_index, spans)| {
            spans
                .iter()
                .cloned()
                .map(move |span| PendingCandidate { atom_index, span })
        })
        .collect::<Vec<_>>();
    candidates.sort_by_key(|candidate| {
        (
            candidate.span.token.start,
            candidate.atom_index,
            candidate.span.token.end,
            candidate.span.core.start,
            candidate.span.core.end,
        )
    });
    let mut next_sequence = vec![0; atom_spans.len()];
    let mut metrics = MetricCursor::new(text);
    let mut selector = StreamingSelector::new(atom_spans.len(), None, policy, 0, false);
    let mut selection = empty_selection();
    let mut emit = |matched, route, _| collect_match(&mut selection, limit, matched, route);
    let offset = 0;
    while offset < candidates.len() {
        let start_byte = candidates[offset].span.token.start;
        let end_offset = offset
            + candidates[offset..]
                .partition_point(|candidate| candidate.span.token.start == start_byte);
        let start = metrics.advance_to(start_byte);
        selector.advance_to(start);
        if !selector.settle::<false>(true, &mut emit) {
            return selection;
        }
        for candidate in candidates.drain(offset..end_offset) {
            let sequence = next_sequence[candidate.atom_index];
            next_sequence[candidate.atom_index] += 1;
            let Some(token) = text.get(candidate.span.token.clone()) else {
                continue;
            };
            let end = start.advance(token);
            selector.push(
                IndexedCandidate {
                    atom_index: candidate.atom_index,
                    sequence,
                    span: Cow::Owned(candidate.span),
                },
                end,
            );
        }
        selector.finish_group(text, start_byte, start);
        if !selector.settle::<false>(true, &mut emit) {
            return selection;
        }
    }
    selector.settle::<false>(false, &mut emit);
    selection
}
