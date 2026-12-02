//! Build-time validation and compilation for kfind data files.

mod binary;
mod component;
mod copula;
mod error;
mod fixture;
mod lexicon;
mod mecab;
mod morphology;
mod predicate_frames;
mod rules;
mod tsv;
mod validation;

pub use binary::{
    ApprovedPosLexicon, DecodedPosLexicon, MAX_POS_LEXICON_BYTES, PosLexiconEntry, PosLexiconStats,
    collect_pos_entries, decode_pos_lexicon, encode_pos_lexicon,
};
pub use component::{
    COMPONENT_RESOURCE_SOURCE_DIGEST, COMPONENT_RESOURCE_VERSION, ComponentAnalysis,
    ComponentAnalysisRef, ComponentPart, ComponentPos, ComponentResource, ComponentResourceStats,
    MAX_COMPONENT_RESOURCE_BYTES, NominalRole, decode_component_resource,
    encode_component_resource, encode_component_resource_with_nominal_roles,
};
pub use copula::{
    COPULA_RA_SUFFIXES, COPULA_RAN, COPULA_REPORTING_AND_RO_ENDINGS, COPULA_STEM_ENDINGS,
    CopulaOmission, CopulaStemEnding, EndingSurface,
};
pub use error::{DataError, DataErrorKind, DataWarning, SourceLocation};
pub use fixture::{ExpectedMatch, FixturePos, MorphologyCase, parse_morphology_cases_tsv};
pub use lexicon::{
    DICTIONARY_ADVERBIAL_I_RULE_ID, DICTIONARY_CONJUGATION_RULE_ID,
    DICTIONARY_RELATED_ADVERB_RULE_ID, DICTIONARY_RELATED_NOMINAL_RULE_ID,
    DICTIONARY_VOICE_DERIVATION_RULE_ID, DataAlternation, DataFinePos, LexiconData, LexiconSources,
    ModifierRecord, NominalRecord, ParticleRecord, PredicateDerivation, PredicateRecord,
    SurfaceOverride, UserLexicon, UserNominalRecord, UserPredicateRecord,
    is_dictionary_surface_rule, parse_lexicons, parse_modifiers_tsv, parse_nominals_tsv,
    parse_particles_tsv, parse_predicates_tsv, parse_user_lexicon_toml,
};
pub use mecab::{
    MecabConnectionMatrix, MecabExtraction, MecabMorphologyEntry, MecabMorphologyExtraction,
    MecabSourceMorphologyEntry, MecabSourceMorphologyExtraction, corrected_mecab_predicate_pos,
    extract_mecab_ko_dic, extract_mecab_morphology, extract_mecab_source_morphology,
    has_superseded_mecab_predicate_pos, is_mecab_inflected_predicate_alias,
    parse_mecab_connection_matrix,
};
pub use morphology::{
    DecodedMorphologyResource, MorphologyAnalysis, MorphologyExpressionAlignment,
    MorphologyExpressionAlignmentKind, MorphologyExpressionComponent, MorphologyResourceStats,
    align_morphology_expression, decode_morphology_resource, encode_morphology_resource,
    morphology_pos_transitions, parse_sha256,
};
pub use predicate_frames::{
    FrameMarker, FramePattern, FrameSense, FrameSlot, FrameSourcePos, PredicateFrameError,
    PredicateFrames,
};
pub use rules::{
    AlternationRule, ContractionRule, DerivationRule, EndingCategory, EndingInitial, EndingRule,
    ParticleHost, ParticleRuleRole, ParticleSelection, ParticleTransitionRule, RuleSet,
    RuleSources, parse_rule_set,
};
pub use validation::{ValidatedData, load_data_dir, validate_data, validate_predicates};
include!("../../../data/rules/nikl-geondae-stems.rs");
include!("../../../data/rules/nikl-resultative-geora-stems.rs");
