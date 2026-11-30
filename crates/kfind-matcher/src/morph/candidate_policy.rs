use kfind_data::DataFinePos;
use kfind_morph::{
    ConstraintResolver, DEFAULT_LATTICE_NODE_LIMIT, verify_copula_surface_after_nominal,
    verify_predicate_continuation,
};
use kfind_query::{
    AtomPlan, BoundaryPolicy, CandidateConsumption, CandidateDecision, CandidateProgram,
    QueryComposition,
};
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_normalization::UnicodeNormalization;

use crate::boundary::{
    bounded_surrounding_token_span, is_boundary_after, is_boundary_before, previous_character,
    surrounding_token_span,
};

use super::{
    ADNOMINAL_RULE_IDS, ExecutedCandidate, MorphMatcher, StructuralCache, context,
    has_quotative_adnominal_head, source_aligned_compound_predicate_position,
};

mod competing_analyses;
mod punctuated_particle;

const ADNOMINAL_BOUND_HEADS: &[&str] =
    include!("../../../../data/rules/krdict-adnominal-bound-heads.rs");

impl MorphMatcher {
    pub(super) fn accepts_program<'a>(
        &self,
        haystack: &'a [u8],
        candidate: &mut ExecutedCandidate,
        branch: &CandidateProgram,
        atom: &AtomPlan,
        structural_cache: &mut StructuralCache<'a>,
    ) -> bool {
        let boundary = atom.boundary;
        if branch.is_attested_saisiot_component() {
            let accepted = is_boundary_before(haystack, candidate.anchor.start)
                && (is_boundary_after(haystack, candidate.consumed.end) || {
                    let whole = surrounding_token_span(haystack, candidate.anchor.clone());
                    context::normalized_token(haystack, candidate.anchor.clone()).is_some_and(
                        |host| {
                            context::normalized_token(haystack, candidate.anchor.end..whole.end)
                                .is_some_and(|suffix| {
                                    host.chars().next_back().is_some_and(|last| {
                                        verify_copula_surface_after_nominal(last, &suffix)
                                    })
                                })
                        },
                    )
                });
            if accepted {
                candidate.consumed = candidate.verified.core.clone();
                candidate.verified.token = candidate.verified.core.clone();
                if !candidate.verified.origins.is_empty() {
                    candidate.verified.origins.clone_from(&branch.origins);
                }
                candidate.suffix_rules.clear();
            }
            return accepted;
        }
        if boundary == BoundaryPolicy::Smart
            && punctuated_particle::rejects(
                haystack,
                &candidate.consumed,
                branch,
                atom,
                &self.particle_verifier,
            )
        {
            return false;
        }
        if boundary == BoundaryPolicy::Any && branch.is_dependent_nominal_copula_ending() {
            return self.constraint_resolver.as_ref().is_some_and(|resolver| {
                self.accepts_nominal_copula_ending(haystack, candidate, branch, resolver, &[])
            });
        }
        if boundary == BoundaryPolicy::Any && branch.is_pronoun_topic_contraction() {
            return self.constraint_resolver.as_ref().is_some_and(|resolver| {
                context::accepts_pronoun_topic(
                    haystack,
                    &candidate.verified.token,
                    resolver,
                    boundary,
                )
            });
        }
        if boundary == BoundaryPolicy::Any && branch.is_pronoun_object_contraction() {
            return self.constraint_resolver.as_ref().is_some_and(|resolver| {
                context::accepts_pronoun_object(haystack, &candidate.verified.token, resolver)
            });
        }
        if boundary == BoundaryPolicy::Any && branch.is_attributive_pronoun_contraction() {
            return self.constraint_resolver.as_ref().is_some_and(|resolver| {
                context::accepts_attributive_pronoun(haystack, &candidate.verified.token, resolver)
            });
        }
        if boundary == BoundaryPolicy::Any && branch.consumption.composes_copula_host() {
            return is_boundary_before(haystack, candidate.consumed.start)
                && is_boundary_after(haystack, candidate.consumed.end)
                && self.constraint_resolver.as_ref().is_some_and(|resolver| {
                    self.accepts_lost_span_copula_ending(haystack, candidate, branch, resolver)
                });
        }
        if boundary == BoundaryPolicy::Smart
            && let CandidateConsumption::PredicateContinuation {
                source_positions, ..
            } = branch.consumption
            && source_positions
                == kfind_morph::PredicatePosSet::one(kfind_morph::PredicatePos::Adjective)
            && !branch.origins.is_empty()
            && branch.origins.iter().all(|origin| {
                origin
                    .rule_path
                    .last()
                    .is_some_and(|rule| rule.as_str() == "ending.present-adnominal")
            })
            && !is_boundary_before(haystack, candidate.verified.core.start)
            && !self.constraint_resolver.as_ref().is_some_and(|resolver| {
                let core = &candidate.verified.core;
                let whole = surrounding_token_span(haystack, core.clone());
                source_aligned_compound_predicate_position(
                    haystack,
                    core,
                    &whole,
                    source_positions,
                    resolver,
                )
            })
        {
            return false;
        }
        if boundary == BoundaryPolicy::Smart
            && matches!(
                branch.consumption,
                CandidateConsumption::PredicateContinuation {
                    pos: kfind_morph::PredicatePos::Copula,
                    ..
                }
            )
            && (branch.anchor.as_ref() == "다".as_bytes()
                || candidate.suffix_rules.windows(2).any(|pair| {
                    matches!(pair, [ending, particle]
                        if ending.as_str() == "ending.interrogative-nga"
                            && particle.as_str() == "particle.object")
                }))
            && previous_character(haystack, candidate.anchor.start).is_none_or(|previous| {
                previous.is_whitespace()
                    || matches!(
                        get_general_category(previous),
                        GeneralCategory::OpenPunctuation | GeneralCategory::InitialPunctuation
                    )
                    || (matches!(previous, '\'' | '"')
                        && previous_character(
                            haystack,
                            candidate.anchor.start - previous.len_utf8(),
                        )
                        .is_none_or(char::is_whitespace))
            })
        {
            return false;
        }
        if boundary == BoundaryPolicy::Any
            && let Some((first, rest)) = branch.origins.split_first()
            && let Some(rule) = first.rule_path.last()
            && matches!(
                rule.as_str(),
                "ending.archaic-honorific-sa" | "ending.humble-wa"
            )
            && rest
                .iter()
                .all(|origin| origin.rule_path.last() == Some(rule))
            && !is_boundary_after(haystack, candidate.consumed.end)
        {
            return false;
        }
        if boundary == BoundaryPolicy::Smart {
            let span = &candidate.consumed;
            let archaic_honorific = candidate
                .suffix_rules
                .last()
                .or_else(|| {
                    let (first, rest) = branch.origins.split_first()?;
                    let rule = first.rule_path.last()?;
                    rest.iter()
                        .all(|origin| origin.rule_path.last() == Some(rule))
                        .then_some(rule)
                })
                .is_some_and(|rule| rule.as_str() == "ending.archaic-honorific-sa");
            let structural_honorific =
                matches!(
                    branch.consumption,
                    CandidateConsumption::StructuralPredicateEnding { .. }
                ) && context::normalized_token(haystack, candidate.anchor.end..span.end)
                    .is_some_and(|suffix| matches!(suffix.as_ref(), "사" | "으사"));
            if (archaic_honorific || structural_honorific)
                && (!is_boundary_after(haystack, span.end)
                    || self.constraint_resolver.as_ref().is_some_and(|resolver| {
                        context::normalized_token(haystack, span.clone()).is_some_and(|word| {
                            resolver.has_exact_nominal_surface(&word)
                                && context::next_word_on_line(haystack, span.end).is_some_and(
                                    |(end, next)| {
                                        resolver.has_nominal_with_optional_particles(&next)
                                            || (resolver.has_exact_conjunctive_adverb(&next)
                                                && context::next_word_on_line(haystack, end)
                                                    .is_some_and(|(_, head)| {
                                                        resolver.has_independent_nominal_head(&head)
                                                    }))
                                    },
                                )
                        })
                    }))
            {
                return false;
            }
        }
        if boundary == BoundaryPolicy::Smart
            && has_directive_ram_ending(haystack, candidate, branch)
            && self.constraint_resolver.as_ref().is_some_and(|resolver| {
                let token = &candidate.consumed;
                context::normalized_token(haystack, token.clone())
                    .is_some_and(|word| resolver.has_exact_nominal_surface(&word))
                    && context::next_word_on_line(haystack, token.end).is_some_and(|(end, next)| {
                        resolver.has_nominal_with_optional_particles(&next)
                            || (resolver.has_predicate_adnominal_surface(&next)
                                && context::next_word_on_line(haystack, end).is_some_and(
                                    |(_, head)| resolver.has_nominal_with_optional_particles(&head),
                                ))
                    })
            })
        {
            return false;
        }
        if boundary == BoundaryPolicy::Smart
            && candidate
                .suffix_rules
                .last()
                .is_some_and(|rule| rule.as_str() == "ending.propositive-se")
            && !is_boundary_before(haystack, candidate.verified.core.start)
            && !self.constraint_resolver.as_ref().is_some_and(|resolver| {
                context::normalized_token(
                    haystack,
                    surrounding_token_span(haystack, candidate.verified.core.clone()),
                )
                .is_some_and(|token| {
                    resolver
                        .has_complete_attached_auxiliary_path(&token, DEFAULT_LATTICE_NODE_LIMIT)
                })
            })
        {
            return false;
        }
        if boundary == BoundaryPolicy::Smart
            && candidate.suffix_rules.iter().any(|rule| {
                matches!(
                    rule.as_str(),
                    "ending.concessive-nieundeul" | "ending.counterfactual-deondeul"
                )
            })
            && !branch
                .structural_patterns()
                .iter()
                .any(|pattern| pattern.fine_pos == DataFinePos::Vcp)
            && (!is_boundary_before(haystack, candidate.verified.core.start)
                || self.constraint_resolver.as_ref().is_some_and(|resolver| {
                    context::normalized_token(haystack, candidate.consumed.clone()).is_some_and(
                        |word| {
                            let plural_nominal = word.strip_suffix('들').is_some_and(|host| {
                                resolver.has_exact_nominal_surface(host)
                                    && !resolver.has_predicate_adnominal_surface(host)
                                    && !resolver.has_exact_predicate_connective_path(
                                        &word,
                                        kfind_morph::PredicatePosSet::one(
                                            kfind_morph::PredicatePos::Verb,
                                        ) | kfind_morph::PredicatePosSet::one(
                                            kfind_morph::PredicatePos::Adjective,
                                        ),
                                    )
                            });
                            plural_nominal
                                || (resolver.has_exact_non_copula_predicate_surface(&word)
                                    && context::next_word(haystack, candidate.consumed.end)
                                        .is_some_and(|next| {
                                            resolver.has_adnominal_dependent_noun(&word, &next)
                                                || (resolver.has_predicate_adnominal_surface(&word)
                                                    && resolver.has_independent_nominal_head(&next))
                                        }))
                        },
                    )
                }))
        {
            return false;
        }
        if boundary == BoundaryPolicy::Smart
            && !is_boundary_before(haystack, candidate.verified.core.start)
            && !is_boundary_after(haystack, candidate.consumed.end)
            && branch
                .origins
                .iter()
                .flat_map(|origin| &origin.rule_path)
                .chain(&candidate.suffix_rules)
                .any(|rule| rule.as_str() == "ending.connective-doe")
        {
            return false;
        }
        if boundary == BoundaryPolicy::Smart
            && !branch.origins.is_empty()
            && branch.origins.iter().all(|origin| {
                origin.rule_path.last().is_some_and(|rule| {
                    matches!(
                        rule.as_str(),
                        "ending.prohibitive-short" | "ending.prohibitive-short-polite"
                    )
                })
            })
        {
            return self.accepts_token_boundary(haystack, &candidate.verified, branch)
                && context::previous_word(haystack, candidate.verified.core.start).is_some_and(
                    |previous| {
                        previous.ends_with('지')
                            && self.constraint_resolver.as_ref().is_some_and(|resolver| {
                                resolver.has_negative_connective_host(&previous)
                            })
                    },
                );
        }
        if boundary == BoundaryPolicy::Smart
            && let Some(resolver) = self.constraint_resolver.as_ref()
            && let Some(accepts) = decide_request_dalla(haystack, candidate, branch, atom, resolver)
        {
            return accepts;
        }
        if boundary == BoundaryPolicy::Smart
            && matches!(
                branch.consumption,
                CandidateConsumption::PredicateContinuation {
                    pos: kfind_morph::PredicatePos::Copula,
                    ..
                }
            )
            && is_boundary_before(haystack, candidate.verified.core.start)
            && candidate
                .suffix_rules
                .iter()
                .any(|rule| rule.as_str() == "ending.connective-meuro")
        {
            return false;
        }
        if boundary == BoundaryPolicy::Smart
            && matches!(
                branch.consumption,
                CandidateConsumption::PredicateContinuation {
                    continuation: kfind_morph::ContinuationState::NieunEnding,
                    ..
                }
            )
            && candidate
                .suffix_rules
                .iter()
                .any(|rule| rule.as_str() == "ending.connective-neunde")
            && self.constraint_resolver.as_ref().is_some_and(|resolver| {
                rejects_background_conjunction(haystack, candidate, resolver)
            })
        {
            return false;
        }
        if boundary == BoundaryPolicy::Smart
            && self.constraint_resolver.as_ref().is_some_and(|resolver| {
                self.has_invalid_terminal_na_boundary(haystack, candidate, branch, resolver)
                    || self.has_adnominal_instead_of_topic(haystack, candidate, branch, resolver)
                    || self.has_determiner_frame_for_alternative(haystack, candidate, resolver)
                    || self.has_college_name_instead_of_abbreviation(
                        haystack, candidate, branch, resolver,
                    )
                    || has_alternative_frame_for_determiner(
                        haystack, candidate, branch, atom, resolver,
                    )
                    || punctuated_particle::rejects_quoted_determiner_prefix(
                        haystack,
                        &candidate.verified.core,
                        branch,
                        atom,
                        resolver,
                        &self.particle_verifier,
                    )
                    || match competing_analyses::assess(haystack, candidate, branch, resolver) {
                        competing_analyses::CompetitionAssessment::Violated(_) => true,
                        competing_analyses::CompetitionAssessment::Unresolved => {
                            competing_analyses::rejects_other_boundary(
                                haystack, candidate, branch, atom, resolver,
                            )
                        }
                        competing_analyses::CompetitionAssessment::Supported { .. }
                        | competing_analyses::CompetitionAssessment::Ambiguous { .. } => false,
                    }
            })
        {
            return false;
        }
        if boundary == BoundaryPolicy::Smart
            && let Some(resolver) = self.constraint_resolver.as_ref()
            && self.has_entry_motion_component(haystack, candidate, branch, atom, resolver)
        {
            candidate.consumed.end = candidate.anchor.end;
            candidate.verified.token.end = candidate.anchor.end;
            if !candidate.verified.origins.is_empty() {
                candidate.verified.origins.clone_from(&branch.origins);
            }
            candidate.suffix_rules.clear();
            return true;
        }
        if boundary == BoundaryPolicy::Smart
            && matches!(
                branch.consumption,
                CandidateConsumption::NominalParticleChain { .. }
            )
            && let Some(resolver) = self.constraint_resolver.as_ref()
            && has_dependent_quotative_frame(haystack, candidate, resolver)
        {
            candidate.consumed.end = candidate.verified.core.end;
            candidate.verified.token.end = candidate.verified.core.end;
            if !candidate.verified.origins.is_empty() {
                candidate.verified.origins.clone_from(&branch.origins);
            }
            candidate.suffix_rules.clear();
        }
        if boundary == BoundaryPolicy::Smart
            && matches!(
                branch.consumption,
                CandidateConsumption::PredicateContinuation {
                    pos: kfind_morph::PredicatePos::Verb,
                    ..
                }
            )
            && (candidate
                .suffix_rules
                .last()
                .is_some_and(|rule| rule.as_str() == "ending.connective-go")
                || (candidate.suffix_rules.is_empty()
                    && branch.origins.iter().any(|origin| {
                        origin
                            .rule_path
                            .last()
                            .is_some_and(|rule| rule.as_str() == "ending.connective-go")
                    })))
            && self.constraint_resolver.as_ref().is_some_and(|resolver| {
                has_object_marked_adverbial_connective(haystack, &candidate.consumed, resolver)
            })
        {
            return true;
        }
        let accepted = match &branch.decision {
            CandidateDecision::Boundary(_) => {
                self.accepts_token_boundary(haystack, &candidate.verified, branch)
                    || self.accepts_boundary_adnominal_interrogative(haystack, candidate, branch)
            }
            CandidateDecision::Structural(_) => {
                self.accepts_structural(haystack, candidate, branch, structural_cache)
            }
        };
        if accepted
            && boundary == BoundaryPolicy::Any
            && branch.can_extend_attached_auxiliary()
            && let Some(end) = self.verified_any_auxiliary_end(haystack, candidate, branch)
        {
            candidate.verified.token.end = end;
        }
        accepted
            || (boundary == BoundaryPolicy::Smart
                && competing_analyses::has_departure_doctrine_name(haystack, candidate, branch))
            || (boundary == BoundaryPolicy::Smart
                && self.constraint_resolver.as_ref().is_some_and(|resolver| {
                    competing_analyses::has_count_total_component(
                        haystack, candidate, branch, resolver,
                    )
                }))
            || (boundary == BoundaryPolicy::Smart
                && matches!(
                    branch.consumption,
                    CandidateConsumption::PredicateContinuation {
                        pos: kfind_morph::PredicatePos::Adjective,
                        ..
                    } | CandidateConsumption::StructuralPredicateEnding {
                        pos: kfind_morph::PredicatePos::Adjective,
                        ..
                    }
                )
                && branch.origins.iter().any(|origin| {
                    candidate
                        .suffix_rules
                        .last()
                        .or_else(|| origin.rule_path.last())
                        .is_some_and(|rule| ADNOMINAL_RULE_IDS.contains(&rule.as_str()))
                })
                && self.constraint_resolver.as_ref().is_some_and(|resolver| {
                    let consumed = &candidate.consumed;
                    let whole = surrounding_token_span(haystack, consumed.clone());
                    consumed.start > whole.start
                        && consumed.end == whole.end
                        && context::normalized_token(haystack, whole.start..consumed.start)
                            .zip(context::normalized_token(haystack, whole.clone()))
                            .is_some_and(|(left, token)| {
                                resolver.has_attached_adjective_adnominal(&token, left.len())
                                    && context::next_word_on_line(haystack, whole.end).is_some_and(
                                        |(_, head)| resolver.has_independent_nominal_head(&head),
                                    )
                            })
                }))
            || (self.plan.composition == QueryComposition::Phrase
                && self.plan.atoms.len() > 1
                && self.accepts_joined_nominal_phrase_component(haystack, candidate, branch, atom))
    }

    fn has_adnominal_instead_of_topic(
        &self,
        haystack: &[u8],
        candidate: &ExecutedCandidate,
        branch: &CandidateProgram,
        resolver: &ConstraintResolver,
    ) -> bool {
        let [rule] = candidate.suffix_rules.as_slice() else {
            return false;
        };
        let span = &candidate.consumed;
        rule.as_str() == "particle.topic"
            && matches!(
                branch.consumption,
                CandidateConsumption::NominalParticleChain { .. }
            )
            && candidate.verified.core.start == span.start
            && is_boundary_before(haystack, span.start)
            && is_boundary_after(haystack, span.end)
            && context::next_word_with_end(haystack, span.end).is_some_and(|(end, head)| {
                self.has_adnominal_bound_head(&head)
                    || (head.strip_prefix("데").is_some_and(|suffix| {
                        suffix.is_empty()
                            || self
                                .particle_verifier
                                .verify_exact("데", suffix)
                                .is_some_and(|matched| {
                                    matched
                                        .rule_path
                                        .first()
                                        .is_some_and(|rule| rule.as_str() == "particle.locative")
                                })
                    }) && context::has_elapsed_time_frame(
                        haystack,
                        end,
                        resolver,
                        &self.particle_verifier,
                    ))
            })
            && context::normalized_token(haystack, span.clone())
                .is_some_and(|token| resolver.has_predicate_adnominal_surface(&token))
    }

    fn has_college_name_instead_of_abbreviation(
        &self,
        haystack: &[u8],
        candidate: &ExecutedCandidate,
        branch: &CandidateProgram,
        resolver: &ConstraintResolver,
    ) -> bool {
        if !matches!(
            branch.consumption,
            CandidateConsumption::NominalParticleChain { .. }
        ) || (!branch.anchor.ends_with("대".as_bytes())
            && !branch.anchor.ends_with("\u{1103}\u{1162}".as_bytes()))
            || !is_boundary_before(haystack, candidate.anchor.start)
        {
            return false;
        }
        let Ok(whole) = bounded_surrounding_token_span(
            haystack,
            candidate.anchor.clone(),
            super::MAX_CONSUMPTION_BYTES,
        ) else {
            return false;
        };
        if whole.end <= candidate.anchor.end || whole.start != candidate.anchor.start {
            return false;
        }
        let Some(abbreviation) = context::normalized_token(haystack, candidate.anchor.clone())
        else {
            return false;
        };
        let Some(name) = abbreviation
            .strip_suffix('대')
            .filter(|name| !name.is_empty())
        else {
            return false;
        };
        context::normalized_token(haystack, candidate.anchor.end..whole.end).is_some_and(
            |trailing| {
                [("학교", "대학교"), ("학", "대학")]
                    .into_iter()
                    .any(|(end, head)| {
                        trailing.strip_prefix(end).is_some_and(|particles| {
                            self.particle_verifier
                                .verify_exact(head, particles)
                                .is_some()
                                && resolver.has_college_name_structure(name, &abbreviation, head)
                        })
                    })
            },
        )
    }

    fn has_entry_motion_component(
        &self,
        haystack: &[u8],
        candidate: &ExecutedCandidate,
        branch: &CandidateProgram,
        atom: &AtomPlan,
        resolver: &ConstraintResolver,
    ) -> bool {
        if branch.origins.is_empty()
            || !branch.origins.iter().all(|origin| {
                atom.analyses[usize::from(origin.analysis_index)]
                    .lemma
                    .as_ref()
                    == "들다"
                    && origin
                        .rule_path
                        .iter()
                        .any(|rule| rule.as_str() == "ending.aoeo")
            })
            || !context::normalized_token(haystack, candidate.anchor.clone())
                .is_some_and(|host| host == "들어")
        {
            return false;
        }
        let Ok(whole) = bounded_surrounding_token_span(
            haystack,
            candidate.anchor.clone(),
            super::MAX_CONSUMPTION_BYTES,
        ) else {
            return false;
        };
        whole.start == candidate.anchor.start
            && whole.end > candidate.anchor.end
            && context::normalized_token(haystack, whole.clone()).is_some_and(|token| {
                ConstraintResolver::has_enter_inflection(&token)
                    && resolver.has_predicate_adnominal_surface(&token)
            })
            && context::next_word_on_line(haystack, whole.end).is_some_and(|(_, head)| {
                head.char_indices()
                    .skip(1)
                    .map(|(end, _)| end)
                    .chain(std::iter::once(head.len()))
                    .any(|end| {
                        let (noun, particles) = head.split_at(end);
                        resolver.is_spatial_nominal(noun)
                            && self
                                .particle_verifier
                                .verify_exact(noun, particles)
                                .is_some()
                    })
            })
            && context::previous_matching_word_on_line(haystack, whole.start, |_, _| true)
                .is_none_or(|(start, word)| {
                    resolver.has_spatial_destination(&word)
                        && context::previous_non_adverb_on_line(haystack, start, resolver)
                            .is_none_or(|word| {
                                resolver.has_subject_marked_nominal(&word)
                                    || resolver.has_topic_marked_nominal(&word)
                            })
                })
    }

    fn has_adnominal_bound_head(&self, head: &str) -> bool {
        ADNOMINAL_BOUND_HEADS.iter().any(|&noun| {
            head.strip_prefix(noun).is_some_and(|suffix| {
                suffix.is_empty()
                    || self.particle_verifier.verify_exact(noun, suffix).is_some()
                    || noun
                        .chars()
                        .next_back()
                        .is_some_and(|last| verify_copula_surface_after_nominal(last, suffix))
            })
        })
    }

    fn has_determiner_frame_for_alternative(
        &self,
        haystack: &[u8],
        candidate: &ExecutedCandidate,
        resolver: &ConstraintResolver,
    ) -> bool {
        let span = &candidate.consumed;
        let Some(rule) = candidate.suffix_rules.last().map(|rule| rule.as_str()) else {
            return false;
        };
        let alternative = rule == "ending.alternative-deunji"
            || (rule == "structural.ending-path"
                && haystack
                    .get(candidate.anchor.end..span.end)
                    .is_some_and(|suffix| suffix == "든".as_bytes() || suffix == "든".as_bytes()));
        alternative
            && context::normalized_token(haystack, span.clone())
                .is_some_and(|word| resolver.has_whole_determiner(&word))
            && context::next_word(haystack, span.end).is_some_and(|head| {
                if !is_boundary_before(haystack, span.start) {
                    return resolver.has_independent_nominal_head(&head);
                }
                self.has_adnominal_bound_head(&head)
                    || (context::previous_word(haystack, span.start)
                        .is_some_and(|previous| resolver.has_nominal_genitive_surface(&previous))
                        && resolver.has_independent_nominal_head(&head))
            })
    }

    fn has_invalid_terminal_na_boundary(
        &self,
        haystack: &[u8],
        candidate: &ExecutedCandidate,
        branch: &CandidateProgram,
        resolver: &ConstraintResolver,
    ) -> bool {
        let span = &candidate.consumed;
        let all_end_in = |matches_ending: fn(&kfind_morph::RuleId) -> bool| {
            candidate.suffix_rules.last().map_or_else(
                || {
                    !branch.origins.is_empty()
                        && branch
                            .origins
                            .iter()
                            .all(|origin| origin.rule_path.last().is_some_and(matches_ending))
                },
                matches_ending,
            )
        };
        if !all_end_in(|rule| {
            matches!(
                rule.as_str(),
                "ending.connective-na" | "ending.interrogative-na"
            )
        }) || is_boundary_after(haystack, span.end)
        {
            return false;
        }
        if all_end_in(|rule| rule.as_str() == "ending.connective-na") {
            return true;
        }
        if !is_boundary_before(haystack, span.start) {
            return false;
        }
        let Ok(whole) =
            bounded_surrounding_token_span(haystack, span.clone(), super::MAX_CONSUMPTION_BYTES)
        else {
            return false;
        };
        context::normalized_token(haystack, span.clone()).is_some_and(|host| {
            resolver.has_exact_nominal_surface(&host)
                && context::normalized_token(haystack, span.end..whole.end).is_some_and(|suffix| {
                    self.particle_verifier
                        .verify_exact(&host, &suffix)
                        .is_some()
                        || host
                            .chars()
                            .next_back()
                            .is_some_and(|last| verify_copula_surface_after_nominal(last, &suffix))
                })
        })
    }
}

