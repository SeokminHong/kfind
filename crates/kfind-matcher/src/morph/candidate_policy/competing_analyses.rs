use std::ops::Range;

use kfind_morph::{
    CoarsePos, ConstraintResolver, DEFAULT_LATTICE_NODE_LIMIT, ParticleVerifier, PredicatePos,
};
use kfind_query::{AtomPlan, CandidateConsumption, CandidateProgram};
use unicode_general_category::{GeneralCategory, get_general_category};

use crate::boundary::{
    bounded_surrounding_token_span, is_boundary_after, is_boundary_before, next_character_with_end,
    previous_character,
};

use super::super::{ADNOMINAL_RULE_IDS, ExecutedCandidate, MAX_CONSUMPTION_BYTES, context};

mod modifier;
mod nominal;

#[derive(Debug, PartialEq, Eq)]
enum LocalConstraint {
    CopulaAttachment,
    TerminalEndingBoundary,
    AdnominalParticleAttachment,
    AdnominalClauseAttachment,
    MissingNegativeConnective,
    NegativeHostPartOfSpeech,
    DerivationalSuffixBoundary,
    AttachedResultStatePartOfSpeech,
    BoundCaseParticleBoundary,
    AfterClosedPredicate,
    DeclaredCompoundPredicatePos,
    UnlicensedFusedConnective,
    NominalPrefixRole,
    NominalSuffixRole,
    AnnotatedNominalSegmentation,
    BoundPredicateSuffix,
    NominalInsideNegativeConnective,
    NominalWithoutSpeculativeAuxiliaryHost,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum CompetitionAssessment {
    Supported {
        head: Range<usize>,
    },
    Ambiguous {
        head: Range<usize>,
        rival: Range<usize>,
    },
    Unresolved,
    Violated(CompetitionViolation),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct CompetitionViolation {
    constraint: LocalConstraint,
    analysis: Range<usize>,
    evidence: Range<usize>,
}

impl CompetitionViolation {
    pub(super) fn is_negative_host_pos_violation(&self) -> bool {
        self.constraint == LocalConstraint::NegativeHostPartOfSpeech
    }

    pub(super) fn has_possible_daga_host(&self, haystack: &[u8]) -> bool {
        self.has_possible_host(haystack, |word| {
            word.strip_suffix("다가")
                .or_else(|| word.strip_suffix('다'))
                .is_some_and(|stem| !stem.is_empty())
        })
    }

    pub(super) fn has_possible_go_host(&self, haystack: &[u8]) -> bool {
        // The marker may be followed by a particle; presence only prevents a rejection.
        self.has_possible_host(haystack, |word| {
            word.chars().skip(1).any(|ch| matches!(ch, '고' | '구'))
        })
    }

    fn has_possible_host(&self, haystack: &[u8], is_possible: impl Fn(&str) -> bool) -> bool {
        context::normalized_token(haystack, self.evidence.clone()).is_none_or(|prefix| {
            prefix
                .split(|ch: char| !crate::boundary::is_token_character(ch))
                .any(is_possible)
        })
    }
}

pub(super) fn copula_attachment_violation(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
) -> Option<CompetitionViolation> {
    if matches!(
        branch.consumption,
        CandidateConsumption::PredicateContinuation {
            pos: PredicatePos::Copula,
            ..
        } | CandidateConsumption::StructuralPredicateEnding {
            pos: PredicatePos::Copula,
            ..
        }
    ) && let Some(evidence) =
        copula_attachment_boundary(haystack, candidate.anchor.start, candidate.consumed.end)
    {
        return Some(CompetitionViolation {
            constraint: LocalConstraint::CopulaAttachment,
            analysis: candidate.consumed.clone(),
            evidence,
        });
    }
    None
}

pub(super) fn ending_boundary_violation(
    haystack: &[u8],
    candidate: &mut ExecutedCandidate,
    branch: &CandidateProgram,
    particles: &ParticleVerifier,
) -> Option<CompetitionViolation> {
    let end = candidate.consumed.end;
    if is_boundary_after(haystack, end) {
        return None;
    }

    let (next_end, _) = next_character_with_end(haystack, end)?;
    let generated = branch
        .origins
        .iter()
        .filter_map(|origin| origin.rule_path.last());
    let executed = candidate.suffix_rules.last();
    let is_adnominal = |rule: &kfind_morph::RuleId| ADNOMINAL_RULE_IDS.contains(&rule.as_str());
    let adnominal_tail =
        if executed.map_or_else(|| generated.clone().any(is_adnominal), is_adnominal) {
            adnominal_particle_tail(haystack, &candidate.consumed, particles)
        } else {
            None
        };
    let rejects = |rule: &kfind_morph::RuleId| match rule.as_str() {
        "ending.prospective-final"
        | "ending.humble-wa"
        | "ending.archaic-honorific-sa"
        | "ending.interrogative-na"
        | "ending.connective-na" => Some((LocalConstraint::TerminalEndingBoundary, next_end)),
        _ if is_adnominal(rule) => {
            adnominal_tail.map(|end| (LocalConstraint::AdnominalParticleAttachment, end))
        }
        _ => None,
    };
    let (constraint, evidence_end) = if let Some(rule) = executed {
        rejects(rule)?
    } else {
        let first = generated.filter_map(rejects).next()?;
        if branch
            .origins
            .iter()
            .all(|origin| origin.rule_path.last().and_then(rejects).is_some())
        {
            first
        } else {
            candidate
                .verified
                .origins
                .retain(|origin| origin.rule_path.last().and_then(rejects).is_none());
            return None;
        }
    };
    Some(CompetitionViolation {
        constraint,
        analysis: candidate.consumed.clone(),
        evidence: end..evidence_end,
    })
}

fn adnominal_particle_tail(
    haystack: &[u8],
    consumed: &Range<usize>,
    particles: &ParticleVerifier,
) -> Option<usize> {
    let token =
        bounded_surrounding_token_span(haystack, consumed.clone(), MAX_CONSUMPTION_BYTES).ok()?;
    if consumed.end >= token.end {
        return None;
    }
    let host = context::normalized_token(haystack, consumed.clone())?;
    let suffix = context::normalized_token(haystack, consumed.end..token.end)?;
    particles.verify_exact(&host, &suffix)?;
    Some(token.end)
}

pub(super) struct NegativeHostRequirement<'a> {
    pub resolver: &'a ConstraintResolver,
    pub particles: &'a ParticleVerifier,
    pub pos: CoarsePos,
}

pub(super) fn negative_connective_violation(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    host_requirement: Option<NegativeHostRequirement<'_>>,
) -> Option<CompetitionViolation> {
    let start = candidate.consumed.start;
    let evidence = negative_context(haystack, start)?;
    let prefix = context::normalized_token(haystack, evidence.clone())?;
    if !contains_negative_marker(&prefix) {
        return prefix
            .chars()
            .any(crate::boundary::is_token_character)
            .then(|| CompetitionViolation {
                constraint: LocalConstraint::MissingNegativeConnective,
                analysis: candidate.consumed.clone(),
                evidence,
            });
    }
    let requirement = host_requirement?;
    if start != candidate.verified.token.start {
        return None;
    }
    let (host_start, host) = context::previous_word_on_line(haystack, start)?;
    let earlier = context::normalized_token(haystack, evidence.start..host_start)?;
    if earlier
        .split(|ch: char| !crate::boundary::is_token_character(ch))
        .any(|word| kfind_morph::has_possible_negative_connective_tail(word, requirement.particles))
        || requirement.resolver.separate_negative_host_pos(
            &host,
            requirement.particles,
            DEFAULT_LATTICE_NODE_LIMIT,
        )? == requirement.pos
    {
        return None;
    }
    Some(CompetitionViolation {
        constraint: LocalConstraint::NegativeHostPartOfSpeech,
        analysis: candidate.consumed.clone(),
        evidence,
    })
}

fn negative_context(haystack: &[u8], start: usize) -> Option<Range<usize>> {
    if !previous_character(haystack, start).is_some_and(char::is_whitespace) {
        return None;
    }
    let limit = start.saturating_sub(crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes);
    let line_start = haystack
        .get(limit..start)?
        .iter()
        .rposition(|byte| matches!(byte, b'\r' | b'\n'))
        .map(|offset| limit + offset + 1)
        .or_else(|| (limit == 0).then_some(0))?;
    let line_prefix = std::str::from_utf8(haystack.get(line_start..start)?).ok()?;
    let sentence_start = line_prefix
        .rsplit_once(context::ends_adjacent_token_context)
        .filter(|(before, after)| {
            before.ends_with(
                |character| matches!(character, '\u{ac00}'..='\u{d7a3}' | '\u{1161}'..='\u{11ff}'),
            ) && after.starts_with(char::is_whitespace)
                && !after.contains([
                    ')', ']', '}', '）', '］', '｝', '〉', '》', '」', '』', '”', '’', '"', '\'',
                ])
        })
        .map_or(line_start, |(_, after)| start - after.len());
    Some(sentence_start..start)
}

fn contains_negative_marker(prefix: &str) -> bool {
    let mut previous = ' ';
    let mut space_before_previous = true;
    for character in prefix.chars() {
        let starts_after_space = previous.is_whitespace();
        if kfind_morph::is_negative_connective_marker(character)
            && !starts_after_space
            && !opens_group(previous)
            && !(space_before_previous && matches!(previous, '\'' | '"'))
        {
            return true;
        }
        space_before_previous = starts_after_space;
        previous = character;
    }
    false
}

pub(super) fn assess(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    atom: &AtomPlan,
    resolver: &ConstraintResolver,
    particles: &ParticleVerifier,
) -> CompetitionAssessment {
    let end = candidate.consumed.end;
    let ends_token = is_boundary_after(haystack, end);
    let has_separate_ending = candidate.verified.core.end < end;
    let core = &candidate.verified.core;
    if !ends_token
        && core.start == candidate.consumed.start
        && !is_boundary_before(haystack, core.start)
        && let Some(violation) =
            internal_connective_derivation_violation(haystack, candidate, branch, resolver)
    {
        return CompetitionAssessment::Violated(violation);
    }
    if !ends_token
        && candidate.consumed.start == candidate.verified.core.start
        && is_boundary_before(haystack, candidate.consumed.start)
        && let CandidateConsumption::PredicateContinuation {
            source_positions, ..
        } = branch.consumption
    {
        let requires_word_boundary = |rule: &kfind_morph::RuleId| {
            matches!(
                rule.as_str(),
                "ending.connective-ji"
                    | "ending.connective-go"
                    | "ending.conditional"
                    | "ending.nominalizer-gi"
            )
        };
        if candidate.uses_ending(branch, requires_word_boundary)
            && let Ok(token) = bounded_surrounding_token_span(
                haystack,
                candidate.consumed.clone(),
                MAX_CONSUMPTION_BYTES,
            )
            && let [Some(core), Some(inflection), Some(word)] = [
                candidate.verified.core.clone(),
                candidate.consumed.clone(),
                token.clone(),
            ]
            .map(|span| context::normalized_token(haystack, span))
            && resolver.has_derivational_ha_after_connective(
                &word,
                core.len(),
                inflection.len(),
                source_positions,
            )
        {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::DerivationalSuffixBoundary,
                analysis: candidate.consumed.clone(),
                evidence: end..token.end,
            });
        }
    }
    if let CandidateConsumption::PredicateContinuation {
        source_positions, ..
    }
    | CandidateConsumption::StructuralPredicateEnding {
        source_positions, ..
    } = branch.consumption
        && candidate.consumed.start == candidate.verified.core.start
        && !is_boundary_before(haystack, candidate.verified.core.start)
        && (has_separate_ending && ends_token || is_independent_doeda(branch, atom))
        && let Ok(token) = bounded_surrounding_token_span(
            haystack,
            candidate.consumed.clone(),
            MAX_CONSUMPTION_BYTES,
        )
        && let Some(prefix) =
            context::normalized_token(haystack, token.start..candidate.verified.core.start)
        && let Some(stem) =
            context::normalized_token(haystack, token.start..candidate.verified.core.end)
        && let Some(word) = context::normalized_token(haystack, token.clone())
    {
        let core = prefix.len()..stem.len();
        if has_separate_ending
            && ends_token
            && resolver.predicate_follows_present_declarative(&word, core.clone(), source_positions)
        {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::AfterClosedPredicate,
                analysis: candidate.consumed.clone(),
                evidence: token,
            });
        }
        if ends_token
            && resolver.predicate_starts_inside_case_particle(
                &word,
                core.clone(),
                source_positions,
                particles,
            )
        {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::BoundCaseParticleBoundary,
                analysis: candidate.consumed.clone(),
                evidence: token,
            });
        }
        if is_independent_doeda(branch, atom)
            && resolver.has_conflicting_doeda_suffix(&word, core.clone())
        {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::BoundPredicateSuffix,
                analysis: candidate.verified.core.clone(),
                evidence: token,
            });
        }
        if has_separate_ending
            && ends_token
            && source_positions == kfind_morph::PredicatePosSet::one(PredicatePos::Adjective)
            && !branch.origins.is_empty()
            && branch.origins.iter().all(|origin| {
                atom.analyses[usize::from(origin.analysis_index)]
                    .lemma
                    .as_ref()
                    == "있다"
            })
            && resolver.attached_result_state_conflicts_with_adjective(&word, core.clone())
        {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::AttachedResultStatePartOfSpeech,
                analysis: candidate.consumed.clone(),
                evidence: token,
            });
        }
        if has_separate_ending
            && ends_token
            && resolver.conflicts_with_declared_nominal_predicate_tail(
                &word,
                core.clone(),
                source_positions,
                DEFAULT_LATTICE_NODE_LIMIT,
            )
        {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::DeclaredCompoundPredicatePos,
                analysis: candidate.consumed.clone(),
                evidence: token.start..candidate.verified.core.end,
            });
        }
        if has_separate_ending
            && ends_token
            && resolver.predicate_crosses_unfusible_connective(
                &word,
                core,
                source_positions,
                DEFAULT_LATTICE_NODE_LIMIT,
            )
        {
            return CompetitionAssessment::Violated(CompetitionViolation {
                constraint: LocalConstraint::UnlicensedFusedConnective,
                analysis: candidate.consumed.clone(),
                evidence: token,
            });
        }
    }
    nominal::assess_nominal_annotation(haystack, candidate, branch, resolver)
        .or_else(|| {
            nominal::assess_negative_connective(haystack, candidate, branch, resolver, particles)
        })
        .or_else(|| {
            nominal::assess_speculative_auxiliary_host(haystack, candidate, branch, resolver)
        })
        .or_else(|| nominal::assess_bound_affix(haystack, candidate, branch, resolver))
        .or_else(|| {
            modifier::directive_after_stranded_adnominal(haystack, candidate, branch, resolver)
                .map(CompetitionAssessment::Violated)
        })
        .unwrap_or_else(|| modifier::observe_nominal_head(haystack, candidate, branch, resolver))
}

