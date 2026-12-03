use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use crate::lexer::parse_literal_query;
use crate::lexicons::{data_fine_pos, predicate_from_derivation};
use crate::plan::ATTESTED_SAISIOT_COMPONENT_RULE;
use crate::{
    Analysis, AnalysisSource, AtomPlan, CandidateConsumption, CandidateLeftContext,
    CandidateProgram, CompileError, CompileErrorKind, CompileOptions, CoreMapping, ExpandMode,
    LexiconQueryAnalyzer, Morphology, Origin, QueryAtom, QueryComposition, QueryDiagnostic,
    QueryPlan, parse_query,
};
use kfind_data::{
    DICTIONARY_ADVERBIAL_I_RULE_ID, DICTIONARY_CONJUGATION_RULE_ID,
    DICTIONARY_RELATED_ADVERB_RULE_ID, DICTIONARY_RELATED_NOMINAL_RULE_ID,
    DICTIONARY_VOICE_DERIVATION_RULE_ID, DerivationRule,
};
use kfind_morph::{
    CoarsePos, ComponentCapability, FinePos, ParticleAllomorph, PredicatePosSet, RuleId,
    generate_predicate_branches, generate_predicate_fallback_stems,
};

mod normalization;

use normalization::{DraftBranch, DraftDecision, normalize_and_merge, normalize_atom};

const PROGRAM_OVERHEAD_BYTES: usize = 64;
const NIKL_ENDING_CATALOG: &str = include_str!("../../../../data/rules/nikl-modern-endings.tsv");
const ADVERB_TOPIC_CONTRACTION_HOSTS: &str =
    include_str!("../../../../data/rules/adverb-topic-contraction-hosts.txt");
const CONNECTIVE_JI_RULE_ID: &str = "ending.connective-ji";
include!("../../../../data/rules/stdict-saisiot-nominal-components.rs");
const INTERNAL_PROVENANCE_IDS: &[&str] = &[
    ATTESTED_SAISIOT_COMPONENT_RULE,
    "contraction.eu-drop",
    "contraction.h-irregular",
    "contraction.identical-vowel",
    "contraction.adverb-topic-neun",
    "structural.adverb-copula-nieun",
    DICTIONARY_ADVERBIAL_I_RULE_ID,
    DICTIONARY_CONJUGATION_RULE_ID,
    DICTIONARY_VOICE_DERIVATION_RULE_ID,
    DICTIONARY_RELATED_ADVERB_RULE_ID,
    "structural.ending-path",
    "structural.fused-copula-ending",
];
const PREDICATE_CONSUMPTION_RULE_IDS: &[&str] = &[
    "ending.copula-common-final",
    "ending.copula-common-connective",
    "ending.copula-enumerative-yo",
    "ending.copula-ya",
    "ending.copula-polite",
    "ending.copula-reporting-final",
    "ending.copula-reporting-connective",
    "ending.copula-ro-final",
    "ending.copula-ro-connective",
    "ending.copula-ra-final",
    "ending.copula-ra-connective",
    "ending.copula-quotative-go",
    "ending.copula-quotative-adnominal",
    "ending.interrogative-nga",
    "ending.interrogative-nji",
    "ending.archaic-interrogative-nyo",
    "ending.rya",
    "ending.concessive-ryamaneun",
    "ending.ryeotda",
    "ending.geotda",
    "ending.aoeo-seo",
    "ending.aoeo-seo-copula",
    "ending.aoeo-seoya",
    "ending.connective-goseo",
    "particle.additive",
    "ending.connective-do",
    "ending.connective-ya",
    "ending.polite-yo",
    "ending.final-ne",
    "ending.imperative-ra",
    "ending.polite-declarative",
    "ending.formal-interrogative",
    "ending.retrospective-interrogative",
    "ending.retrospective-declarative",
    "ending.formal-boast-ne",
    "ending.formal-declarative-neunda",
    "ending.formal-retrospective-dinda",
    "ending.formal-confirmation-jiyo",
    "ending.earnest-request-sisa",
    "ending.hao-final",
    "ending.hao-final-u",
    "ending.hao-final-so",
    "ending.hao-final-soda",
    "ending.hao-final-soida",
    "ending.entreaty-soseo",
    "ending.hao-respectful-connective",
    "ending.hao-respectful-final",
    "ending.copula-ge",
    "ending.final-ge",
    "ending.adverbial-ge",
    "ending.connective-eudoe",
    "ending.conditional",
    "ending.connective-jiman",
    "ending.connective-geona",
    "ending.connective-jamaja",
    "ending.connective-neunde",
    "ending.quotative-go",
    "ending.quotative-adnominal",
    "ending.quotative-retrospective",
    "ending.quotative-ni",
    "ending.quotative-myeo",
    "ending.quotative-myeonseo",
    "ending.quotative-neunde",
    "ending.quotative-ji",
    "ending.final-da",
    "ending.declarative",
    "ending.connective-go",
    "ending.honorific",
    "ending.archaic-honorific-sa",
    "ending.archaic-noni",
    "ending.polite-imperative",
    "ending.past",
    "ending.future",
    "ending.nominalizer",
    "ending.nominalizer-gi",
    "particle.object",
    "ending.past-adnominal",
    "ending.future-adnominal",
    "ending.coordinate-myeo",
    "ending.simultaneous-myeonseo",
    "ending.intentive-adnominal",
    "ending.intentive-ryeogo",
    "ending.rhetorical-ryeogo",
    "ending.purpose-reo",
    "ending.connective-na",
    "ending.interrogative-na",
    "ending.imperative-sio",
    "ending.formal-directive-siap",
    "ending.directive-ra",
    "ending.directive-quotative",
    "ending.present-adnominal",
];
const NOMINAL_CONSUMPTION_RULE_IDS: &[&str] = &[
    "particle.plural",
    "particle.source.egeseo",
    "particle.source.hanteseo",
    "particle.direction",
    "particle.capacity.roseo",
    "particle.instrument.rosseo",
    "particle.dative",
    "particle.source",
    "particle.locative",
    "particle.genitive",
    "particle.subject",
    "particle.object",
    "particle.comitative",
    "particle.vocative",
    "particle.connector-myeon",
    "particle.topic",
    "particle.additive",
    "particle.only",
    "particle.limit.ggaji",
    "particle.from",
    "particle.even.jocha",
    "particle.even.majeo",
];
const NON_REPLACING_NOMINAL_OVERRIDE_RULE_IDS: &[&str] = &["particle.genitive"];

