use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::Arc;

use kfind_data::ComponentResource;
#[cfg(feature = "contextual-evidence")]
use kfind_data::PredicateFrames;
use kfind_morph::CoarsePos;
use kfind_query::{AtomPlan, PhraseMatch, QueryComposition, QueryPlan, RoutedMatch};

use super::{InputView, ProjectedAnalysis, ProjectedMatch};
use crate::morph::streaming_phrase::{VerifiedSelection, select_verified, verified_atoms};
use crate::robust::{RobustMatcher, RobustnessPolicy};
use crate::{MorphMatcher, SearchDiagnostics, SearchStatus};

#[derive(Debug)]
pub(super) struct CompoundSearch {
    matcher: Arc<MorphMatcher>,
    atoms: Vec<AtomSlot>,
}

#[derive(Debug)]
enum AtomSlot {
    Own(AtomSearch),
    SameAs(usize),
}

#[derive(Debug)]
enum AtomSearch {
    Standard,
    Advanced(RobustMatcher),
    Failed,
}

#[cfg(feature = "contextual-evidence")]
pub(super) enum Verification<'a> {
    Morphology,
    Precise(Option<&'a PredicateFrames>),
}

impl CompoundSearch {
    #[cfg(feature = "contextual-evidence")]
    pub(super) fn skips_recovery(&self) -> bool {
        self.atoms.iter().all(|slot| match slot {
            AtomSlot::Own(AtomSearch::Advanced(matcher)) => matcher.skips_recovery(),
            _ => true,
        })
    }

    pub(super) fn has_recovery_anchor(&self, source: &[u8]) -> bool {
        self.atoms.iter().any(|atom| match atom {
            AtomSlot::Own(AtomSearch::Advanced(matcher)) => matcher.has_recovery_anchor(source),
            _ => false,
        })
    }

    pub(super) fn new(
        matcher: Arc<MorphMatcher>,
        component: Option<Arc<ComponentResource>>,
        policy: RobustnessPolicy,
    ) -> Self {
        let plan = matcher.plan();
        let atoms = plan
            .atoms
            .iter()
            .enumerate()
            .map(|(index, atom)| {
                if let Some(first) = plan.atoms[..index].iter().position(|other| other == atom) {
                    return AtomSlot::SameAs(first);
                }
                if atom
                    .analyses
                    .iter()
                    .all(|analysis| analysis.coarse_pos == CoarsePos::Literal)
                {
                    return AtomSlot::Own(AtomSearch::Standard);
                }
                let atom = standalone(plan, atom);
                let atom = if let Some(resource) = &component {
                    MorphMatcher::with_component_resource(atom, Arc::clone(resource))
                } else {
                    MorphMatcher::new(atom)
                };
                AtomSlot::Own(match atom {
                    Ok(atom) => {
                        AtomSearch::Advanced(RobustMatcher::new(atom, policy, component.clone()))
                    }
                    Err(_) => AtomSearch::Failed,
                })
            })
            .collect();
        Self { matcher, atoms }
    }

    pub(super) fn initial_status(&self) -> SearchStatus {
        self.atoms
            .iter()
            .map(|atom| match atom {
                AtomSlot::Own(AtomSearch::Advanced(matcher)) => matcher.initial_recovery_status(),
                AtomSlot::Own(AtomSearch::Failed) => SearchStatus::Failed,
                AtomSlot::Own(AtomSearch::Standard) | AtomSlot::SameAs(_) => SearchStatus::Complete,
            })
            .max()
            .unwrap_or_default()
    }

