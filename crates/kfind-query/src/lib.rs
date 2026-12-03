//! Query parsing, lexical analysis, and search-plan compilation.

mod analysis;
mod ast;
mod auxiliary;
mod compile;
mod error;
mod lexer;
mod lexicons;
mod options;
mod phrase;
mod plan;

pub use analysis::{
    Analysis, AnalysisSource, AnalyzeError, LexiconQueryAnalyzer, Morphology, NominalMorphology,
    NominalOverride, ParticleMorphology, QueryAnalyzer,
};
pub use ast::{DEFAULT_MAX_GAP, PhrasePolicy, QueryAst, QueryAtom, QueryComposition, QueryGraph};
pub use compile::{compile_literal_query, compile_query, is_coda_initial_ending};
pub use error::{
    CompileError, CompileErrorKind, PhraseJoinError, QueryError, QueryErrorKind, SourceSpan,
};
pub use lexer::parse_query;
pub use lexicons::Lexicons;
pub use options::{
    BoundaryPolicy, CompileOptionError, CompileOptionOverrides, CompileOptions,
    DEFAULT_MAX_ANALYSES_PER_ATOM, DEFAULT_MAX_ATOMS, DEFAULT_MAX_CONTINUATION_DEPTH,
    DEFAULT_MAX_MATCHER_BYTES, DEFAULT_MAX_PROGRAMS, DEFAULT_MAX_QUERY_SCALARS, ExpandMode,
    MAX_GROUPED_PATHS, NormalizationMode, PlanLimits, SearchMode,
};
pub use phrase::{PhraseMatch, RoutedMatch, join_phrase_spans};
pub use plan::{
    AtomPlan, BoundaryProof, CandidateConsumption, CandidateDecision, CandidateLeftContext,
    CandidateProgram, CoreMapping, Origin, QueryDiagnostic, QueryPlan, StructuralConstraint,
    VerifiedSpan,
};