pub fn compile_query(
    source: &str,
    options: &CompileOptions,
    analyzer: &LexiconQueryAnalyzer,
) -> Result<QueryPlan, CompileError> {
    let ast = parse_query(source, options)
        .map_err(|error| CompileError::new(None, CompileErrorKind::Query(error)))?;
    compile_ast(source, ast, options, analyzer)
}

/// Compiles one physical substring without query syntax or normalization.
pub fn compile_literal_query(
    source: &str,
    analyzer: &LexiconQueryAnalyzer,
) -> Result<QueryPlan, CompileError> {
    let options = CompileOptions {
        expand: ExpandMode::Literal,
        boundary: crate::BoundaryPolicy::Any,
        global_pos: Some(kfind_morph::CoarsePos::Literal),
        normalization: crate::NormalizationMode::None,
        ..CompileOptions::default()
    };
    let ast = parse_literal_query(source, &options)
        .map_err(|error| CompileError::new(None, CompileErrorKind::Query(error)))?;
    compile_ast(source, ast, &options, analyzer)
}

fn compile_ast(
    source: &str,
    ast: crate::QueryAst,
    options: &CompileOptions,
    analyzer: &LexiconQueryAnalyzer,
) -> Result<QueryPlan, CompileError> {
    let rule_depth = usize::from(analyzer.lexicons().rules().max_continuation_depth);
    if rule_depth > options.limits.max_continuation_depth {
        return Err(CompileError::new(
            None,
            CompileErrorKind::ContinuationDepthExceeded {
                actual: rule_depth,
                limit: options.limits.max_continuation_depth,
            },
        ));
    }

    let particle_rules = analyzer.particle_rules();
    let known_rule_ids = particle_rules.known.as_ref();
    let allowed_predicate_rules = Arc::clone(&particle_rules.predicate);
    let allowed_particle_rules = Arc::clone(&particle_rules.particle);
    let particle_allomorphs = Arc::clone(&particle_rules.allomorphs);
    let particle_transitions = Arc::clone(&particle_rules.transitions);
    let allowed_auxiliary_particle_rules = Arc::clone(&particle_rules.auxiliary);
    let allowed_adverb_initial_particle_rules = Arc::clone(&particle_rules.adverb_initial);
    let allowed_predicate_ending_initial_particle_rules =
        Arc::clone(&particle_rules.predicate_ending_initial);
    let mut diagnostics = Vec::new();
    if options.requires_full_pos_lexicon() && !analyzer.lexicons().full_pos_loaded() {
        diagnostics.push(QueryDiagnostic::FullPosLexiconUnavailable);
    }
    let mut excluded_rules = Vec::new();

    let mut atom_plans = Vec::with_capacity(ast.atoms.len());
    let mut total_programs = 0;
    let mut estimated_matcher_bytes = shared_rule_bytes(&[
        &allowed_predicate_rules,
        &allowed_particle_rules,
        &allowed_auxiliary_particle_rules,
        &allowed_adverb_initial_particle_rules,
        &allowed_predicate_ending_initial_particle_rules,
    ]) + particle_allomorphs
        .iter()
        .map(|form| std::mem::size_of::<ParticleAllomorph>() + form.surface.len())
        .sum::<usize>();
    let mut uses_predicate_consumption = false;
    let mut uses_nominal_consumption = false;
    for (atom_index, atom) in ast.atoms.iter().enumerate() {
        let one_scalar_atom = atom.raw.chars().count() == 1;
        let normalized = normalize_atom(atom, options.normalization);
        let mut effective = normalized.clone();
        effective.forced_pos = effective.forced_pos.or(options.global_pos);
        let analyses = analyzer
            .analyze_atom(&effective, options)
            .map_err(|error| {
                CompileError::new(Some(atom_index), CompileErrorKind::Analyze(error))
            })?;
        let analysis_limit = options
            .limits
            .max_analyses_per_atom
            .min(usize::from(u16::MAX));
        if analyses.len() > analysis_limit {
            return Err(CompileError::new(
                Some(atom_index),
                CompileErrorKind::TooManyAnalyses {
                    actual: analyses.len(),
                    limit: analysis_limit,
                },
            ));
        }
        if is_unregistered_da_literal(&effective, &analyses) {
            diagnostics.push(QueryDiagnostic::UnregisteredDaLiteralOnly {
                atom_index,
                lemma: effective.raw.clone(),
            });
        }

        let mut drafts = Vec::<DraftBranch>::new();
        let mut analysis_draft_ranges = Vec::<(usize, usize)>::with_capacity(analyses.len());
        for (analysis_index, analysis) in analyses.iter().enumerate() {
            let draft_range = if let Some((prior_index, source_pos)) =
                reusable_predicate_analysis(&analyses, analysis_index)
            {
                let (prior_start, prior_end) = analysis_draft_ranges[prior_index];
                for draft in &mut drafts[prior_start..prior_end] {
                    draft.consumption.add_source_position(source_pos);
                    let mut origins = draft
                        .origins
                        .iter()
                        .filter(|origin| origin.analysis_index == prior_index as u16)
                        .cloned()
                        .collect::<Vec<_>>();
                    for origin in &mut origins {
                        origin.analysis_index = analysis_index as u16;
                    }
                    draft.origins.extend(origins);
                }
                (prior_start, prior_end)
            } else {
                let start = drafts.len();
                compile_analysis(
                    &effective.raw,
                    analysis_index as u16,
                    analysis,
                    options,
                    analyzer,
                    &allowed_predicate_rules,
                    &allowed_particle_rules,
                    &allowed_auxiliary_particle_rules,
                    &allowed_adverb_initial_particle_rules,
                    known_rule_ids,
                    &mut excluded_rules,
                    &mut drafts,
                )?;
                (start, drafts.len())
            };
            analysis_draft_ranges.push(draft_range);
        }
        let programs = normalize_and_merge(
            drafts,
            &analyses,
            options.normalization,
            options.boundary,
            one_scalar_atom,
            atom_index,
        )?;
        if programs.is_empty() && !analyses.is_empty() {
            return Err(CompileError::new(
                Some(atom_index),
                CompileErrorKind::NoSearchablePrograms,
            ));
        }
        uses_predicate_consumption |= programs.iter().any(|program| {
            matches!(
                &program.consumption,
                CandidateConsumption::PredicateContinuation { .. }
            )
        });
        uses_nominal_consumption |= programs.iter().any(|program| {
            matches!(
                &program.consumption,
                CandidateConsumption::NominalParticleChain { .. }
                    | CandidateConsumption::NominalCopulaEndingChain { .. }
            )
        });
        total_programs += programs.len();
        if total_programs > options.limits.max_programs {
            return Err(CompileError::new(
                Some(atom_index),
                CompileErrorKind::TooManyPrograms {
                    actual: total_programs,
                    limit: options.limits.max_programs,
                },
            ));
        }
        estimated_matcher_bytes += programs.iter().map(estimate_program_bytes).sum::<usize>();
        if estimated_matcher_bytes > options.limits.max_matcher_bytes {
            return Err(CompileError::new(
                Some(atom_index),
                CompileErrorKind::MatcherMemoryExceeded {
                    estimated: estimated_matcher_bytes,
                    limit: options.limits.max_matcher_bytes,
                },
            ));
        }
        atom_plans.push(AtomPlan {
            analyses,
            programs,
            boundary: options.boundary,
        });
    }

    if uses_predicate_consumption {
        excluded_rules.extend(particle_rules.continuation_gaps.predicate.iter().cloned());
    }
    if uses_nominal_consumption {
        excluded_rules.extend(particle_rules.continuation_gaps.nominal.iter().cloned());
    }
    excluded_rules.sort();
    excluded_rules.dedup();
    if !excluded_rules.is_empty() {
        diagnostics.push(QueryDiagnostic::RuleVocabularyRestricted {
            excluded_rule_ids: excluded_rules.into_boxed_slice(),
        });
    }
    let atom_plans = match ast.composition {
        QueryComposition::Phrase => atom_plans,
        QueryComposition::Disjunction => vec![merge_disjunction_atoms(atom_plans)?],
        QueryComposition::Grouped => atom_plans,
    };
    if ast.composition == QueryComposition::Disjunction {
        for diagnostic in &mut diagnostics {
            if let QueryDiagnostic::UnregisteredDaLiteralOnly { atom_index, .. } = diagnostic {
                *atom_index = 0;
            }
        }
    }
    Ok(QueryPlan {
        raw_query: source.into(),
        explicit_literal: options.expand == crate::ExpandMode::Literal
            || options.global_pos == Some(kfind_morph::CoarsePos::Literal)
            || ast.atoms.iter().any(|atom| {
                atom.quoted_literal || atom.forced_pos == Some(kfind_morph::CoarsePos::Literal)
            }),
        atoms: atom_plans,
        composition: ast.composition,
        graph: ast.graph,
        phrase_policy: ast.phrase,
        normalization: options.normalization,
        limits: options.limits,
        diagnostics,
        particle_allomorphs,
        particle_transitions,
        auxiliary_particle_rules: allowed_auxiliary_particle_rules,
        predicate_ending_initial_particle_rules: allowed_predicate_ending_initial_particle_rules,
        estimated_matcher_bytes,
    })
}

