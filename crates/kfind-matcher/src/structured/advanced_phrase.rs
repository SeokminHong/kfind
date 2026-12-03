use std::collections::HashSet;
use std::ops::ControlFlow;
use std::sync::Arc;

use kfind_data::ComponentResource;
#[cfg(feature = "contextual-evidence")]
use kfind_data::PredicateFrames;
use kfind_morph::CoarsePos;
use kfind_query::{AtomPlan, QueryComposition, QueryPlan, RoutedMatch};

use super::{InputView, ProjectedMatch};
use crate::morph::streaming_phrase::{select_verified, verified_atoms};
use crate::robust::{RobustMatcher, RobustnessPolicy};
use crate::{MorphMatcher, SearchDiagnostics, SearchStatus};

#[derive(Debug)]
pub(super) struct CompoundSearch {
    matcher: Arc<MorphMatcher>,
    atoms: Vec<AtomSearch>,
}

#[derive(Debug)]
enum AtomSearch {
    Standard,
    Advanced(RobustMatcher),
    Failed,
}

impl CompoundSearch {
    pub(super) fn new(
        matcher: Arc<MorphMatcher>,
        component: Option<Arc<ComponentResource>>,
        policy: RobustnessPolicy,
    ) -> Self {
        let plan = matcher.plan();
        let atoms = plan
            .atoms
            .iter()
            .map(|atom| {
                if atom
                    .analyses
                    .iter()
                    .all(|analysis| analysis.coarse_pos == CoarsePos::Literal)
                {
                    return AtomSearch::Standard;
                }
                let atom = standalone(plan, atom);
                let atom = if let Some(resource) = &component {
                    MorphMatcher::with_component_resource(atom, Arc::clone(resource))
                } else {
                    MorphMatcher::new(atom)
                };
                match atom {
                    Ok(atom) => {
                        AtomSearch::Advanced(RobustMatcher::new(atom, policy, component.clone()))
                    }
                    Err(_) => AtomSearch::Failed,
                }
            })
            .collect();
        Self { matcher, atoms }
    }

    pub(super) fn initial_status(&self) -> SearchStatus {
        self.atoms
            .iter()
            .map(|atom| match atom {
                AtomSearch::Standard => SearchStatus::Complete,
                AtomSearch::Advanced(matcher) => matcher.initial_recovery_status(),
                AtomSearch::Failed => SearchStatus::Failed,
            })
            .max()
            .unwrap_or_default()
    }

    pub(super) fn visit(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        #[cfg_attr(not(feature = "contextual-evidence"), allow(unused_variables))] precise: bool,
        #[cfg(feature = "contextual-evidence")] frames: Option<&PredicateFrames>,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        let plan = self.matcher.plan();
        let mut status = self.initial_status();
        let complete = view.visit(source, plan.explicit_literal, |region| {
            let text = region.text();
            let mut recovered = HashSet::new();
            let candidates = verified_atoms(&self.matcher, text, diagnostics);
            let mut atoms = Vec::with_capacity(candidates.len());
            for (index, (atom, canonical)) in self.atoms.iter().zip(candidates).enumerate() {
                let AtomSearch::Advanced(matcher) = atom else {
                    atoms.push(canonical.into_iter().flat_map(|hit| hit.atoms).collect());
                    continue;
                };
                #[cfg(feature = "contextual-evidence")]
                let evaluated = if precise {
                    matcher.precision_for_atom_candidates(text, frames, Some(canonical))
                } else {
                    Ok(matcher.search_atom_candidates(text, canonical))
                };
                #[cfg(not(feature = "contextual-evidence"))]
                let evaluated = Ok::<_, ()>(matcher.search_atom_candidates(text, canonical));
                let Ok((matches, report)) = evaluated else {
                    status = status.max(SearchStatus::Unsupported);
                    return ControlFlow::Continue(());
                };
                status = status.max(report.status);
                let mut spans = Vec::with_capacity(matches.len());
                for hit in matches {
                    for span in hit.matched.atoms {
                        if hit.recovery.is_some() {
                            recovered.insert((index, span.token.clone(), span.core.clone()));
                        }
                        spans.push(span);
                    }
                }
                spans.sort_unstable_by_key(|span| {
                    (
                        span.token.start,
                        span.token.end,
                        span.core.start,
                        span.core.end,
                    )
                });
                atoms.push(spans);
            }
            let finished = select_verified(plan, text, atoms, |matched, mut route| {
                if route.is_empty() {
                    route.extend(0..matched.atoms.len());
                }
                let used_recovery = route.iter().zip(&matched.atoms).any(|(&index, span)| {
                    recovered.contains(&(index, span.token.clone(), span.core.clone()))
                });
                let mut hit = region.project_match(RoutedMatch {
                    matched,
                    query_atom_indices: route,
                });
                hit.recovered = used_recovery;
                emit(hit)
            });
            if finished {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            }
        });
        if diagnostics.structural_verification_incomplete() {
            status = status.max(SearchStatus::Partial);
        }
        (complete.is_continue(), status)
    }
}

fn standalone(plan: &QueryPlan, atom: &AtomPlan) -> Arc<QueryPlan> {
    Arc::new(QueryPlan {
        raw_query: plan.raw_query.clone(),
        explicit_literal: false,
        atoms: vec![atom.clone()],
        composition: QueryComposition::Phrase,
        graph: None,
        phrase_policy: plan.phrase_policy,
        normalization: plan.normalization,
        limits: plan.limits,
        diagnostics: Vec::new(),
        particle_allomorphs: Arc::clone(&plan.particle_allomorphs),
        particle_transitions: Arc::clone(&plan.particle_transitions),
        auxiliary_particle_rules: Arc::clone(&plan.auxiliary_particle_rules),
        predicate_ending_initial_particle_rules: Arc::clone(
            &plan.predicate_ending_initial_particle_rules,
        ),
        estimated_matcher_bytes: plan.estimated_matcher_bytes,
    })
}