fn internal_connective_derivation_violation(
    haystack: &[u8],
    candidate: &ExecutedCandidate,
    branch: &CandidateProgram,
    resolver: &ConstraintResolver,
) -> Option<CompetitionViolation> {
    let (CandidateConsumption::PredicateContinuation {
        source_positions, ..
    }
    | CandidateConsumption::StructuralPredicateEnding {
        source_positions, ..
    }) = branch.consumption
    else {
        return None;
    };
    let core = &candidate.verified.core;
    if !candidate.uses_ending(branch, |rule| rule.as_str() == "ending.connective-doe") {
        return None;
    }
    let token =
        bounded_surrounding_token_span(haystack, candidate.consumed.clone(), MAX_CONSUMPTION_BYTES)
            .ok()?;
    let [prefix, stem, consumed, word] = [
        token.start..core.start,
        token.start..core.end,
        token.start..candidate.consumed.end,
        token.clone(),
    ]
    .map(|span| context::normalized_token(haystack, span));
    let core = prefix?.len()..stem?.len();
    let end = consumed?.len();
    let word = word?;
    resolver
        .connective_splits_doeda_suffix(&word, core, end, source_positions)
        .then(|| CompetitionViolation {
            constraint: LocalConstraint::DerivationalSuffixBoundary,
            analysis: candidate.consumed.clone(),
            evidence: token,
        })
}