fn merge_disjunction_atoms(atoms: Vec<AtomPlan>) -> Result<AtomPlan, CompileError> {
    let boundary = atoms
        .first()
        .expect("a parsed disjunction has at least two atoms")
        .boundary;
    let analysis_count = atoms.iter().map(|atom| atom.analyses.len()).sum::<usize>();
    if analysis_count > usize::from(u16::MAX) {
        return Err(CompileError::new(
            None,
            CompileErrorKind::TooManyAnalyses {
                actual: analysis_count,
                limit: usize::from(u16::MAX),
            },
        ));
    }

    let program_count = atoms.iter().map(|atom| atom.programs.len()).sum();
    let mut analyses = Vec::with_capacity(analysis_count);
    let mut programs = Vec::with_capacity(program_count);
    for atom in atoms {
        let analysis_offset =
            u16::try_from(analyses.len()).expect("disjunction analysis count was bounded to u16");
        for mut program in atom.programs {
            for origin in &mut program.origins {
                origin.analysis_index = origin
                    .analysis_index
                    .checked_add(analysis_offset)
                    .expect("disjunction analysis count was bounded to u16");
            }
            programs.push(program);
        }
        analyses.extend(atom.analyses);
    }

    Ok(AtomPlan {
        analyses,
        programs,
        boundary,
    })
}

fn reusable_predicate_analysis(
    analyses: &[Analysis],
    current_index: usize,
) -> Option<(usize, kfind_morph::PredicatePos)> {
    let current = analyses.get(current_index)?;
    let Morphology::Predicate(current_predicate) = &current.morphology else {
        return None;
    };
    analyses[..current_index]
        .iter()
        .enumerate()
        .find_map(|(index, previous)| {
            let Morphology::Predicate(previous_predicate) = &previous.morphology else {
                return None;
            };
            (current.lemma == previous.lemma
                && current.coarse_pos == previous.coarse_pos
                && current.source == previous.source
                && current_predicate.pos.execution() == previous_predicate.pos.execution()
                && current_predicate.alternation == previous_predicate.alternation
                && current_predicate.flags == previous_predicate.flags
                && current_predicate.overrides == previous_predicate.overrides
                && current_predicate.derivations == previous_predicate.derivations)
                .then_some((index, current_predicate.pos))
        })
}