fn has_alternative_frame_for_determiner(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> bool {
    let span = &candidate.consumed;
    *span == candidate.verified.core
        && haystack.get(span.clone()).is_some_and(|token| {
            token.ends_with("든".as_bytes()) || token.ends_with("든".as_bytes())
        })
        && !branch.origins.is_empty()
        && branch.origins.iter().all(|origin| {
            atom.analyses
                .get(usize::from(origin.analysis_index))
                .is_some_and(|analysis| analysis.coarse_pos == kfind_morph::CoarsePos::Determiner)
        })
        && is_boundary_before(haystack, span.start)
        && is_boundary_after(haystack, span.end)
        && context::previous_word(haystack, span.start)
            .is_some_and(|previous| resolver.has_object_marked_nominal(&previous))
        && context::next_word(haystack, span.end).is_some_and(|next| {
            resolver.predicate_choice_stem(&next).is_some_and(|stem| {
                !resolver.has_complete_nominal_surface(stem)
                    && !resolver.has_independent_nominal_head(&next)
            })
        })
        && context::normalized_token(haystack, span.clone())
            .is_some_and(|word| resolver.predicate_choice_stem(&word).is_some())
}

fn has_object_marked_adverbial_connective(
    haystack: &[u8],
    span: &std::ops::Range<usize>,
    resolver: &ConstraintResolver,
) -> bool {
    use kfind_morph::{PredicatePos, PredicatePosSet};
    let whole = surrounding_token_span(haystack, span.clone());
    if span.start <= whole.start || span.end != whole.end {
        return false;
    }
    let verbs = PredicatePosSet::one(PredicatePos::Verb);
    context::normalized_token(haystack, whole.start..span.start)
        .is_some_and(|prefix| resolver.has_exact_adverb_surface(&prefix))
        && context::previous_word(haystack, whole.start)
            .is_some_and(|previous| resolver.has_object_marked_nominal(&previous))
        && context::normalized_token(haystack, span.clone()).is_some_and(|surface| {
            resolver.has_exact_predicate_connective_path(&surface, verbs)
                || surface
                    .strip_suffix('고')
                    .is_some_and(|stem| resolver.has_exact_action_predicate_surface(stem))
        })
        && context::next_word_on_line(haystack, whole.end).is_some_and(|(_, next)| {
            resolver.has_exact_predicate_ending_path(&next, PredicatePos::Verb)
                || resolver.has_predicate_adnominal_surface(&next)
        })
}

fn rejects_background_conjunction(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    resolver: &ConstraintResolver,
) -> bool {
    let consumed = &candidate.consumed;
    haystack.get(consumed.end) == Some(&b',')
        && haystack[..consumed.start]
            .iter()
            .rev()
            .copied()
            .find(|byte| !matches!(byte, b' ' | b'\t'))
            .is_none_or(|byte| matches!(byte, b'.' | b'!' | b'?' | b'\n' | b'\r'))
        && std::str::from_utf8(&haystack[consumed.clone()]).is_ok_and(|token| {
            resolver.has_exact_conjunctive_adverb(&token.nfc().collect::<String>())
        })
}

fn decide_request_dalla(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
) -> Option<bool> {
    use kfind_morph::CoarsePos;

    let start = candidate.verified.core.start;
    let tail = haystack.get(start..)?;
    if !(tail.starts_with("달라".as_bytes()) || tail.starts_with("달라".as_bytes())) {
        return None;
    }
    let (first, rest) = branch.origins.split_first()?;
    let analysis = atom.analyses.get(usize::from(first.analysis_index))?;
    let is_request = match (analysis.lemma.as_ref(), analysis.coarse_pos) {
        ("달다", CoarsePos::Verb) => true,
        ("다르다", CoarsePos::Adjective) => false,
        _ => return None,
    };
    if rest.iter().any(|origin| {
        atom.analyses
            .get(usize::from(origin.analysis_index))
            .is_none_or(|other| {
                other.lemma != analysis.lemma || other.coarse_pos != analysis.coarse_pos
            })
    }) {
        return None;
    }

    let span = surrounding_token_span(haystack, candidate.verified.core.clone());
    let token = context::normalized_token(haystack, start..span.end)?;
    let request_quote = || {
        token.strip_prefix('달').is_some_and(|ending| {
            verifies_directive("달", ending, |rule| rule == "ending.directive-quotative")
        })
    };
    if span.start < start {
        return ((token == "달라" || request_quote())
            && (!is_request || candidate.consumed.end == span.end)
            && context::normalized_token(haystack, span.start..start)
                .is_some_and(|host| resolver.has_request_auxiliary_host(&host)))
        .then_some(is_request);
    }
    if token != "달라" {
        return (!is_request && request_quote()).then_some(false);
    }
    let next = context::next_word(haystack, span.end);
    if next
        .as_deref()
        .is_some_and(|word| resolver.has_boi_predicate(word))
    {
        return is_request.then_some(false);
    }
    if !is_request {
        let mut before = start;
        let context_start =
            start.saturating_sub(crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
        while before > context_start {
            let (word_start, word) = context::previous_word_with_start(haystack, before)?;
            if word_start < context_start {
                break;
            }
            if resolver.has_object_marked_nominal(&word) {
                return Some(false);
            }
            if !resolver.has_exact_adverb_surface(&word) {
                break;
            }
            before = word_start;
        }
        return None;
    }
    if candidate.consumed == span
        && matches!(candidate.suffix_rules.as_slice(), [rule] if rule.as_str() == "ending.directive-ra")
        && next
            .as_deref()
            .and_then(|word| word.strip_prefix('하'))
            .is_some_and(|ending| {
                verifies_directive("하", ending, |rule| {
                    matches!(rule, "ending.directive-ra" | "ending.directive-quotative")
                })
            })
    {
        return Some(true);
    }
    None
}

fn verifies_directive(stem: &str, ending: &str, accepts_rule: impl FnOnce(&str) -> bool) -> bool {
    use kfind_morph::{ContinuationState, PredicatePos};

    verify_predicate_continuation(ContinuationState::Eu, PredicatePos::Verb, stem, ending)
        .is_some_and(|matched| {
            matched.consumed_bytes == ending.len()
                && matches!(matched.rule_path.as_slice(), [rule] if accepts_rule(rule.as_str()))
        })
}

fn has_directive_ram_ending(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
) -> bool {
    let is_directive_ram = |rule: &str| rule == "ending.directive-ram";
    if candidate
        .suffix_rules
        .last()
        .is_some_and(|rule| is_directive_ram(rule.as_str()))
    {
        return true;
    }
    let suffix = candidate.anchor.end..candidate.consumed.end;
    if !matches!(
        branch.consumption,
        CandidateConsumption::StructuralPredicateEnding { pos, .. } if pos.is_action()
    ) || !haystack
        .get(suffix.clone())
        .is_some_and(|bytes| bytes.ends_with("람".as_bytes()) || bytes.ends_with("람".as_bytes()))
    {
        return false;
    }
    let (Some(stem), Some(suffix)) = (
        context::normalized_token(haystack, candidate.anchor.clone()),
        context::normalized_token(haystack, suffix),
    ) else {
        return false;
    };
    verifies_directive(&stem, &suffix, is_directive_ram)
}

fn has_dependent_quotative_frame(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    resolver: &ConstraintResolver,
) -> bool {
    let core = &candidate.verified.core;
    matches!(candidate.suffix_rules.as_slice(), [rule] if rule.as_str() == "particle.topic.iran-ran")
        && is_boundary_before(haystack, core.start)
        && is_boundary_after(haystack, candidate.consumed.end)
        && context::normalized_token(haystack, core.clone()).is_some_and(|nominal| {
            context::previous_word(haystack, core.start)
                .is_some_and(|previous| resolver.has_adnominal_dependent_noun(&previous, &nominal))
        })
        && has_quotative_adnominal_head(haystack, candidate.consumed.end, resolver)
}
