use std::collections::HashSet;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use kfind_data::{
    DataFinePos, ParticleHost, ParticleRuleRole, ParticleSelection,
    has_superseded_mecab_predicate_pos, is_mecab_inflected_predicate_alias,
};
use kfind_morph::{
    CoarsePos, FinalCondition, FinePos, ParticleAllomorph, ParticleKind, ParticleRole,
    ParticleTransition, PredicateEntry, PredicatePos, QueryMorphPattern, RuleId,
};

use crate::compile::ContinuationRuleGaps;
use crate::lexicons::predicate_shape_alternation;
use crate::{BoundaryPolicy, CompileOptions, ExpandMode, Lexicons, QueryAtom};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisSource {
    BuiltinLexicon,
    EnrichedLexicon,
    FullPosLexicon,
    UserLexicon,
    ProductiveSuffix,
    Heuristic,
    Forced,
}

impl AnalysisSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BuiltinLexicon => "builtin-lexicon",
            Self::EnrichedLexicon => "enriched-lexicon",
            Self::FullPosLexicon => "full-pos-lexicon",
            Self::UserLexicon => "user-lexicon",
            Self::ProductiveSuffix => "productive-suffix",
            Self::Heuristic => "heuristic",
            Self::Forced => "forced",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NominalOverride {
    pub rule_id: RuleId,
    pub surface: Box<str>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NominalMorphology {
    pub overrides: Box<[NominalOverride]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticleMorphology {
    pub variants: Box<[Box<str>]>,
    pub rule_id: Option<RuleId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Morphology {
    Predicate(PredicateEntry),
    Nominal(NominalMorphology),
    Particle(ParticleMorphology),
    Exact,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analysis {
    pub lemma: Box<str>,
    pub coarse_pos: CoarsePos,
    pub fine_pos: FinePos,
    pub morphology: Morphology,
    pub source: AnalysisSource,
}

impl Analysis {
    pub(crate) fn structural_pattern_defaults(&self) -> Vec<QueryMorphPattern> {
        let lexical_form = match &self.morphology {
            Morphology::Predicate(predicate) => predicate
                .lemma
                .strip_suffix('다')
                .unwrap_or(&predicate.lemma),
            Morphology::Nominal(_) | Morphology::Particle(_) | Morphology::Exact => &self.lemma,
        };
        QueryMorphPattern::from_fine_pos(self.fine_pos, lexical_form)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalyzeError {
    InvalidForcedPredicateLemma { lemma: Box<str>, pos: CoarsePos },
}

impl Display for AnalyzeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidForcedPredicateLemma { lemma, pos } => write!(
                formatter,
                "forced {pos:?} query `{lemma}` must be a non-empty -다 lemma"
            ),
        }
    }
}

impl Error for AnalyzeError {}

pub trait QueryAnalyzer: Send + Sync {
    fn analyze(&self, atom: &QueryAtom) -> Result<Vec<Analysis>, AnalyzeError>;
}

#[derive(Debug, Clone)]
pub struct LexiconQueryAnalyzer {
    lexicons: Arc<Lexicons>,
    particle_rules: ParticleCompileRules,
}

impl LexiconQueryAnalyzer {
    #[must_use]
    pub fn new(lexicons: Arc<Lexicons>) -> Self {
        let particle_rules = ParticleCompileRules::new(&lexicons);
        Self {
            lexicons,
            particle_rules,
        }
    }

    #[must_use]
    pub fn lexicons(&self) -> &Arc<Lexicons> {
        &self.lexicons
    }

    pub fn load_full_pos(&mut self, input: &[u8]) -> Result<(), kfind_data::DataError> {
        Arc::make_mut(&mut self.lexicons).load_full_pos(input)
    }

    pub fn load_enriched_predicates(&mut self, input: &str) -> Result<(), kfind_data::DataError> {
        Arc::make_mut(&mut self.lexicons)
            .load_enriched_predicates("enriched predicate resource", input)
    }

    pub(crate) fn particle_rules(&self) -> &ParticleCompileRules {
        &self.particle_rules
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ParticleCompileRules {
    pub known: Arc<HashSet<Box<str>>>,
    pub continuation_gaps: ContinuationRuleGaps,
    pub predicate: Arc<[RuleId]>,
    pub particle: Arc<[RuleId]>,
    pub allomorphs: Arc<[ParticleAllomorph]>,
    pub transitions: Arc<[ParticleTransition]>,
    pub auxiliary: Arc<[RuleId]>,
    pub adverb_initial: Arc<[RuleId]>,
    pub predicate_ending_initial: Arc<[RuleId]>,
}

impl ParticleCompileRules {
    fn new(lexicons: &Lexicons) -> Self {
        let known = lexicons
            .rules()
            .all_ids()
            .map(Box::<str>::from)
            .collect::<HashSet<_>>();
        let mut allomorphs = Vec::new();
        for rule in &lexicons.rules().particles {
            let role = match rule.role {
                ParticleRuleRole::Plural => continue,
                ParticleRuleRole::Case => ParticleRole::Case,
                ParticleRuleRole::Auxiliary => ParticleRole::Auxiliary,
            };
            for (index, surface) in rule.forms.iter().enumerate() {
                let condition = match (rule.selection, index) {
                    (ParticleSelection::Literal, _) => FinalCondition::Any,
                    (ParticleSelection::FinalPair, 0) => FinalCondition::Consonant,
                    (ParticleSelection::FinalPair, _) => FinalCondition::Vowel,
                    (ParticleSelection::EuroRo, 0) => FinalCondition::ConsonantExceptRieul,
                    (ParticleSelection::EuroRo, _) => FinalCondition::VowelOrRieul,
                };
                allomorphs.push(ParticleAllomorph::new(
                    ParticleKind::Catalog,
                    role,
                    surface.clone(),
                    condition,
                    rule.id.clone(),
                ));
            }
        }
        let transitions = lexicons
            .rules()
            .particles
            .iter()
            .map(|rule| {
                ParticleTransition::new(
                    rule.id.clone(),
                    rule.next
                        .iter()
                        .cloned()
                        .map(RuleId::from)
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                )
            })
            .collect::<Vec<_>>();
        Self {
            predicate: collect_allowed_rules(&known, |_| true),
            particle: collect_allowed_rules(&known, |id| id.starts_with("particle.")),
            continuation_gaps: ContinuationRuleGaps::from_known(&known),
            known: Arc::new(known),
            allomorphs: allomorphs.into(),
            transitions: transitions.into(),
            auxiliary: collect_particle_rules(lexicons, |rule| {
                rule.role == ParticleRuleRole::Auxiliary
            }),
            adverb_initial: collect_particle_rules(lexicons, |rule| {
                rule.role == ParticleRuleRole::Auxiliary
                    && rule.hosts.contains(&ParticleHost::Adverb)
            }),
            predicate_ending_initial: collect_particle_rules(lexicons, |rule| {
                rule.role == ParticleRuleRole::Auxiliary
                    && rule.hosts.contains(&ParticleHost::PredicateEnding)
            }),
        }
    }
}

fn collect_allowed_rules(
    known: &HashSet<Box<str>>,
    include: impl Fn(&str) -> bool,
) -> Arc<[RuleId]> {
    let mut rules = known
        .iter()
        .filter(|id| include(id))
        .map(|id| RuleId::from(id.to_string()))
        .collect::<Vec<_>>();
    rules.sort();
    rules.into()
}

fn collect_particle_rules(
    lexicons: &Lexicons,
    include: impl Fn(&kfind_data::ParticleTransitionRule) -> bool,
) -> Arc<[RuleId]> {
    let mut rules = lexicons
        .rules()
        .particles
        .iter()
        .filter(|rule| include(rule))
        .map(|rule| RuleId::from(rule.id.clone()))
        .collect::<Vec<_>>();
    rules.sort();
    rules.into()
}

impl QueryAnalyzer for LexiconQueryAnalyzer {
    fn analyze(&self, atom: &QueryAtom) -> Result<Vec<Analysis>, AnalyzeError> {
        self.analyze_atom(atom, &CompileOptions::default())
    }
}

impl LexiconQueryAnalyzer {
    pub(crate) fn analyze_atom(
        &self,
        atom: &QueryAtom,
        options: &CompileOptions,
    ) -> Result<Vec<Analysis>, AnalyzeError> {
        if atom.quoted_literal || atom.forced_pos == Some(CoarsePos::Literal) {
            return Ok(vec![exact_analysis(
                &atom.raw,
                atom.forced_pos.unwrap_or(CoarsePos::Literal),
                AnalysisSource::Forced,
            )]);
        }

        if let Some(forced_pos) = atom.forced_pos {
            return self.analyze_forced(&atom.raw, forced_pos, options);
        }

        let exact = self.lexicons.lookup_with_surface_fallback(&atom.raw);
        if !exact.is_empty() {
            return Ok(exact);
        }
        if let Some(productive) = self.lexicons.productive_predicate(&atom.raw) {
            return Ok(vec![productive]);
        }
        if let Some(predicate) = crate::auxiliary::change_of_state(&self.lexicons, &atom.raw) {
            return Ok(vec![predicate]);
        }
        if atom.raw.ends_with('다') {
            return Ok(vec![exact_analysis(
                &atom.raw,
                CoarsePos::Literal,
                AnalysisSource::Heuristic,
            )]);
        }
        if is_hangul_atom(&atom.raw) {
            return Ok(vec![
                Analysis {
                    lemma: atom.raw.clone(),
                    coarse_pos: CoarsePos::Noun,
                    fine_pos: FinePos::CommonNoun,
                    morphology: Morphology::Nominal(NominalMorphology::default()),
                    source: AnalysisSource::Heuristic,
                },
                exact_analysis(&atom.raw, CoarsePos::Literal, AnalysisSource::Heuristic),
            ]);
        }
        Ok(vec![exact_analysis(
            &atom.raw,
            CoarsePos::Literal,
            AnalysisSource::Heuristic,
        )])
    }

    fn analyze_forced(
        &self,
        lemma: &str,
        forced_pos: CoarsePos,
        options: &CompileOptions,
    ) -> Result<Vec<Analysis>, AnalyzeError> {
        let candidates = self.lexicons.lookup_with_surface_fallback(lemma);
        let mut matching = Vec::new();
        let mut includes_full_pos = false;
        for analysis in candidates
            .iter()
            .filter(|analysis| analysis.coarse_pos == forced_pos)
        {
            includes_full_pos |= analysis.source == AnalysisSource::FullPosLexicon;
            let mut analysis = analysis.clone();
            analysis.source = AnalysisSource::Forced;
            matching.push(analysis);
        }
        if !matching.is_empty() {
            if forced_pos == CoarsePos::Noun && includes_full_pos {
                append_missing_forced_noun_analyses(lemma, &mut matching);
            }
            if forced_pos == CoarsePos::Verb {
                append_missing_forced_auxiliary_verb(lemma, &mut matching);
            }
            return Ok(matching);
        }
        if options.expand != ExpandMode::Literal && self.lexicons.has_curated_pos(lemma) {
            return Ok(Vec::new());
        }

        if matches!(forced_pos, CoarsePos::Verb | CoarsePos::Adjective) {
            let Some(stem) = lemma.strip_suffix('다').filter(|stem| !stem.is_empty()) else {
                return Err(AnalyzeError::InvalidForcedPredicateLemma {
                    lemma: lemma.into(),
                    pos: forced_pos,
                });
            };
            let predicate_pos = if forced_pos == CoarsePos::Verb {
                PredicatePos::Verb
            } else {
                PredicatePos::Adjective
            };
            let source_pos = if predicate_pos == PredicatePos::Verb {
                DataFinePos::Vv
            } else {
                DataFinePos::Va
            };
            if options.expand != ExpandMode::Literal
                && has_superseded_mecab_predicate_pos(stem, source_pos.as_str())
            {
                return Ok(Vec::new());
            }
            if let Some(mut productive) = self.lexicons.productive_predicate(lemma)
                && productive.coarse_pos == forced_pos
            {
                productive.source = AnalysisSource::Forced;
                let mut analyses = vec![productive];
                if forced_pos == CoarsePos::Verb {
                    append_missing_forced_auxiliary_verb(lemma, &mut analyses);
                }
                return Ok(analyses);
            }
            if options.boundary == BoundaryPolicy::Smart
                && options.expand != ExpandMode::Literal
                && is_mecab_inflected_predicate_alias(stem, source_pos)
            {
                return Ok(Vec::new());
            }
            let predicate = PredicateEntry::new(
                lemma,
                predicate_pos,
                predicate_shape_alternation(lemma, forced_pos)
                    .unwrap_or(kfind_morph::LexicalAlternation::Regular),
            );
            let mut analyses = vec![Analysis {
                lemma: lemma.into(),
                coarse_pos: forced_pos,
                fine_pos: predicate_pos.fine(),
                morphology: Morphology::Predicate(predicate),
                source: AnalysisSource::Forced,
            }];
            if forced_pos == CoarsePos::Verb {
                append_missing_forced_auxiliary_verb(lemma, &mut analyses);
            }
            return Ok(analyses);
        }

        Ok(forced_non_predicates(lemma, forced_pos))
    }
}

fn append_missing_forced_noun_analyses(lemma: &str, analyses: &mut Vec<Analysis>) {
    for fine_pos in [
        FinePos::CommonNoun,
        FinePos::ProperNoun,
        FinePos::DependentNoun,
    ] {
        if analyses
            .iter()
            .all(|analysis| analysis.fine_pos != fine_pos)
        {
            analyses.push(forced_non_predicate_analysis(
                lemma,
                CoarsePos::Noun,
                fine_pos,
            ));
        }
    }
}

fn append_missing_forced_auxiliary_verb(lemma: &str, analyses: &mut Vec<Analysis>) {
    if analyses
        .iter()
        .any(|analysis| analysis.fine_pos == FinePos::AuxiliaryVerb)
    {
        return;
    }
    let Some(mut predicate) = analyses.iter().find_map(|analysis| {
        if analysis.fine_pos != FinePos::Verb {
            return None;
        }
        match &analysis.morphology {
            Morphology::Predicate(predicate) => Some(predicate.clone()),
            _ => None,
        }
    }) else {
        return;
    };
    predicate.pos = PredicatePos::AuxiliaryVerb;
    analyses.push(Analysis {
        lemma: lemma.into(),
        coarse_pos: CoarsePos::Verb,
        fine_pos: FinePos::AuxiliaryVerb,
        morphology: Morphology::Predicate(predicate),
        source: AnalysisSource::Forced,
    });
}

fn forced_non_predicates(lemma: &str, pos: CoarsePos) -> Vec<Analysis> {
    let fine_positions = match pos {
        CoarsePos::Noun => &[
            FinePos::CommonNoun,
            FinePos::ProperNoun,
            FinePos::DependentNoun,
        ][..],
        CoarsePos::Pronoun => &[FinePos::Pronoun],
        CoarsePos::Numeral => &[FinePos::Numeral],
        CoarsePos::Determiner => &[FinePos::Determiner],
        CoarsePos::Adverb => &[FinePos::GeneralAdverb],
        CoarsePos::Particle => &[FinePos::Particle],
        CoarsePos::Interjection => &[FinePos::Interjection],
        CoarsePos::Literal => &[FinePos::Literal],
        CoarsePos::Verb | CoarsePos::Adjective => unreachable!("predicate handled separately"),
    };
    fine_positions
        .iter()
        .copied()
        .map(|fine_pos| forced_non_predicate_analysis(lemma, pos, fine_pos))
        .collect()
}

fn forced_non_predicate_analysis(lemma: &str, pos: CoarsePos, fine_pos: FinePos) -> Analysis {
    Analysis {
        lemma: lemma.into(),
        coarse_pos: pos,
        fine_pos,
        morphology: match pos {
            CoarsePos::Noun | CoarsePos::Pronoun | CoarsePos::Numeral => {
                Morphology::Nominal(NominalMorphology::default())
            }
            CoarsePos::Particle => Morphology::Particle(ParticleMorphology {
                variants: vec![Box::<str>::from(lemma)].into_boxed_slice(),
                rule_id: None,
            }),
            CoarsePos::Determiner
            | CoarsePos::Adverb
            | CoarsePos::Interjection
            | CoarsePos::Literal => Morphology::Exact,
            CoarsePos::Verb | CoarsePos::Adjective => {
                unreachable!("predicate handled separately")
            }
        },
        source: AnalysisSource::Forced,
    }
}

fn exact_analysis(lemma: &str, pos: CoarsePos, source: AnalysisSource) -> Analysis {
    let fine_pos = match pos {
        CoarsePos::Noun => FinePos::CommonNoun,
        CoarsePos::Pronoun => FinePos::Pronoun,
        CoarsePos::Numeral => FinePos::Numeral,
        CoarsePos::Verb => FinePos::Verb,
        CoarsePos::Adjective => FinePos::Adjective,
        CoarsePos::Determiner => FinePos::Determiner,
        CoarsePos::Adverb => FinePos::GeneralAdverb,
        CoarsePos::Particle => FinePos::Particle,
        CoarsePos::Interjection => FinePos::Interjection,
        CoarsePos::Literal => FinePos::Literal,
    };
    Analysis {
        lemma: lemma.into(),
        coarse_pos: pos,
        fine_pos,
        morphology: Morphology::Exact,
        source,
    }
}

fn is_hangul_atom(value: &str) -> bool {
    !value.is_empty() && value.chars().all(|character| {
        matches!(
            character as u32,
            0x1100..=0x11ff | 0x3130..=0x318f | 0xa960..=0xa97f | 0xac00..=0xd7a3 | 0xd7b0..=0xd7ff
        )
    })
}