#[allow(clippy::too_many_arguments)]
fn compile_analysis(
    atom_surface: &str,
    analysis_index: u16,
    analysis: &Analysis,
    options: &CompileOptions,
    analyzer: &LexiconQueryAnalyzer,
    predicate_rules: &Arc<[RuleId]>,
    particle_rules: &Arc<[RuleId]>,
    auxiliary_particle_rules: &Arc<[RuleId]>,
    adverb_initial_particle_rules: &Arc<[RuleId]>,
    known_rule_ids: &HashSet<Box<str>>,
    excluded_rules: &mut Vec<RuleId>,
    output: &mut Vec<DraftBranch>,
) -> Result<(), CompileError> {
    if options.expand == ExpandMode::Literal {
        output.push(exact_branch(atom_surface, analysis_index, Vec::new(), true));
        return Ok(());
    }

    if matches!(analysis.morphology, Morphology::Exact) {
        let decision = exact_candidate_decision(analysis);
        if analysis.coarse_pos == CoarsePos::Adverb {
            output.push(DraftBranch {
                anchor: atom_surface.to_owned(),
                consumption: CandidateConsumption::NominalParticleChain {
                    initial_allowed_rule_ids: Arc::clone(adverb_initial_particle_rules),
                    allowed_rule_ids: Arc::clone(auxiliary_particle_rules),
                    blocked_rule_ids: Arc::from([]),
                },
                core_mapping: CoreMapping::WholeAnchor,
                origins: vec![Origin {
                    analysis_index,
                    rule_path: Vec::new(),
                }],
                smart_left: true,
                decision,
            });
            let general_adverb = analysis.fine_pos == FinePos::GeneralAdverb;
            let smart = options.boundary == crate::BoundaryPolicy::Smart;
            let attested_topic = (!smart || !general_adverb)
                && ADVERB_TOPIC_CONTRACTION_HOSTS
                    .lines()
                    .any(|lemma| lemma == atom_surface);
            if (general_adverb || attested_topic)
                && let Some(contracted) =
                    kfind_morph::add_final(atom_surface, kfind_morph::hangul::JONG_NIEUN)
            {
                if smart || attested_topic {
                    output.push(exact_branch_with_decision(
                        &contracted,
                        analysis_index,
                        vec![RuleId::from("contraction.adverb-topic-neun")],
                        true,
                        if smart {
                            DraftDecision::Structural(ComponentCapability::Source)
                        } else {
                            DraftDecision::Boundary
                        },
                    ));
                }
                if general_adverb {
                    output.push(DraftBranch {
                        anchor: contracted,
                        consumption: CandidateConsumption::NominalParticleChain {
                            initial_allowed_rule_ids: Arc::clone(adverb_initial_particle_rules),
                            allowed_rule_ids: Arc::clone(auxiliary_particle_rules),
                            blocked_rule_ids: Arc::from([]),
                        },
                        core_mapping: CoreMapping::WholeAnchor,
                        origins: vec![Origin {
                            analysis_index,
                            rule_path: vec![RuleId::from("structural.adverb-copula-nieun")],
                        }],
                        smart_left: true,
                        decision,
                    });
                }
            }
        } else {
            output.push(exact_branch_with_decision(
                atom_surface,
                analysis_index,
                Vec::new(),
                true,
                decision,
            ));
        }
        return Ok(());
    }

    match &analysis.morphology {
        Morphology::Predicate(predicate) => {
            if predicate.alternation == kfind_morph::LexicalAlternation::SurfaceOnly
                && let Some(form) = predicate.overrides.first()
                && form.rule_id.as_str() == DICTIONARY_RELATED_NOMINAL_RULE_ID
            {
                if options.expand == ExpandMode::Derivation {
                    output.push(derived_nominal_branch(
                        form.surface.to_string(),
                        analysis_index,
                        vec![form.rule_id.clone()],
                        particle_rules,
                    ));
                }
                return Ok(());
            }
            compile_predicate(
                analysis,
                analysis_index,
                Vec::new(),
                options.expand,
                analyzer.lexicons().full_pos_loaded(),
                options.boundary == crate::BoundaryPolicy::Smart
                    && analyzer.lexicons().full_pos_loaded(),
                predicate_rules,
                known_rule_ids,
                excluded_rules,
                output,
            )?;
            compile_copula_host_ending_contractions(
                analysis,
                analysis_index,
                options,
                analyzer,
                output,
            );
        }
        Morphology::Nominal(nominal) => {
            let blocked_rule_ids = blocked_override_rules(nominal);
            let consumption = CandidateConsumption::NominalParticleChain {
                initial_allowed_rule_ids: Arc::clone(particle_rules),
                allowed_rule_ids: Arc::clone(particle_rules),
                blocked_rule_ids,
            };
            if options.boundary == crate::BoundaryPolicy::Smart
                && analysis.fine_pos == FinePos::CommonNoun
            {
                let lemma = analysis.lemma.as_ref();
                let first =
                    STDICT_SAISIOT_NOMINAL_COMPONENTS.partition_point(|(head, _)| *head < lemma);
                for (_, compound) in STDICT_SAISIOT_NOMINAL_COMPONENTS[first..]
                    .iter()
                    .take_while(|(head, _)| *head == lemma)
                {
                    output.push(DraftBranch {
                        anchor: (*compound).to_owned(),
                        consumption: consumption.clone(),
                        core_mapping: CoreMapping::PrefixBytes(lemma.len()),
                        origins: vec![Origin {
                            analysis_index,
                            rule_path: vec![RuleId::from(ATTESTED_SAISIOT_COMPONENT_RULE)],
                        }],
                        smart_left: true,
                        decision: DraftDecision::Structural(ComponentCapability::Source),
                    });
                }
            }
            output.push(DraftBranch {
                anchor: analysis.lemma.to_string(),
                consumption,
                core_mapping: CoreMapping::WholeAnchor,
                origins: vec![Origin {
                    analysis_index,
                    rule_path: Vec::new(),
                }],
                smart_left: true,
                decision: DraftDecision::Structural(ComponentCapability::SourceAndRuntime),
            });
            for override_form in &nominal.overrides {
                output.push(exact_branch_with_decision(
                    &override_form.surface,
                    analysis_index,
                    vec![override_form.rule_id.clone()],
                    true,
                    if override_form.rule_id.as_str() == "particle.genitive"
                        && matches!(override_form.surface.as_ref(), "내" | "네")
                    {
                        DraftDecision::Structural(ComponentCapability::Source)
                    } else {
                        DraftDecision::Boundary
                    },
                ));
            }
            compile_nominal_contractions(
                analysis,
                analysis_index,
                analyzer,
                predicate_rules,
                particle_rules,
                options.boundary,
                output,
            )?;
            if options.expand == ExpandMode::Derivation {
                compile_derivations(
                    analysis,
                    analysis_index,
                    analyzer,
                    predicate_rules,
                    particle_rules,
                    known_rule_ids,
                    excluded_rules,
                    output,
                )?;
            }
        }
        Morphology::Particle(particle) => {
            let expand_allomorphs = options.boundary != crate::BoundaryPolicy::Smart
                || analysis.source == AnalysisSource::Forced;
            for variant in particle
                .variants
                .iter()
                .filter(|variant| expand_allomorphs || variant.as_ref() == atom_surface)
            {
                if let Some(rule_id) = &particle.rule_id {
                    output.push(DraftBranch {
                        anchor: variant.to_string(),
                        consumption: CandidateConsumption::DirectParticleHost {
                            rule_id: rule_id.clone(),
                        },
                        core_mapping: CoreMapping::WholeAnchor,
                        origins: vec![Origin {
                            analysis_index,
                            rule_path: vec![rule_id.clone()],
                        }],
                        smart_left: false,
                        decision: DraftDecision::Boundary,
                    });
                } else {
                    output.push(exact_branch(variant, analysis_index, Vec::new(), true));
                }
            }
        }
        Morphology::Exact => unreachable!("exact morphology returned above"),
    }
    Ok(())
}