fn opens_group(character: char) -> bool {
    matches!(
        get_general_category(character),
        GeneralCategory::OpenPunctuation | GeneralCategory::InitialPunctuation
    )
}

fn copula_attachment_boundary(haystack: &[u8], start: usize, end: usize) -> Option<Range<usize>> {
    if start == 0 {
        return Some(0..0);
    }
    let previous = previous_character(haystack, start)?;
    let previous_start = start - previous.len_utf8();
    (previous.is_whitespace()
        || opens_group(previous)
        || (matches!(previous, '\'' | '"')
            && (previous_start == 0
                || (previous_start <= crate::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes
                    && previous_character(haystack, previous_start)
                        .is_some_and(char::is_whitespace)
                    && next_character_with_end(haystack, end)
                        .is_some_and(|(_, next)| next == previous)
                    && !haystack[..previous_start]
                        .iter()
                        .any(|&byte| char::from(byte) == previous)))))
    .then_some(previous_start..start)
}

fn is_independent_doeda(branch: &CandidateProgram, atom: &AtomPlan) -> bool {
    !branch.origins.is_empty()
        && branch.origins.iter().all(|origin| {
            atom.analyses[usize::from(origin.analysis_index)]
                .lemma
                .as_ref()
                == "되다"
        })
}

#[cfg(test)]
mod tests {
    use kfind_morph::{ParticleVerifier, RuleId};
    use kfind_query::{BoundaryProof, CandidateDecision, CoreMapping, Origin, VerifiedSpan};