    pub(super) fn visit(
        &self,
        source: &str,
        view: InputView,
        diagnostics: &SearchDiagnostics,
        #[cfg(feature = "contextual-evidence")] verification: Verification<'_>,
        details: bool,
        mut emit: impl FnMut(ProjectedMatch) -> bool,
    ) -> (bool, SearchStatus) {
        let plan = self.matcher.plan();
        let mut status = self.initial_status();
        let representatives = self
            .atoms
            .iter()
            .enumerate()
            .map(|(index, slot)| match slot {
                AtomSlot::Own(_) => index,
                AtomSlot::SameAs(first) => *first,
            })
            .collect::<Vec<_>>();
        let complete = view.visit_advanced_batches(
            source,
            &self.matcher,
            diagnostics,
            |region, starts, next| {
                let text = region.text();
                let selection = VerifiedSelection {
                    representatives: &representatives,
                    start: starts.start,
                    preserve_routes: details,
                };
                let observe_status = |at| {
                    starts.contains(&at)
                        && diagnostics.observes_verification_start(|| region.cover(at..at).start)
                };
                #[cfg(feature = "contextual-evidence")]
                if let Verification::Precise(frames) = verification
                    && self.skips_recovery()
                {
                    let resolvers = self
                        .atoms
                        .iter()
                        .map(|slot| match slot {
                            AtomSlot::Own(AtomSearch::Advanced(matcher)) => {
                                matcher.canonical_precision_resolver()
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    let verifiers = self
                        .atoms
                        .iter()
                        .zip(&resolvers)
                        .map(|(slot, resolver)| match slot {
                            AtomSlot::Own(AtomSearch::Advanced(matcher)) => matcher
                                .canonical_candidate_verifier(text, resolver.as_ref(), frames)
                                .map(Some),
                            _ => Ok(None),
                        })
                        .collect::<Result<Vec<_>, _>>();
                    let Ok(mut verifiers) = verifiers else {
                        status = status.max(SearchStatus::Unsupported);
                        return ControlFlow::Continue(());
                    };
                    let observers = details
                        .then(|| {
                            self.atoms
                                .iter()
                                .zip(&resolvers)
                                .map(|(slot, resolver)| match slot {
                                    AtomSlot::Own(AtomSearch::Advanced(matcher)) => matcher
                                        .canonical_candidate_observer(
                                            text,
                                            resolver.as_ref(),
                                            frames,
                                        )
                                        .map(Some),
                                    _ => Ok(None),
                                })
                                .collect::<Result<Vec<_>, _>>()
                        })
                        .transpose();
                    let Ok(mut observers) = observers else {
                        status = status.max(SearchStatus::Unsupported);
                        return ControlFlow::Continue(());
                    };
                    let mut project = |matched: PhraseMatch, mut query_atom_indices: Vec<usize>| {
                        if query_atom_indices.is_empty() {
                            query_atom_indices.extend(0..matched.atoms.len());
                        }
                        let precision = observers.as_mut().map_or_else(Vec::new, |observers| {
                            query_atom_indices
                                .iter()
                                .zip(&matched.atoms)
                                .filter_map(|(&index, span)| {
                                    let observe = observers[representatives[index]].as_mut()?;
                                    Some(region.project_precision(index, &observe(span)))
                                })
                                .collect()
                        });
                        let mut hit = region.project_match(RoutedMatch {
                            matched,
                            query_atom_indices,
                        });
                        hit.precision = precision;
                        hit
                    };
                    let finished =
                        crate::morph::streaming_phrase::select_with_candidate_verification(
                            &self.matcher,
                            text,
                            selection,
                            diagnostics,
                            |index, candidate| {
                                verifiers[index].as_mut().is_none_or(|verify| {
                                    let (keep, verification) = verify(candidate);
                                    if starts.contains(&candidate.token.start)
                                        && diagnostics.observes_verification_start(|| {
                                            region.cover(candidate.token.clone()).start
                                        })
                                    {
                                        status = status.max(verification);
                                    }
                                    keep
                                })
                            },
                            |matched, route, alternatives| {
                                if !starts.contains(&matched.span.start) {
                                    return true;
                                }
                                *next = (*next).max(matched.span.end);
                                let mut hit = project(matched, route);
                                hit.alternatives = alternatives
                                    .into_iter()
                                    .map(|other| {
                                        ProjectedAnalysis::from(project(
                                            other.matched,
                                            other.query_atom_indices,
                                        ))
                                    })
                                    .collect();
                                emit(hit)
                            },
                        );
                    return if finished {
                        ControlFlow::Continue(())
                    } else {
                        ControlFlow::Break(())
                    };
                }
                let mut recovered = HashMap::new();
                #[cfg(feature = "contextual-evidence")]
                let mut precision = HashMap::new();
                let candidates = verified_atoms(&self.matcher, text, &representatives, diagnostics);
                let mut atoms: Vec<Vec<_>> = Vec::with_capacity(candidates.len());
                for (index, (atom, canonical)) in self.atoms.iter().zip(candidates).enumerate() {
                    if let AtomSlot::SameAs(_) = atom {
                        atoms.push(Vec::new());
                        continue;
                    }
                    let AtomSlot::Own(AtomSearch::Advanced(matcher)) = atom else {
                        atoms.push(canonical.into_iter().flat_map(|hit| hit.atoms).collect());
                        continue;
                    };
                    #[cfg(feature = "contextual-evidence")]
                    let mut observations = (details
                        && matches!(verification, Verification::Precise(_)))
                    .then(crate::robust::PrecisionObservations::new);
                    #[cfg(feature = "contextual-evidence")]
                    let evaluated = match verification {
                        Verification::Precise(frames) => matcher.precision_for_atom_candidates(
                            text,
                            frames,
                            Some(canonical),
                            observations.as_mut(),
                            &observe_status,
                        ),
                        Verification::Morphology => {
                            Ok(matcher.search_atom_candidates(text, canonical, &observe_status))
                        }
                    };
                    #[cfg(not(feature = "contextual-evidence"))]
                    let evaluated = Ok::<_, ()>(matcher.search_atom_candidates(
                        text,
                        canonical,
                        &observe_status,
                    ));
                    let Ok((matches, report)) = evaluated else {
                        status = status.max(SearchStatus::Unsupported);
                        return ControlFlow::Continue(());
                    };
                    status = status.max(report.status);
                    let mut spans = Vec::with_capacity(matches.len());
                    for hit in matches {
                        #[cfg(feature = "contextual-evidence")]
                        let mut decision = observations.as_mut().and_then(|observations| {
                            observations.remove(&(hit.matched.span.start, hit.matched.span.end))
                        });
                        for span in hit.matched.atoms {
                            #[cfg(feature = "contextual-evidence")]
                            if let Some(observation) = decision.take() {
                                precision.insert(
                                    (index, span.token.clone(), span.core.clone()),
                                    observation,
                                );
                            }
                            if let Some(evidence) = &hit.recovery {
                                recovered.insert(
                                    (index, span.token.clone(), span.core.clone()),
                                    details.then(|| evidence.clone()),
                                );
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
                let project = |matched: PhraseMatch, mut route: Vec<usize>| {
                    if route.is_empty() {
                        route.extend(0..matched.atoms.len());
                    }
                    let mut used_recovery = false;
                    let mut recoveries = Vec::new();
                    for (&index, span) in route.iter().zip(&matched.atoms) {
                        if let Some(recovery) = recovered.get(&(
                            representatives[index],
                            span.token.clone(),
                            span.core.clone(),
                        )) {
                            used_recovery = true;
                            if let Some(evidence) = recovery {
                                recoveries.push(region.project_recovery(
                                    index,
                                    span.token.clone(),
                                    evidence,
                                ));
                            }
                        }
                    }
                    #[cfg(feature = "contextual-evidence")]
                    let decisions = route
                        .iter()
                        .zip(&matched.atoms)
                        .filter_map(|(&index, span)| {
                            let decision = precision.get(&(
                                representatives[index],
                                span.token.clone(),
                                span.core.clone(),
                            ))?;
                            Some(region.project_precision(index, decision))
                        })
                        .collect();
                    let mut hit = region.project_match(RoutedMatch {
                        matched,
                        query_atom_indices: route,
                    });
                    hit.recovered = used_recovery;
                    hit.recoveries = recoveries;
                    #[cfg(feature = "contextual-evidence")]
                    {
                        hit.precision = decisions;
                    }
                    hit
                };
                let finished = select_verified(
                    plan,
                    text,
                    &atoms,
                    selection,
                    |matched, route, alternatives| {
                        if !starts.contains(&matched.span.start) {
                            return true;
                        }
                        *next = (*next).max(matched.span.end);
                        let mut hit = project(matched, route);
                        hit.alternatives = alternatives
                            .into_iter()
                            .map(|other| {
                                ProjectedAnalysis::from(project(
                                    other.matched,
                                    other.query_atom_indices,
                                ))
                            })
                            .collect();
                        emit(hit)
                    },
                );
                if finished {
                    ControlFlow::Continue(())
                } else {
                    ControlFlow::Break(())
                }
            },
        );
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