fn compile_nominal_contractions(
    analysis: &Analysis,
    analysis_index: u16,
    analyzer: &LexiconQueryAnalyzer,
    predicate_rules: &Arc<[RuleId]>,
    particle_rules: &Arc<[RuleId]>,
    boundary: crate::BoundaryPolicy,
    output: &mut Vec<DraftBranch>,
) -> Result<(), CompileError> {
    let pronoun = analysis.coarse_pos == CoarsePos::Pronoun;
    let dependent_noun = analysis.fine_pos == FinePos::DependentNoun;
    if !pronoun && !dependent_noun {
        return Ok(());
    }
    for rule in &analyzer.lexicons().rules().contractions {
        match rule.kind.as_str() {
            "locative-pronoun-iss-compose" if pronoun && analysis.lemma.as_ref() == rule.left => {
                let predicate = kfind_morph::PredicateEntry::new(
                    format!("{}다", rule.right),
                    kfind_morph::PredicatePos::Verb,
                    kfind_morph::LexicalAlternation::Regular,
                );
                let branches = generate_predicate_branches(&predicate)
                    .map_err(|error| CompileError::new(None, CompileErrorKind::Generate(error)))?;
                for branch in branches {
                    let Some(suffix) = branch.anchor.strip_prefix(&rule.right) else {
                        continue;
                    };
                    let mut rule_path = vec![RuleId::from(rule.id.clone())];
                    rule_path.extend(branch.rule_path);
                    output.push(DraftBranch {
                        anchor: format!("{}{suffix}", rule.result),
                        consumption: CandidateConsumption::PredicateContinuation {
                            continuation: branch.continuation,
                            pos: branch.pos,
                            source_positions: PredicatePosSet::one(branch.pos),
                            allowed_rule_ids: Arc::clone(predicate_rules),
                            nominal_particle_transition: false,
                            left_context: CandidateLeftContext::Any,
                        },
                        core_mapping: CoreMapping::WholeAnchor,
                        origins: vec![Origin {
                            analysis_index,
                            rule_path,
                        }],
                        smart_left: true,
                        decision: DraftDecision::Boundary,
                    });
                }
            }
            "pronoun-topic-compose" | "pronoun-object-compose"
                if pronoun
                    && boundary != crate::BoundaryPolicy::Token
                    && analysis.lemma.as_ref() == rule.left =>
            {
                output.push(exact_branch_with_decision(
                    &rule.result,
                    analysis_index,
                    vec![RuleId::from(rule.id.clone())],
                    true,
                    DraftDecision::Structural(ComponentCapability::Source),
                ));
            }
            "pronoun-attributive-shortening"
                if pronoun
                    && boundary != crate::BoundaryPolicy::Token
                    && analysis.lemma.as_ref() == rule.left =>
            {
                output.push(exact_branch_with_decision(
                    &rule.result,
                    analysis_index,
                    vec![RuleId::from(rule.id.clone())],
                    true,
                    DraftDecision::Structural(ComponentCapability::Source),
                ));
            }
            "nominal-particle-compose"
                if (pronoun && rule.id == "contraction.nominal-topic-neun")
                    || (dependent_noun && analysis.lemma.as_ref() == rule.left) =>
            {
                let Some(prefix) = analysis.lemma.strip_suffix(&rule.left) else {
                    continue;
                };
                output.push(exact_branch_with_decision(
                    &format!("{prefix}{}", rule.result),
                    analysis_index,
                    vec![RuleId::from(rule.id.clone())],
                    true,
                    if dependent_noun {
                        DraftDecision::Structural(ComponentCapability::Source)
                    } else {
                        DraftDecision::Boundary
                    },
                ));
            }
            "dependent-noun-subject-compose"
                if dependent_noun && analysis.lemma.as_ref() == rule.left =>
            {
                output.push(exact_branch_with_decision(
                    &rule.result,
                    analysis_index,
                    vec![RuleId::from(rule.id.clone())],
                    true,
                    DraftDecision::Structural(ComponentCapability::Source),
                ));
            }
            kind @ ("nominal-copula-ending-compose" | "dependent-noun-copula-ending-compose")
                if analysis.lemma.as_ref() == rule.left
                    && ((pronoun && kind == "nominal-copula-ending-compose")
                        || (dependent_noun
                            && kind == "dependent-noun-copula-ending-compose"
                            && boundary != crate::BoundaryPolicy::Token)) =>
            {
                output.push(DraftBranch {
                    anchor: rule.result.clone(),
                    consumption: CandidateConsumption::NominalCopulaEndingChain {
                        initial_allowed_rule_ids: Arc::clone(particle_rules),
                        allowed_rule_ids: Arc::clone(particle_rules),
                        blocked_rule_ids: Arc::from([]),
                    },
                    core_mapping: CoreMapping::WholeAnchor,
                    origins: vec![Origin {
                        analysis_index,
                        rule_path: vec![RuleId::from(rule.id.clone())],
                    }],
                    smart_left: true,
                    decision: DraftDecision::Structural(ComponentCapability::Source),
                });
            }
            _ => {}
        }
    }
    Ok(())
}