    use super::{
        CandidateConsumption, CandidateProgram, CompetitionViolation, ExecutedCandidate,
        LocalConstraint, copula_attachment_boundary, ending_boundary_violation,
    };

    #[test]
    fn terminal_boundary_checks_only_the_consumed_analysis() {
        let particles = ParticleVerifier::default();
        let mut branch = CandidateProgram {
            anchor: Box::from("하".as_bytes()),
            core_mapping: CoreMapping::WholeAnchor,
            consumption: CandidateConsumption::Anchor,
            origins: vec![Origin {
                analysis_index: 0,
                rule_path: vec![RuleId::from("ending.connective-na")],
            }],
            decision: CandidateDecision::Boundary(BoundaryProof {
                require_left: true,
                require_right: false,
                one_scalar_anchor: true,
            }),
        };
        let mut candidate = ExecutedCandidate {
            anchor: 0..3,
            consumed: 0..6,
            suffix_rules: vec![RuleId::from("ending.interrogative-na")],
            verified: VerifiedSpan {
                core: 0..3,
                token: 0..6,
                origins: Vec::new(),
            },
        };
        let expected = Some(CompetitionViolation {
            constraint: LocalConstraint::TerminalEndingBoundary,
            analysis: 0..6,
            evidence: 6..9,
        });
        assert_eq!(
            ending_boundary_violation("하나요?".as_bytes(), &mut candidate, &branch, &particles),
            expected
        );
        assert!(
            ending_boundary_violation("하나?".as_bytes(), &mut candidate, &branch, &particles)
                .is_none()
        );

        candidate.consumed.end = 9;
        assert!(
            ending_boundary_violation("하나요?".as_bytes(), &mut candidate, &branch, &particles)
                .is_none()
        );

        candidate.consumed.end = 6;
        candidate.suffix_rules.clear();
        assert_eq!(
            ending_boundary_violation("하나만".as_bytes(), &mut candidate, &branch, &particles),
            expected
        );
        branch.origins.push(Origin {
            analysis_index: 1,
            rule_path: Vec::new(),
        });
        candidate.verified.origins.clone_from(&branch.origins);
        assert!(
            ending_boundary_violation("하나만".as_bytes(), &mut candidate, &branch, &particles)
                .is_none()
        );
        assert_eq!(candidate.verified.origins, branch.origins[1..]);

        branch.origins[1]
            .rule_path
            .push(RuleId::from("ending.future-adnominal"));
        let check =
            ending_boundary_violation("하나만".as_bytes(), &mut candidate, &branch, &particles);
        assert_eq!(check, expected);
    }

