use std::borrow::Cow;
use std::fmt;
use std::ops::{BitOr, BitOrAssign};
use std::sync::{Arc, OnceLock};

use kfind_data::{DataAlternation, DataFinePos, PredicateRecord};

use crate::predicate::GenerateError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CoarsePos {
    Noun,
    Pronoun,
    Numeral,
    Verb,
    Adjective,
    Determiner,
    Adverb,
    Particle,
    Interjection,
    Literal,
}

impl CoarsePos {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Noun => "noun",
            Self::Pronoun => "pronoun",
            Self::Numeral => "numeral",
            Self::Verb => "verb",
            Self::Adjective => "adjective",
            Self::Determiner => "determiner",
            Self::Adverb => "adverb",
            Self::Particle => "particle",
            Self::Interjection => "interjection",
            Self::Literal => "literal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FinePos {
    CommonNoun,
    ProperNoun,
    DependentNoun,
    Pronoun,
    Numeral,
    Verb,
    Adjective,
    AuxiliaryVerb,
    AuxiliaryAdjective,
    Copula,
    Determiner,
    GeneralAdverb,
    ConjunctiveAdverb,
    Particle,
    Interjection,
    Foreign,
    Number,
    Code,
    Literal,
}

impl FinePos {
    #[must_use]
    pub const fn coarse(self) -> CoarsePos {
        match self {
            Self::CommonNoun | Self::ProperNoun | Self::DependentNoun => CoarsePos::Noun,
            Self::Pronoun => CoarsePos::Pronoun,
            Self::Numeral | Self::Number => CoarsePos::Numeral,
            Self::Verb | Self::AuxiliaryVerb => CoarsePos::Verb,
            Self::Adjective | Self::AuxiliaryAdjective | Self::Copula => CoarsePos::Adjective,
            Self::Determiner => CoarsePos::Determiner,
            Self::GeneralAdverb | Self::ConjunctiveAdverb => CoarsePos::Adverb,
            Self::Particle => CoarsePos::Particle,
            Self::Interjection => CoarsePos::Interjection,
            Self::Foreign | Self::Code | Self::Literal => CoarsePos::Literal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PredicatePos {
    Verb,
    Adjective,
    AuxiliaryVerb,
    AuxiliaryAdjective,
    Copula,
}

impl PredicatePos {
    #[must_use]
    pub const fn from_data_fine_pos(pos: DataFinePos) -> Option<Self> {
        match pos {
            DataFinePos::Vv => Some(Self::Verb),
            DataFinePos::Va | DataFinePos::Vcn => Some(Self::Adjective),
            DataFinePos::Vx => Some(Self::AuxiliaryVerb),
            DataFinePos::Vcp => Some(Self::Copula),
            _ => None,
        }
    }

    #[must_use]
    pub const fn coarse(self) -> CoarsePos {
        match self {
            Self::Verb | Self::AuxiliaryVerb => CoarsePos::Verb,
            Self::Adjective | Self::AuxiliaryAdjective | Self::Copula => CoarsePos::Adjective,
        }
    }

    #[must_use]
    pub const fn fine(self) -> FinePos {
        match self {
            Self::Verb => FinePos::Verb,
            Self::Adjective => FinePos::Adjective,
            Self::AuxiliaryVerb => FinePos::AuxiliaryVerb,
            Self::AuxiliaryAdjective => FinePos::AuxiliaryAdjective,
            Self::Copula => FinePos::Copula,
        }
    }

    #[must_use]
    pub const fn is_action(self) -> bool {
        matches!(self, Self::Verb | Self::AuxiliaryVerb)
    }

    #[must_use]
    pub const fn execution(self) -> Self {
        match self {
            Self::AuxiliaryVerb => Self::Verb,
            Self::AuxiliaryAdjective => Self::Adjective,
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PredicatePosSet(u8);

impl PredicatePosSet {
    pub const EMPTY: Self = Self(0);

    #[must_use]
    pub const fn one(pos: PredicatePos) -> Self {
        Self(1 << pos as u8)
    }

    #[must_use]
    pub const fn contains(self, pos: PredicatePos) -> bool {
        self.0 & Self::one(pos).0 != 0
    }

    pub fn iter(self) -> impl Iterator<Item = PredicatePos> {
        [
            PredicatePos::Verb,
            PredicatePos::Adjective,
            PredicatePos::AuxiliaryVerb,
            PredicatePos::AuxiliaryAdjective,
            PredicatePos::Copula,
        ]
        .into_iter()
        .filter(move |pos| self.contains(*pos))
    }
}

impl BitOr for PredicatePosSet {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for PredicatePosSet {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LexicalAlternation {
    Regular,
    DToL,
    DropS,
    BToWa,
    BToWo,
    DropH,
    ReuDoubleL,
    Reo,
    Ha,
    UToEo,
    Copula,
    Suppletive,
    SurfaceOnly,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PredicateFlags(u16);

impl PredicateFlags {
    pub const NONE: Self = Self(0);
    pub const EU_DROP: Self = Self(1 << 0);
    pub const RIEUL_DROP: Self = Self(1 << 1);
    pub const ALLOW_UNCONTRACTED: Self = Self(1 << 2);
    pub const NO_I_EO_CONTRACTION: Self = Self(1 << 3);
    pub const NO_DECLARATIVE_CONTINUATION: Self = Self(1 << 4);
    pub const NO_PLAIN_PRESENT_NEUN: Self = Self(1 << 5);

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl BitOr for PredicateFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for PredicateFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RuleId(Cow<'static, str>);

impl RuleId {
    #[must_use]
    pub fn new(value: impl Into<Box<str>>) -> Self {
        Self(Cow::Owned(value.into().into_string()))
    }

    pub(crate) const fn from_static(value: &'static str) -> Self {
        Self(Cow::Borrowed(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Capacity of the string storage owned by this rule identifier.
    #[must_use]
    pub fn owned_capacity(&self) -> usize {
        match &self.0 {
            Cow::Borrowed(_) => 0,
            Cow::Owned(value) => value.capacity(),
        }
    }
}

impl From<&str> for RuleId {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for RuleId {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub analysis_index: u16,
    pub rule_path: Vec<RuleId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContinuationState {
    Terminal,
    AOrEo,
    Past,
    Future,
    Declarative,
    Eu,
    StemEnding,
    RieulFinal,
    BieupFinal,
    Prospective,
    NieunEnding,
    CompletedNieunEnding,
    Interrogative,
    CopulaRa,
    ReportEnding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PredicateStemClass {
    Vowel,
    Consonant,
    Rieul,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceOverride {
    pub surface: Box<str>,
    pub core_len: usize,
    pub continuation: ContinuationState,
    pub rule_id: RuleId,
}

type SharedGenerated<T> = Arc<OnceLock<Result<Box<[T]>, GenerateError>>>;

#[derive(Clone)]
pub struct PredicateDerivation {
    pub target_lemma: Box<str>,
    pub target_pos: PredicatePos,
    pub rule_id: RuleId,
    pub(crate) branches: SharedGenerated<SurfaceBranchSpec>,
    pub(crate) fallback_stems: SharedGenerated<(SurfaceBranchSpec, PredicateStemClass)>,
}

impl PredicateDerivation {
    #[must_use]
    pub fn new(
        target_lemma: impl Into<Box<str>>,
        target_pos: PredicatePos,
        rule_id: RuleId,
    ) -> Self {
        Self {
            target_lemma: target_lemma.into(),
            target_pos,
            rule_id,
            branches: Arc::new(OnceLock::new()),
            fallback_stems: Arc::new(OnceLock::new()),
        }
    }
}

impl fmt::Debug for PredicateDerivation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PredicateDerivation")
            .field("target_lemma", &self.target_lemma)
            .field("target_pos", &self.target_pos)
            .field("rule_id", &self.rule_id)
            .finish_non_exhaustive()
    }
}

impl PartialEq for PredicateDerivation {
    fn eq(&self, other: &Self) -> bool {
        self.target_lemma == other.target_lemma
            && self.target_pos == other.target_pos
            && self.rule_id == other.rule_id
    }
}

impl Eq for PredicateDerivation {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredicateEntry {
    pub lemma: Box<str>,
    pub pos: PredicatePos,
    pub alternation: LexicalAlternation,
    pub flags: PredicateFlags,
    pub overrides: Box<[SurfaceOverride]>,
    pub derivations: Box<[PredicateDerivation]>,
}

impl PredicateEntry {
    #[must_use]
    pub fn from_lexicon_record(record: &PredicateRecord) -> Option<Self> {
        let pos = if record.pos == DataFinePos::Vx && record.flags.contains("AUXILIARY_ADJECTIVE") {
            PredicatePos::AuxiliaryAdjective
        } else {
            PredicatePos::from_data_fine_pos(record.pos)?
        };
        let flags = record
            .flags
            .iter()
            .fold(PredicateFlags::NONE, |flags, flag| {
                flags
                    | match flag.as_str() {
                        "EU_DROP" => PredicateFlags::EU_DROP,
                        "RIEUL_DROP" => PredicateFlags::RIEUL_DROP,
                        "NO_I_EO_CONTRACTION" => PredicateFlags::NO_I_EO_CONTRACTION,
                        "NO_DECLARATIVE_CONTINUATION" => {
                            PredicateFlags::NO_DECLARATIVE_CONTINUATION
                        }
                        _ => PredicateFlags::NONE,
                    }
            });
        let overrides = record
            .overrides
            .iter()
            .map(|entry| SurfaceOverride {
                surface: entry.surface.clone().into_boxed_str(),
                core_len: entry.surface.len(),
                continuation: match (record.pos, entry.rule_id.as_str()) {
                    (DataFinePos::Vcn, "ending.connective-ra") => ContinuationState::CopulaRa,
                    (_, "ending.past") => ContinuationState::Past,
                    _ => ContinuationState::Terminal,
                },
                rule_id: RuleId::from(entry.rule_id.clone()),
            })
            .collect();
        let derivations = record
            .derivations
            .iter()
            .map(|entry| {
                PredicateDerivation::new(
                    entry.target_lemma.clone(),
                    pos,
                    RuleId::from(entry.rule_id.clone()),
                )
            })
            .collect();
        Some(Self {
            lemma: record.lemma.clone().into_boxed_str(),
            pos,
            alternation: data_alternation(record.alternation),
            flags,
            overrides,
            derivations,
        })
    }

    #[must_use]
    pub fn new(
        lemma: impl Into<Box<str>>,
        pos: PredicatePos,
        alternation: LexicalAlternation,
    ) -> Self {
        Self {
            lemma: lemma.into(),
            pos,
            alternation,
            flags: PredicateFlags::NONE,
            overrides: Box::new([]),
            derivations: Box::new([]),
        }
    }
}

fn data_alternation(value: DataAlternation) -> LexicalAlternation {
    match value {
        DataAlternation::Regular => LexicalAlternation::Regular,
        DataAlternation::DToL => LexicalAlternation::DToL,
        DataAlternation::DropS => LexicalAlternation::DropS,
        DataAlternation::BToWa => LexicalAlternation::BToWa,
        DataAlternation::BToWo => LexicalAlternation::BToWo,
        DataAlternation::DropH => LexicalAlternation::DropH,
        DataAlternation::ReuDoubleL => LexicalAlternation::ReuDoubleL,
        DataAlternation::Reo => LexicalAlternation::Reo,
        DataAlternation::Ha => LexicalAlternation::Ha,
        DataAlternation::UToEo => LexicalAlternation::UToEo,
        DataAlternation::Copula => LexicalAlternation::Copula,
        DataAlternation::Suppletive => LexicalAlternation::Suppletive,
        DataAlternation::SurfaceOnly => LexicalAlternation::SurfaceOnly,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceBranchSpec {
    pub anchor: Box<str>,
    pub core_len: usize,
    pub continuation: ContinuationState,
    pub rule_path: Vec<RuleId>,
    pub pos: PredicatePos,
    pub alternation: LexicalAlternation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EndingCategory {
    Prefinal,
    Final,
    Connective,
    Adverbial,
    Adnominal,
    Nominalizer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EndingInitial {
    Consonant,
    AOrEo,
    Eu,
    AttachNieun,
    AttachRieul,
    AttachBieup,
    Other,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct MorphFeatureMask(u16);

impl MorphFeatureMask {
    pub const NONE: Self = Self(0);
    pub const ACTION: Self = Self(1 << 0);
    pub const DESCRIPTIVE: Self = Self(1 << 1);
    pub const COPULA: Self = Self(1 << 2);
    pub const VOWEL_FINAL: Self = Self(1 << 3);
    pub const CONSONANT_FINAL: Self = Self(1 << 4);
    pub const RIEUL_FINAL: Self = Self(1 << 5);
    pub const LIGHT_VOWEL: Self = Self(1 << 6);
    pub const DARK_VOWEL: Self = Self(1 << 7);
    pub const SPECIAL_HA: Self = Self(1 << 8);
    pub const SPECIAL_I: Self = Self(1 << 9);
    pub const SPECIAL_ANI: Self = Self(1 << 10);
    pub const SPECIAL_O: Self = Self(1 << 11);
    pub const SPECIAL_ITDA: Self = Self(1 << 12);

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl BitOr for MorphFeatureMask {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndingSpec {
    pub id: RuleId,
    pub category: EndingCategory,
    pub initial: EndingInitial,
    pub surface: Box<str>,
    pub required: MorphFeatureMask,
    pub forbidden: MorphFeatureMask,
    pub continuation: ContinuationState,
    pub terminal: bool,
}