fn compile_copula_host_ending_contractions(
    analysis: &Analysis,
    analysis_index: u16,
    options: &CompileOptions,
    analyzer: &LexiconQueryAnalyzer,
    output: &mut Vec<DraftBranch>,
) {
    if options.boundary == crate::BoundaryPolicy::Token
        || options.expand == ExpandMode::Literal
        || analysis.fine_pos != FinePos::Copula
    {
        return;
    }
    for rule in analyzer
        .lexicons()
        .rules()
        .contractions
        .iter()
        .filter(|rule| rule.kind == "copula-host-ending-compose")
    {
        output.push(DraftBranch {
            anchor: rule.result.clone(),
            consumption: CandidateConsumption::CopulaHostEndingCompose,
            core_mapping: CoreMapping::WholeAnchor,
            origins: vec![Origin {
                analysis_index,
                rule_path: vec![RuleId::from(rule.id.clone())],
            }],
            smart_left: true,
            decision: DraftDecision::Structural(ComponentCapability::Source),
        });
    }
    output.push(DraftBranch {
        anchor: analysis.lemma.to_string(),
        consumption: CandidateConsumption::FusedCopulaEnding,
        core_mapping: CoreMapping::WholeAnchor,
        origins: vec![Origin {
            analysis_index,
            rule_path: vec![RuleId::from("structural.fused-copula-ending")],
        }],
        smart_left: true,
        decision: DraftDecision::Structural(ComponentCapability::Source),
    });
}

fn exact_candidate_decision(analysis: &Analysis) -> DraftDecision {
    match analysis.coarse_pos {
        CoarsePos::Determiner => DraftDecision::Structural(ComponentCapability::SourceAndRuntime),
        CoarsePos::Adverb => DraftDecision::Structural(ComponentCapability::SourceAndRuntime),
        _ => DraftDecision::Boundary,
    }
}