    #[test]
    fn prospective_final_checks_executed_and_generated_endings() {
        let particles = ParticleVerifier::default();
        for (token, stem, ending) in [
            ("오리구이", "오", "오리"),
            ("살리라고", "살", "살리라"),
            ("먹으리라면", "먹", "먹으리라"),
        ] {
            let rule = RuleId::from("ending.prospective-final");
            let mut branch = CandidateProgram {
                anchor: Box::from(ending.as_bytes()),
                core_mapping: CoreMapping::WholeAnchor,
                consumption: CandidateConsumption::Anchor,
                origins: vec![Origin {
                    analysis_index: 0,
                    rule_path: vec![rule.clone()],
                }],
                decision: CandidateDecision::Boundary(BoundaryProof {
                    require_left: true,
                    require_right: false,
                    one_scalar_anchor: false,
                }),
            };
            let mut candidate = ExecutedCandidate {
                anchor: 0..ending.len(),
                consumed: 0..ending.len(),
                suffix_rules: vec![rule],
                verified: VerifiedSpan {
                    core: 0..stem.len(),
                    token: 0..ending.len(),
                    origins: Vec::new(),
                },
            };
            let expected = Some(CompetitionViolation {
                constraint: LocalConstraint::TerminalEndingBoundary,
                analysis: 0..ending.len(),
                evidence: ending.len()
                    ..ending.len() + token[ending.len()..].chars().next().unwrap().len_utf8(),
            });
            assert_eq!(
                ending_boundary_violation(token.as_bytes(), &mut candidate, &branch, &particles),
                expected
            );

            candidate.suffix_rules.clear();
            assert_eq!(
                ending_boundary_violation(token.as_bytes(), &mut candidate, &branch, &particles),
                expected
            );
            assert!(
                ending_boundary_violation(ending.as_bytes(), &mut candidate, &branch, &particles)
                    .is_none()
            );

            branch.origins.push(Origin {
                analysis_index: 1,
                rule_path: vec![RuleId::from("ending.prospective-quotative")],
            });
            candidate.verified.origins.clone_from(&branch.origins);
            assert!(
                ending_boundary_violation(token.as_bytes(), &mut candidate, &branch, &particles)
                    .is_none()
            );
            assert_eq!(candidate.verified.origins, branch.origins[1..]);
        }
    }

    #[test]
    fn copula_attachment_requires_a_validated_left_boundary() {
        for (prefix, evidence) in [
            ("", Some(0..0)),
            ("학생 ", Some(6..7)),
            ("그는 ‘", Some(7..10)),
            ("\"", Some(0..1)),
            ("그는 \"", Some(7..8)),
            ("학생", None),
            ("‘학생’", None),
            ("\"학생\"", None),
            ("\"학생 \"", None),
        ] {
            let text = format!("{prefix}이건\"");
            assert_eq!(
                copula_attachment_boundary(
                    text.as_bytes(),
                    prefix.len(),
                    prefix.len() + "이건".len()
                ),
                evidence,
                "{text}"
            );
        }
        assert_eq!(copula_attachment_boundary(&[0xff, b'a'], 1, 2), None);
    }
}