#[allow(clippy::too_many_arguments)]
fn compile_predicate(
    analysis: &Analysis,
    analysis_index: u16,
    prefix_rules: Vec<RuleId>,
    expand: ExpandMode,
    exact_component: bool,
    structural_fallback: bool,
    allowed_rules: &Arc<[RuleId]>,
    known_rule_ids: &HashSet<Box<str>>,
    excluded_rules: &mut Vec<RuleId>,
    output: &mut Vec<DraftBranch>,
) -> Result<(), CompileError> {
    compile_predicate_with_generated(
        analysis,
        analysis_index,
        prefix_rules,
        expand,
        exact_component,
        structural_fallback,
        allowed_rules,
        known_rule_ids,
        excluded_rules,
        output,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn compile_predicate_with_generated(
    analysis: &Analysis,
    analysis_index: u16,
    prefix_rules: Vec<RuleId>,
    expand: ExpandMode,
    exact_component: bool,
    structural_fallback: bool,
    allowed_rules: &Arc<[RuleId]>,
    known_rule_ids: &HashSet<Box<str>>,
    excluded_rules: &mut Vec<RuleId>,
    output: &mut Vec<DraftBranch>,
    generated_branches: Option<&[kfind_morph::SurfaceBranchSpec]>,
    generated_fallback_stems: Option<
        &[(
            kfind_morph::SurfaceBranchSpec,
            kfind_morph::PredicateStemClass,
        )],
    >,
) -> Result<(), CompileError> {
    let Morphology::Predicate(predicate) = &analysis.morphology else {
        unreachable!("predicate compile received non-predicate analysis")
    };
    for derivation in &predicate.derivations {
        let derived_predicate = kfind_morph::PredicateEntry::new(
            derivation.target_lemma.clone(),
            derivation.target_pos,
            kfind_morph::LexicalAlternation::Regular,
        );
        let derived_analysis = Analysis {
            lemma: derivation.target_lemma.clone(),
            coarse_pos: analysis.coarse_pos,
            fine_pos: analysis.fine_pos,
            morphology: Morphology::Predicate(derived_predicate),
            source: AnalysisSource::EnrichedLexicon,
        };
        let mut derivation_path = prefix_rules.clone();
        derivation_path.push(derivation.rule_id.clone());
        let branches = derivation
            .generated_branches()
            .map_err(|error| CompileError::new(None, CompileErrorKind::Generate(error)))?;
        let fallback_stems = structural_fallback
            .then(|| derivation.generated_fallback_stems())
            .transpose()
            .map_err(|error| CompileError::new(None, CompileErrorKind::Generate(error)))?;
        compile_predicate_with_generated(
            &derived_analysis,
            analysis_index,
            derivation_path,
            expand,
            exact_component,
            structural_fallback,
            allowed_rules,
            known_rule_ids,
            excluded_rules,
            output,
            Some(branches),
            fallback_stems,
        )?;
    }
    let owned_branches;
    let branches = if let Some(branches) = generated_branches {
        branches
    } else {
        owned_branches = generate_predicate_branches(predicate)
            .map_err(|error| CompileError::new(None, CompileErrorKind::Generate(error)))?;
        &owned_branches
    };
    for branch in branches {
        let environment = predicate_environment(predicate, branch);
        let mut rule_path = prefix_rules.clone();
        rule_path.extend(branch.rule_path.iter().cloned());
        if expand != ExpandMode::Derivation
            && rule_path
                .iter()
                .any(|rule| rule.as_str() == DICTIONARY_RELATED_ADVERB_RULE_ID)
        {
            continue;
        }
        let unsupported = rule_path
            .iter()
            .filter(|rule| !is_known_or_internal(rule, known_rule_ids))
            .cloned()
            .collect::<Vec<_>>();
        if !unsupported.is_empty() {
            excluded_rules.extend(unsupported);
            continue;
        }
        let nominal_particle_transition = crate::plan::ends_with_nominalizer(&rule_path);
        let dictionary_adverbial = rule_path
            .iter()
            .any(|rule| rule.as_str() == DICTIONARY_ADVERBIAL_I_RULE_ID);
        let smart_left = predicate.alternation != kfind_morph::LexicalAlternation::Copula
            && !(analysis.source == AnalysisSource::Forced
                && rule_path
                    .last()
                    .is_some_and(|rule| rule.as_str() == CONNECTIVE_JI_RULE_ID));
        let structural_future_adnominal = structural_fallback
            && rule_path
                .iter()
                .any(|rule| rule.as_str() == "ending.future-adnominal");
        output.push(DraftBranch {
            anchor: branch.anchor.to_string(),
            consumption: if dictionary_adverbial {
                CandidateConsumption::Anchor
            } else {
                CandidateConsumption::PredicateContinuation {
                    continuation: branch.continuation,
                    pos: predicate.pos.execution(),
                    source_positions: PredicatePosSet::one(predicate.pos),
                    allowed_rule_ids: Arc::clone(allowed_rules),
                    nominal_particle_transition,
                    left_context: environment,
                }
            },
            core_mapping: CoreMapping::PrefixBytes(branch.core_len),
            origins: vec![Origin {
                analysis_index,
                rule_path,
            }],
            smart_left,
            decision: if dictionary_adverbial
                || predicate.alternation == kfind_morph::LexicalAlternation::Copula
                || exact_component
                || structural_future_adnominal
            {
                DraftDecision::Structural(ComponentCapability::SourceAndRuntime)
            } else {
                DraftDecision::Boundary
            },
        });
    }
    if structural_fallback {
        let takes_present_neun = predicate.lemma.strip_suffix('다').is_some_and(|stem| {
            kfind_morph::predicate::allows_present_adnominal_neun(predicate, stem)
        });
        let owned_stems;
        let fallback_stems = if let Some(stems) = generated_fallback_stems {
            stems
        } else {
            owned_stems = generate_predicate_fallback_stems(predicate)
                .map_err(|error| CompileError::new(None, CompileErrorKind::Generate(error)))?;
            &owned_stems
        };
        let mut stems = Vec::with_capacity(fallback_stems.len() + branches.len());
        stems.extend(
            fallback_stems.iter().map(|(stem, class)| {
                (stem, *class, kfind_morph::ContinuationState::Terminal, true)
            }),
        );
        stems.extend(
            branches
                .iter()
                .filter(|branch| {
                    if matches!(
                        branch.continuation,
                        kfind_morph::ContinuationState::StemEnding
                            | kfind_morph::ContinuationState::RieulFinal
                            | kfind_morph::ContinuationState::BieupFinal
                            | kfind_morph::ContinuationState::Prospective
                            | kfind_morph::ContinuationState::NieunEnding
                            | kfind_morph::ContinuationState::CompletedNieunEnding
                            | kfind_morph::ContinuationState::Interrogative
                            | kfind_morph::ContinuationState::CopulaRa
                            | kfind_morph::ContinuationState::ReportEnding
                    ) {
                        return false;
                    }
                    branch.continuation != kfind_morph::ContinuationState::Terminal
                        || branch
                            .rule_path
                            .last()
                            .is_some_and(|rule| rule.as_str() == "ending.connective-go")
                })
                .filter_map(|branch| {
                    structural_stem_class(&branch.anchor)
                        .map(|class| (branch, class, branch.continuation, false))
                }),
        );
        stems.sort_by(|left, right| left.0.anchor.cmp(&right.0.anchor));
        stems.dedup_by(|left, right| {
            left.0.anchor == right.0.anchor && left.0.rule_path == right.0.rule_path
        });
        for (stem, stem_class, base_state, validate_anchor) in stems {
            let mut rule_path = prefix_rules.clone();
            rule_path.extend(stem.rule_path.iter().cloned());
            let unsupported = rule_path
                .iter()
                .filter(|rule| !is_known_or_internal(rule, known_rule_ids))
                .cloned()
                .collect::<Vec<_>>();
            if !unsupported.is_empty() {
                excluded_rules.extend(unsupported);
                continue;
            }
            output.push(DraftBranch {
                anchor: stem.anchor.to_string(),
                consumption: CandidateConsumption::StructuralPredicateEnding {
                    pos: predicate.pos.execution(),
                    source_positions: PredicatePosSet::one(predicate.pos),
                    flags: if !takes_present_neun
                        && (validate_anchor
                            || base_state == kfind_morph::ContinuationState::StemEnding)
                    {
                        predicate.flags | kfind_morph::PredicateFlags::NO_PLAIN_PRESENT_NEUN
                    } else {
                        predicate.flags
                    },
                    base_state,
                    validate_anchor,
                    stem_class,
                    allowed_suffixes: Arc::clone(modern_ending_surfaces()),
                },
                core_mapping: CoreMapping::PrefixBytes(stem.core_len),
                origins: vec![Origin {
                    analysis_index,
                    rule_path,
                }],
                smart_left: true,
                decision: DraftDecision::Structural(ComponentCapability::SourceAndRuntime),
            });
        }
    }
    Ok(())
}

fn structural_stem_class(surface: &str) -> Option<kfind_morph::PredicateStemClass> {
    let final_syllable = surface
        .chars()
        .next_back()
        .and_then(kfind_morph::decompose_syllable)?;
    Some(match final_syllable.jongseong {
        kfind_morph::hangul::JONG_NONE => kfind_morph::PredicateStemClass::Vowel,
        kfind_morph::hangul::JONG_RIEUL => kfind_morph::PredicateStemClass::Rieul,
        _ => kfind_morph::PredicateStemClass::Consonant,
    })
}

#[allow(clippy::too_many_arguments)]
fn compile_derivations(
    analysis: &Analysis,
    analysis_index: u16,
    analyzer: &LexiconQueryAnalyzer,
    predicate_rules: &Arc<[RuleId]>,
    particle_rules: &Arc<[RuleId]>,
    known_rule_ids: &HashSet<Box<str>>,
    excluded_rules: &mut Vec<RuleId>,
    output: &mut Vec<DraftBranch>,
) -> Result<(), CompileError> {
    for rule in &analyzer.lexicons().rules().derivations {
        if !derivation_accepts(rule, analysis) {
            continue;
        }
        let derived_lemma = format!("{}{}", analysis.lemma, rule.suffix);
        let derivation_path = vec![RuleId::from(rule.id.clone())];
        if let Some(derived) =
            predicate_from_derivation(&derived_lemma, rule, AnalysisSource::ProductiveSuffix)
        {
            compile_predicate(
                &derived,
                analysis_index,
                derivation_path,
                ExpandMode::Derivation,
                analyzer.lexicons().full_pos_loaded(),
                false,
                predicate_rules,
                known_rule_ids,
                excluded_rules,
                output,
            )?;
        } else if rule.result_pos.is_nominal() {
            output.push(derived_nominal_branch(
                derived_lemma,
                analysis_index,
                derivation_path,
                particle_rules,
            ));
        } else {
            output.push(exact_branch(
                &derived_lemma,
                analysis_index,
                derivation_path,
                true,
            ));
        }
    }
    Ok(())
}

fn derived_nominal_branch(
    anchor: String,
    analysis_index: u16,
    rule_path: Vec<RuleId>,
    particle_rules: &Arc<[RuleId]>,
) -> DraftBranch {
    DraftBranch {
        anchor,
        consumption: CandidateConsumption::NominalParticleChain {
            initial_allowed_rule_ids: Arc::clone(particle_rules),
            allowed_rule_ids: Arc::clone(particle_rules),
            blocked_rule_ids: Arc::from([]),
        },
        core_mapping: CoreMapping::WholeAnchor,
        origins: vec![Origin {
            analysis_index,
            rule_path,
        }],
        smart_left: true,
        decision: DraftDecision::Structural(ComponentCapability::SourceAndRuntime),
    }
}

fn blocked_override_rules(nominal: &crate::NominalMorphology) -> Arc<[RuleId]> {
    let mut rules = nominal
        .overrides
        .iter()
        .filter(|override_form| {
            !NON_REPLACING_NOMINAL_OVERRIDE_RULE_IDS.contains(&override_form.rule_id.as_str())
        })
        .map(|override_form| override_form.rule_id.clone())
        .collect::<Vec<_>>();
    rules.sort();
    rules.dedup();
    rules.into()
}

fn predicate_environment(
    predicate: &kfind_morph::PredicateEntry,
    branch: &kfind_morph::SurfaceBranchSpec,
) -> CandidateLeftContext {
    let is_contracted_copula = predicate.alternation == kfind_morph::LexicalAlternation::Copula
        && (matches!(branch.anchor.as_ref(), "다" | "였") || branch.anchor.starts_with('여'));
    if !is_contracted_copula {
        return CandidateLeftContext::Any;
    }

    let Some(stem) = predicate.lemma.strip_suffix('다') else {
        return CandidateLeftContext::Any;
    };
    if branch.anchor.starts_with(stem) {
        CandidateLeftContext::Any
    } else {
        CandidateLeftContext::ContractedAfterVowel {
            uncontracted_prefix: stem.into(),
        }
    }
}

fn derivation_accepts(rule: &DerivationRule, analysis: &Analysis) -> bool {
    rule.source_pos
        .iter()
        .any(|pos| data_fine_pos(*pos) == analysis.fine_pos)
}

fn exact_branch(
    surface: &str,
    analysis_index: u16,
    rule_path: Vec<RuleId>,
    smart_left: bool,
) -> DraftBranch {
    exact_branch_with_decision(
        surface,
        analysis_index,
        rule_path,
        smart_left,
        DraftDecision::Boundary,
    )
}

fn exact_branch_with_decision(
    surface: &str,
    analysis_index: u16,
    rule_path: Vec<RuleId>,
    smart_left: bool,
    decision: DraftDecision,
) -> DraftBranch {
    DraftBranch {
        anchor: surface.to_owned(),
        consumption: CandidateConsumption::Anchor,
        core_mapping: CoreMapping::WholeAnchor,
        origins: vec![Origin {
            analysis_index,
            rule_path,
        }],
        smart_left,
        decision,
    }
}

fn modern_ending_surfaces() -> &'static Arc<[Box<str>]> {
    static SURFACES: OnceLock<Arc<[Box<str>]>> = OnceLock::new();
    SURFACES.get_or_init(|| {
        let mut surfaces = NIKL_ENDING_CATALOG
            .lines()
            .skip(1)
            .filter_map(|line| line.split_once('\t').map(|(surface, _)| surface))
            .filter(|surface| !surface.is_empty())
            .map(Box::<str>::from)
            .collect::<Vec<_>>();
        surfaces.sort();
        surfaces.dedup();
        surfaces.into()
    })
}

/// Checks a listed ending whose initial coda is realized on the preceding syllable.
pub fn is_coda_initial_ending(coda: char, suffix: &str) -> bool {
    let mut bytes = [0; 4];
    let coda = coda.encode_utf8(&mut bytes);
    modern_ending_surfaces()
        .binary_search_by(|surface| surface.bytes().cmp(coda.bytes().chain(suffix.bytes())))
        .is_ok()
}

#[derive(Debug, Clone)]
pub(crate) struct ContinuationRuleGaps {
    predicate: Arc<[RuleId]>,
    nominal: Arc<[RuleId]>,
}

impl ContinuationRuleGaps {
    pub(crate) fn from_known(known: &HashSet<Box<str>>) -> Self {
        let missing = |ids: &[&'static str]| {
            ids.iter()
                .copied()
                .filter(|id| !known.contains(*id))
                .map(RuleId::from)
                .collect()
        };
        Self {
            predicate: missing(PREDICATE_CONSUMPTION_RULE_IDS),
            nominal: missing(NOMINAL_CONSUMPTION_RULE_IDS),
        }
    }
}

fn is_known_or_internal(rule: &RuleId, known: &HashSet<Box<str>>) -> bool {
    known.contains(rule.as_str()) || INTERNAL_PROVENANCE_IDS.contains(&rule.as_str())
}

fn is_unregistered_da_literal(atom: &QueryAtom, analyses: &[Analysis]) -> bool {
    atom.forced_pos.is_none()
        && atom.raw.ends_with('다')
        && analyses.len() == 1
        && analyses[0].source == AnalysisSource::Heuristic
        && analyses[0].coarse_pos == kfind_morph::CoarsePos::Literal
}

fn shared_rule_bytes(rule_sets: &[&[RuleId]]) -> usize {
    rule_sets
        .iter()
        .flat_map(|rules| rules.iter())
        .map(|rule| rule.as_str().len())
        .sum()
}

fn estimate_program_bytes(program: &CandidateProgram) -> usize {
    PROGRAM_OVERHEAD_BYTES
        + program.anchor.len()
        + program
            .origins
            .iter()
            .map(|origin| {
                std::mem::size_of::<Origin>()
                    + origin
                        .rule_path
                        .iter()
                        .map(|rule| rule.as_str().len())
                        .sum::<usize>()
            })
            .sum::<usize>()
        + program
            .structural_patterns()
            .iter()
            .map(|pattern| {
                std::mem::size_of::<kfind_morph::QueryMorphPattern>()
                    + pattern.lexical_form.len()
                    + std::mem::size_of_val(pattern.adjacent.as_ref())
            })
            .sum::<usize>()
}

#[cfg(test)]
mod tests;
