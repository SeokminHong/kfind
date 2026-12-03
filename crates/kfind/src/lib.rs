//! In-memory Korean lemma and inflection matching.
//!
//! [`Engine`] owns reusable lexicon state. Use [`Engine::compile`] to prepare
//! a [`SearchMatcher`] that can search any number of UTF-8 sources.

pub mod expert;
mod structured;
pub use structured::{
    ScopedSearchResult, SearchCompileError, SearchEnumeration, SearchMatcher, SearchMode,
    SearchPolicyError, SearchProgress, SearchQueryOptions, SourceOptions,
};

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use kfind_data::{COMPONENT_RESOURCE_SOURCE_DIGEST, ComponentResource, decode_component_resource};
use kfind_matcher::MorphMatcher;
use kfind_query::{LexiconQueryAnalyzer, QueryPlan, compile_literal_query, compile_query};

#[cfg(feature = "contextual-evidence")]
use expert::ContextualMatcher;
use expert::MorphologyMatcher as Matcher;
#[cfg(feature = "robust")]
use expert::{RobustMatcher, RobustnessPolicy};
pub use kfind_data::{
    DataError, DataErrorKind, PredicateFrameError, PredicateFrames, SourceLocation,
};
#[cfg(feature = "contextual-evidence")]
pub use kfind_matcher::structured::ProjectedConstruction;
pub use kfind_matcher::structured::{
    AtomFragments, InputFormat, InputScope, LogicalRegion, PrecisionProfile, ProjectedAlternative,
    ProjectedAnalysis, ProjectedMatch, ProjectedPrecision, ProjectedRecovery, SourceMapping,
    UnknownInputFormat,
};
pub use kfind_matcher::{
    AnchorBuildError, CandidateExpr, CandidatePlan, MatchLimitExceeded, MorphMatcherBuildError,
    SearchDiagnostics, SearchStatus,
};
#[cfg(feature = "contextual-evidence")]
pub use kfind_matcher::{
    ContextualAlternative, ContextualClauseArgument, ContextualCompoundPredicate,
    ContextualConstructionEvidence, ContextualConstructionMatch, ContextualConstructionRequirement,
    ContextualConstructionSupport, ContextualDisposition, ContextualMatch,
    ContextualPredicateEnding, ContextualQueryError, ContextualSummary,
};
pub use kfind_morph::{CoarsePos, GenerateError, LexicalAlternation, RuleId};
use kfind_query::Lexicons;
pub use kfind_query::{
    Analysis, AnalysisSource, AnalyzeError, BoundaryPolicy, CompileError, CompileErrorKind,
    CompileOptionError, CompileOptionOverrides, CompileOptions, ExpandMode, NormalizationMode,
    Origin, PhraseMatch, PhrasePolicy, PlanLimits, QueryError, QueryErrorKind, RoutedMatch,
    SourceSpan, VerifiedSpan,
};

/// Optional dictionary resources that define an engine's analysis profile.
#[derive(Clone, Debug, Default)]
pub struct ResourceBundle<'a> {
    /// Encoded full POS lexicon bytes.
    pub full_pos: Option<&'a [u8]>,
    /// UTF-8 enriched predicate metadata in the project TSV format.
    pub enriched_predicates: Option<&'a str>,
    /// Encoded compact component resource bytes.
    pub component: Option<Vec<u8>>,
}

/// Reusable lexicon and query-analysis state.
#[derive(Clone, Debug)]
pub struct Engine {
    analyzer: LexiconQueryAnalyzer,
    component_resource: Option<Arc<ComponentResource>>,
    predicate_frames: Option<Arc<PredicateFrames>>,
}

impl Engine {
    /// Creates an engine with the embedded core lexicon.
    pub fn new() -> Result<Self, DataError> {
        Self::with_resources(ResourceBundle::default())
    }

    /// Creates an engine from one validated dictionary-resource profile.
    pub fn with_resources(resources: ResourceBundle<'_>) -> Result<Self, DataError> {
        let mut lexicons = Lexicons::embedded_with(resources.full_pos, None)?;
        if let Some(enriched_predicates) = resources.enriched_predicates {
            lexicons
                .load_enriched_predicates("enriched predicate resource", enriched_predicates)?;
        }
        match resources.component {
            Some(component) => Self::from_lexicons_with_component(lexicons, component),
            None => Ok(Self::from_lexicons(lexicons)),
        }
    }

    /// Creates an engine with embedded data and a component resource.
    pub fn with_component_resource(
        component_resource: impl Into<Vec<u8>>,
    ) -> Result<Self, DataError> {
        Self::with_resources(ResourceBundle {
            component: Some(component_resource.into()),
            ..ResourceBundle::default()
        })
    }

    /// Creates an engine with embedded data and a full POS lexicon.
    pub fn with_full_pos(full_pos: &[u8]) -> Result<Self, DataError> {
        Self::with_resources(ResourceBundle {
            full_pos: Some(full_pos),
            ..ResourceBundle::default()
        })
    }

    /// Creates an engine with embedded data, a full POS lexicon, and a component resource.
    pub fn with_full_pos_and_component(
        full_pos: &[u8],
        component_resource: impl Into<Vec<u8>>,
    ) -> Result<Self, DataError> {
        Self::with_resources(ResourceBundle {
            full_pos: Some(full_pos),
            component: Some(component_resource.into()),
            ..ResourceBundle::default()
        })
    }

    /// Creates an engine from caller-configured lexicons.
    #[must_use]
    fn from_lexicons(lexicons: Lexicons) -> Self {
        Self {
            analyzer: LexiconQueryAnalyzer::new(Arc::new(lexicons)),
            component_resource: None,
            predicate_frames: None,
        }
    }

    /// Creates an engine from caller-configured lexicons and a component resource.
    fn from_lexicons_with_component(
        lexicons: Lexicons,
        component_resource: impl Into<Vec<u8>>,
    ) -> Result<Self, DataError> {
        Ok(Self {
            analyzer: LexiconQueryAnalyzer::new(Arc::new(lexicons)),
            component_resource: Some(decode_component(component_resource)?),
            predicate_frames: None,
        })
    }

    /// Validates and installs a component resource for subsequent smart queries.
    pub fn load_component_resource(
        &mut self,
        component_resource: impl Into<Vec<u8>>,
    ) -> Result<(), DataError> {
        let component_resource = decode_component(component_resource)?;
        self.component_resource = Some(component_resource);
        Ok(())
    }

    /// Validates and installs predicate frames for subsequently compiled Precise searches.
    pub fn load_predicate_frames(&mut self, bytes: &[u8]) -> Result<(), PredicateFrameError> {
        self.predicate_frames = Some(Arc::new(PredicateFrames::decode(bytes)?));
        Ok(())
    }

    /// Reports whether newly compiled Precise searches can use predicate frames.
    #[must_use]
    pub fn predicate_frames_loaded(&self) -> bool {
        self.predicate_frames.is_some()
    }

    /// Reports whether this engine includes the optional full POS lexicon.
    #[must_use]
    pub fn full_pos_loaded(&self) -> bool {
        self.analyzer.lexicons().full_pos_loaded()
    }

    /// Validates and installs Full POS data for subsequently compiled queries.
    pub fn load_full_pos(&mut self, bytes: &[u8]) -> Result<(), DataError> {
        self.analyzer.load_full_pos(bytes)
    }

    /// Validates and installs predicate metadata for subsequently compiled queries.
    pub fn load_enriched_predicates(&mut self, input: &str) -> Result<(), DataError> {
        self.analyzer.load_enriched_predicates(input)
    }

    /// Reports whether this engine includes enriched predicate metadata.
    #[must_use]
    pub fn enriched_predicates_loaded(&self) -> bool {
        self.analyzer.lexicons().enriched_predicates_loaded()
    }

    /// Reports whether this engine includes the optional component resource.
    #[must_use]
    pub fn component_resource_loaded(&self) -> bool {
        self.component_resource.is_some()
    }

    /// Compiles a query into a matcher that can be reused across inputs.
    pub(crate) fn compile_morphology(
        &self,
        query: &str,
        options: &CompileOptions,
    ) -> Result<Matcher, CompileMatcherError> {
        self.compile_plan(Arc::new(compile_query(query, options, &self.analyzer)?))
            .map(Matcher::from)
    }

    fn compile_plan(&self, plan: Arc<QueryPlan>) -> Result<MorphMatcher, CompileMatcherError> {
        let requires_component = plan.requires_component_resource();
        let matcher = match &self.component_resource {
            Some(resource) if requires_component || plan.has_optional_component_programs() => {
                MorphMatcher::with_component_resource(plan, Arc::clone(resource))
            }
            _ if requires_component => return Err(CompileMatcherError::ComponentResourceRequired),
            _ => MorphMatcher::new(plan),
        }?;
        Ok(matcher)
    }

    /// Compiles a physical substring. Whitespace and query syntax are ordinary characters.
    pub(crate) fn compile_literal(&self, text: &str) -> Result<Matcher, CompileMatcherError> {
        let plan = compile_literal_query(text, &self.analyzer)?;
        Ok(Matcher::from(MorphMatcher::new(Arc::new(plan))?))
    }

    /// Compiles a query with optional, experimental source recovery.
    #[cfg(feature = "robust")]
    pub(crate) fn compile_robust(
        &self,
        query: &str,
        options: &CompileOptions,
        policy: RobustnessPolicy,
    ) -> Result<RobustMatcher, CompileMatcherError> {
        let matcher = self.compile_morphology(query, options)?;
        Ok(RobustMatcher::new(
            matcher.inner,
            policy,
            self.component_resource.clone(),
        ))
    }

    /// Compiles a Smart query for optional, source-derived contextual evidence.
    #[cfg(feature = "contextual-evidence")]
    pub(crate) fn compile_contextual(
        &self,
        query: &str,
        options: &CompileOptions,
    ) -> Result<ContextualMatcher, CompileMatcherError> {
        let matcher = self.compile_morphology(query, options)?;
        let resolver = self
            .component_resource
            .as_ref()
            .map(|resource| kfind_morph::ConstraintResolver::new(Arc::clone(resource)));
        Ok(ContextualMatcher { matcher, resolver })
    }
}

#[cfg(feature = "contextual-evidence")]
impl ContextualMatcher {
    pub fn find_all(
        &self,
        text: &str,
        frames: Option<&PredicateFrames>,
    ) -> Result<Vec<ContextualMatch>, ContextualQueryError> {
        self.matcher
            .inner
            .find_all_with_contextual_evidence(text, self.resolver.as_ref(), frames)
    }

    /// Returns detailed evidence together with the witness of a structural decision.
    pub fn find_all_with_construction(
        &self,
        text: &str,
        frames: Option<&PredicateFrames>,
    ) -> Result<Vec<ContextualConstructionMatch>, ContextualQueryError> {
        self.matcher.inner.find_all_with_contextual_construction(
            text,
            self.resolver.as_ref(),
            frames,
        )
    }

    /// Returns match ranges and contextual decisions without detailed evidence.
    pub fn find_all_summary(
        &self,
        text: &str,
        frames: Option<&PredicateFrames>,
    ) -> Result<Vec<ContextualSummary>, ContextualQueryError> {
        self.matcher
            .inner
            .find_all_with_contextual_summary(text, self.resolver.as_ref(), frames)
    }

    /// Returns Smart matches retained by contextual precision.
    pub fn find_all_precision(
        &self,
        text: &str,
        frames: &PredicateFrames,
    ) -> Result<Vec<PhraseMatch>, ContextualQueryError> {
        self.matcher
            .inner
            .find_all_with_contextual_precision(text, self.resolver.as_ref(), frames)
    }

    /// Returns matches retained by syntax precision without predicate frames.
    pub fn find_all_syntax_precision(
        &self,
        text: &str,
    ) -> Result<Vec<PhraseMatch>, ContextualQueryError> {
        self.matcher
            .inner
            .find_all_with_syntax_precision(text, self.resolver.as_ref())
    }

    pub(crate) fn matcher(&self) -> &Matcher {
        &self.matcher
    }
}

impl Matcher {
    /// Derives a backend-independent filter for selecting documents to verify.
    #[must_use]
    pub fn candidate_plan(&self) -> CandidatePlan<'_> {
        self.inner.candidate_plan()
    }

    /// Finds the next match at or after an absolute byte offset.
    #[must_use]
    pub fn find_at(&self, input: &[u8], at: usize) -> Option<PhraseMatch> {
        self.inner.find_at_with_meta(input, at)
    }

    /// Finds the next match and its chosen query atoms.
    #[must_use]
    pub fn find_at_with_route(&self, input: &[u8], at: usize) -> Option<RoutedMatch> {
        self.inner.find_at_with_route(input, at)
    }

    /// Finds all non-overlapping matches with morphology provenance.
    #[must_use]
    pub fn find_all(&self, input: &[u8]) -> Vec<PhraseMatch> {
        self.inner.find_all_with_meta(input)
    }

    /// Finds all non-overlapping matches with the chosen query atoms.
    #[must_use]
    pub fn find_all_with_routes(&self, input: &[u8]) -> Vec<RoutedMatch> {
        self.inner
            .find_all_with_route_limit_and_diagnostics(
                input,
                usize::MAX,
                &SearchDiagnostics::default(),
            )
            .expect("a match vector cannot exceed usize::MAX entries")
    }

    /// Collects bounded matches and their chosen query atoms.
    pub fn find_all_with_routes_limit(
        &self,
        input: &[u8],
        max_matches: usize,
    ) -> Result<Vec<RoutedMatch>, MatchLimitExceeded> {
        self.find_all_with_routes_limit_and_diagnostics(
            input,
            max_matches,
            &SearchDiagnostics::default(),
        )
    }

    /// Collects bounded routed matches and records structural verification diagnostics.
    pub fn find_all_with_routes_limit_and_diagnostics(
        &self,
        input: &[u8],
        max_matches: usize,
        diagnostics: &SearchDiagnostics,
    ) -> Result<Vec<RoutedMatch>, MatchLimitExceeded> {
        self.inner
            .find_all_with_route_limit_and_diagnostics(input, max_matches, diagnostics)
    }

    /// Collects routed matches and structural verification diagnostics.
    #[must_use]
    pub fn find_all_with_routes_with_diagnostics(
        &self,
        input: &[u8],
        diagnostics: &SearchDiagnostics,
    ) -> Vec<RoutedMatch> {
        self.find_all_with_routes_limit_and_diagnostics(input, usize::MAX, diagnostics)
            .expect("a match vector cannot exceed usize::MAX entries")
    }

    /// Collects up to `max_matches` non-overlapping matches.
    ///
    /// Returns an error if another match exists beyond the limit.
    pub fn find_all_limit(
        &self,
        input: &[u8],
        max_matches: usize,
    ) -> Result<Vec<PhraseMatch>, MatchLimitExceeded> {
        self.inner.find_all_with_meta_limit(input, max_matches)
    }

    /// Finds all matches and accumulates unavailable structural verification in this scope.
    #[must_use]
    pub fn find_all_with_diagnostics(
        &self,
        input: &[u8],
        diagnostics: &SearchDiagnostics,
    ) -> Vec<PhraseMatch> {
        self.inner
            .find_all_with_meta_limit_and_diagnostics(input, usize::MAX, diagnostics)
            .expect("a match vector cannot exceed usize::MAX entries")
    }
}

impl From<MorphMatcher> for Matcher {
    fn from(inner: MorphMatcher) -> Self {
        Self {
            inner: Arc::new(inner),
        }
    }
}

/// Failure to compile a query plan or construct its anchor matcher.
#[derive(Debug)]
pub enum CompileMatcherError {
    Compile(CompileError),
    ComponentResourceRequired,
    Matcher(MorphMatcherBuildError),
}

impl Display for CompileMatcherError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Compile(error) => Display::fmt(error, formatter),
            Self::ComponentResourceRequired => {
                formatter.write_str("component resource is required for this smart query")
            }
            Self::Matcher(error) => Display::fmt(error, formatter),
        }
    }
}

impl Error for CompileMatcherError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Compile(error) => Some(error),
            Self::ComponentResourceRequired => None,
            Self::Matcher(error) => Some(error),
        }
    }
}

impl From<CompileError> for CompileMatcherError {
    fn from(error: CompileError) -> Self {
        Self::Compile(error)
    }
}

impl From<MorphMatcherBuildError> for CompileMatcherError {
    fn from(error: MorphMatcherBuildError) -> Self {
        Self::Matcher(error)
    }
}

fn decode_component(
    component_resource: impl Into<Vec<u8>>,
) -> Result<Arc<ComponentResource>, DataError> {
    decode_component_resource(
        "component resource",
        component_resource.into(),
        &COMPONENT_RESOURCE_SOURCE_DIGEST,
    )
    .map(Arc::new)
}

#[cfg(test)]
mod tests {
    mod candidate_retrieval;
    #[cfg(feature = "robust")]
    mod robust_search;
    mod structured_search;
    use kfind_data::{
        DataFinePos, LexiconData, MecabSourceMorphologyEntry, ModifierRecord, NominalRecord,
        collect_pos_entries, encode_component_resource, encode_pos_lexicon,
    };

    use super::*;

    #[test]
    fn embedded_engine_compiles_and_reuses_a_matcher() {
        let engine = test_engine();
        let matcher = engine
            .compile_morphology("걷다", &CompileOptions::default())
            .unwrap();
        let text = "길을 걸어 갔다. 다시 걸었다.";

        let matches = matcher.find_all(text.as_bytes());

        assert_eq!(matches.len(), 2);
        assert_eq!(&text[matches[0].span.clone()], "걸어");
        assert_eq!(&text[matches[1].span.clone()], "걸었다");
        assert!(
            matches
                .iter()
                .all(|matched| { matched.atoms.iter().all(|atom| !atom.origins.is_empty()) })
        );
    }

    #[test]
    fn find_at_uses_an_absolute_byte_offset() {
        let engine = test_engine();
        let matcher = engine
            .compile_morphology("걷다", &CompileOptions::default())
            .unwrap();
        let text = "걸었다. 걸었다.";
        let second_start = "걸었다. ".len();

        let matched = matcher.find_at(text.as_bytes(), second_start).unwrap();

        assert_eq!(matched.span.start, second_start);
        assert_eq!(&text[matched.span], "걸었다");
    }

    #[test]
    fn grouped_alternatives_select_each_path_and_report_query_atoms() {
        let engine = test_engine();
        let options = CompileOptions {
            expand: ExpandMode::Literal,
            boundary: BoundaryPolicy::Token,
            phrase: PhrasePolicy { max_gap: 1 },
            ..CompileOptions::default()
        };
        let matcher = engine
            .compile_morphology("(사과 | 배) (가격 | 품질)", &options)
            .unwrap();
        let text = "사과 가격 배 품질 사과 품질 배 가격";
        let matches = matcher.find_all_with_routes(text.as_bytes());

        assert_eq!(matches.len(), 4);
        assert_eq!(
            matches
                .iter()
                .map(|route| route.query_atom_indices.as_slice())
                .collect::<Vec<_>>(),
            [vec![0, 2], vec![1, 3], vec![0, 3], vec![1, 2]]
        );
        assert_eq!(&text[matches[1].matched.span.clone()], "배 품질");
        assert_eq!(matcher.find_all(text.as_bytes()).len(), 4);
    }

    #[test]
    fn advanced_phrase_preserves_raw_ranges_across_batches() {
        let mut engine = test_engine();
        engine
            .load_component_resource(component_resource())
            .unwrap();
        let matcher = engine
            .compile(
                "n:사용자 n:사용자",
                SearchQueryOptions {
                    fuzzy: true,
                    ..SearchQueryOptions::default()
                },
            )
            .unwrap();
        let hit = "사용자가 사용자가";
        let mut source = format!("{hit}.\n{}", "x\n".repeat(32_768));
        source.push_str("사용자가\n사용자가\n");
        let last = source.len();
        source.push_str(hit);
        let raw = SourceOptions {
            scope: InputScope::Raw,
            ..SourceOptions::default()
        };
        let all = matcher.search(&source, raw);
        assert_eq!(
            all.matches
                .iter()
                .map(|hit| hit.routed.matched.span.clone())
                .collect::<Vec<_>>(),
            [0..hit.len(), last..last + hit.len()]
        );
        let first = matcher.search(
            &source,
            SourceOptions {
                limit: Some(1),
                ..raw
            },
        );
        assert_eq!(first.matches, all.matches[..1]);
        let auto = SourceOptions {
            scope: InputScope::Auto,
            ..raw
        };
        let auto_all = matcher.search(&source, auto);
        assert_eq!(auto_all.matches, all.matches);
        assert_eq!(auto_all.progress, all.progress);
        let auto_first = matcher.search_first(&source, auto);
        assert_eq!(auto_first.matches, first.matches);
        assert_eq!(auto_first.progress, first.progress);
    }

    #[test]
    fn phrase_alternatives_and_nested_groups_keep_one_result_per_span() {
        let engine = test_engine();
        let options = CompileOptions {
            expand: ExpandMode::Literal,
            boundary: BoundaryPolicy::Token,
            phrase: PhrasePolicy { max_gap: 1 },
            ..CompileOptions::default()
        };
        let matcher = engine
            .compile_morphology("(사과 가격 | (배 | 배) 품질)", &options)
            .unwrap();
        let text = "사과 가격 배 품질";
        let routed = matcher.find_all_with_routes(text.as_bytes());
        assert_eq!(routed.len(), 2);
        assert_eq!(routed[0].query_atom_indices, [0, 1]);
        assert_eq!(routed[1].query_atom_indices, [2, 4]);
        assert_eq!(&text[routed[1].matched.span.clone()], "배 품질");
    }

    #[test]
    fn invalid_full_pos_data_fails_during_engine_creation() {
        let error = Engine::with_full_pos(b"not a lexicon").unwrap_err();

        assert!(error.to_string().contains("binary"));
    }

    #[test]
    fn invalid_component_data_fails_during_engine_creation() {
        let error =
            Engine::with_component_resource(b"not a component resource".as_slice()).unwrap_err();

        assert!(error.to_string().contains("component resource"));
    }

    #[test]
    fn resource_bundle_initializes_every_dictionary_layer() {
        let full_pos = encode_pos_lexicon(&collect_pos_entries(&LexiconData {
            nominals: vec![NominalRecord {
                lemma: "대규모사전".to_owned(),
                pos: DataFinePos::Nng,
                flags: Default::default(),
                overrides: Vec::new(),
            }],
            ..LexiconData::default()
        }))
        .unwrap();
        let enriched = concat!(
            "lemma\tpos\talternation\tflags\toverrides\n",
            "가깝다\tVA\tBToWo\t\t\n",
        );

        let engine = Engine::with_resources(ResourceBundle {
            full_pos: Some(&full_pos),
            enriched_predicates: Some(enriched),
            component: Some(component_resource()),
        })
        .unwrap();

        assert!(engine.full_pos_loaded());
        assert!(engine.enriched_predicates_loaded());
        assert!(engine.component_resource_loaded());

        let matcher = engine
            .compile_morphology(
                "가깝다",
                &CompileOptions {
                    boundary: BoundaryPolicy::Any,
                    ..CompileOptions::default()
                },
            )
            .unwrap();
        assert_eq!(matcher.find_all("더 가까워졌다".as_bytes()).len(), 1);
    }

    #[test]
    fn invalid_enriched_predicates_fail_during_engine_creation() {
        let error = Engine::with_resources(ResourceBundle {
            enriched_predicates: Some("lemma\tpos\naltered\tVV\n"),
            ..ResourceBundle::default()
        })
        .unwrap_err();

        assert!(error.to_string().contains("enriched predicate resource"));
    }

    #[test]
    fn lexical_nominal_derivation_uses_noun_boundaries_and_preserves_inflection() {
        let enriched = concat!(
            "lemma\tpos\talternation\tflags\toverrides\n",
            "울다\tVV\tSurfaceOnly\t\tlexical.dictionary-related-nominal=울음\n",
            "얼다\tVV\tSurfaceOnly\t\tlexical.dictionary-related-nominal=얼음\n",
        );
        let component = encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[
                component_entry("울음", "NNG"),
                component_entry("얼음", "NNG"),
                component_entry("을", "JKO"),
            ],
        )
        .unwrap();
        let engine = Engine::with_resources(ResourceBundle {
            enriched_predicates: Some(enriched),
            component: Some(component),
            ..ResourceBundle::default()
        })
        .unwrap();

        for (query, text, productive, derived) in [
            (
                "울다",
                "밤새 욺을 적었다. 아이의 울음을 들었다. 보름을 기다렸다.",
                "욺을",
                "울음을",
            ),
            (
                "얼다",
                "물이 얾을 확인했다. 투명한 얼음을 깨뜨렸다. 얼룩을 닦았다.",
                "얾을",
                "얼음을",
            ),
        ] {
            for pos in [None, Some(CoarsePos::Verb)] {
                for expand in [ExpandMode::Inflection, ExpandMode::Derivation] {
                    let matcher = engine
                        .compile_morphology(
                            query,
                            &CompileOptions {
                                expand,
                                global_pos: pos,
                                normalization: NormalizationMode::Canonical,
                                ..CompileOptions::default()
                            },
                        )
                        .unwrap();
                    let expected = [productive]
                        .into_iter()
                        .chain((expand == ExpandMode::Derivation).then_some(derived));
                    let actual = matcher
                        .find_all(text.as_bytes())
                        .into_iter()
                        .map(|matched| &text[matched.span]);
                    assert!(actual.eq(expected), "{query}, {pos:?}, {expand:?}");
                }
            }
        }
    }

    #[test]
    fn invalid_query_preserves_the_compile_error() {
        let engine = test_engine();
        let error = engine
            .compile_morphology("", &CompileOptions::default())
            .unwrap_err();

        assert!(matches!(error, CompileMatcherError::Compile(_)));
    }

    #[test]
    fn component_smart_query_requires_explicit_initialization() {
        let mut engine = Engine::new().unwrap();
        let options = CompileOptions::resolve(CompileOptionOverrides {
            pos: Some(CoarsePos::Noun),
            ..CompileOptionOverrides::default()
        })
        .unwrap();

        let error = engine.compile_morphology("권한", &options).unwrap_err();

        assert!(matches!(
            error,
            CompileMatcherError::ComponentResourceRequired
        ));

        engine
            .load_component_resource(component_resource())
            .unwrap();
        let matcher = engine.compile_morphology("권한", &options).unwrap();
        assert_eq!(matcher.find_all("권한".as_bytes()).len(), 1);
    }

    #[test]
    fn smart_adverbs_require_structural_initialization() {
        let engine = Engine::new().unwrap();

        for query in ["adv:빨리", "adv:매우"] {
            assert!(matches!(
                engine.compile_morphology(query, &CompileOptions::default()),
                Err(CompileMatcherError::ComponentResourceRequired)
            ));
        }
    }

    #[test]
    fn smart_copula_rejects_a_non_predicate_whole_token_without_changing_any() {
        let without_component = Engine::new().unwrap();
        let error = without_component
            .compile_morphology("이다", &CompileOptions::default())
            .unwrap_err();
        assert!(matches!(
            error,
            CompileMatcherError::ComponentResourceRequired
        ));

        let with_component = Engine::with_component_resource(component_resource()).unwrap();
        let smart = with_component
            .compile_morphology("이다", &CompileOptions::default())
            .unwrap();
        assert!(smart.find_all("매일".as_bytes()).is_empty());
        assert!(smart.find_all("그건 매일 수도 있어".as_bytes()).is_empty());
        assert_eq!(smart.find_all("학생일 수도 있어".as_bytes()).len(), 1);

        let any = without_component
            .compile_morphology(
                "이다",
                &CompileOptions {
                    boundary: BoundaryPolicy::Any,
                    ..CompileOptions::default()
                },
            )
            .unwrap();
        assert_eq!(any.find_all("매일".as_bytes()).len(), 1);
    }

    #[test]
    fn any_matches_omitted_copula_when_a_component_resource_is_installed() {
        let options = CompileOptions {
            boundary: BoundaryPolicy::Any,
            ..CompileOptions::default()
        };
        let input = "그는 의사야.".as_bytes();
        for (engine, expect_whole) in [
            (Engine::new().unwrap(), false),
            (
                Engine::with_component_resource(component_resource()).unwrap(),
                true,
            ),
        ] {
            let matcher = engine.compile_morphology("이다", &options).unwrap();
            assert_eq!(
                matcher
                    .find_all(input)
                    .iter()
                    .any(|hit| &input[hit.span.clone()] == "의사야".as_bytes()),
                expect_whole,
            );
        }
    }

    #[test]
    fn any_verifies_attributive_pronoun_contraction_with_an_installed_component_resource() {
        let options = CompileOptions {
            boundary: BoundaryPolicy::Any,
            ..CompileOptions::default()
        };
        let engine = Engine::with_component_resource(component_resource()).unwrap();
        let resource_free = Engine::new().unwrap();
        let matcher = engine.compile_morphology("pro:우리", &options).unwrap();
        let without_resource = resource_free
            .compile_morphology("pro:우리", &options)
            .unwrap();
        for (input, expected) in [
            ("울 아이가 먼저 나왔어요.", Some("울")),
            ("울 것 같다.", None),
            ("울타리를 고쳤다.", None),
        ] {
            let spans = matcher.find_all(input.as_bytes());
            let surfaces = spans
                .iter()
                .map(|hit| &input[hit.span.clone()])
                .collect::<Vec<_>>();
            assert_eq!(
                surfaces,
                expected.into_iter().collect::<Vec<_>>(),
                "{input}"
            );
            assert!(
                without_resource.find_all(input.as_bytes()).is_empty(),
                "{input}"
            );
        }
    }

    #[test]
    fn any_preserves_a_pronoun_topic_contraction_with_a_competing_determiner() {
        let options = CompileOptions {
            boundary: BoundaryPolicy::Any,
            ..CompileOptions::default()
        };
        let engine = Engine::with_component_resource(component_resource()).unwrap();
        let matcher = engine.compile_morphology("pro:저", &options).unwrap();
        let plain_engine = Engine::new().unwrap();
        let plain = plain_engine.compile_morphology("pro:저", &options).unwrap();
        for (input, expected) in [
            ("전 약간 비린 느낌이었어요.", Some("전")),
            ("전 정권 인사를 조사했다.", Some("전")),
            ("운전 중입니다.", None),
        ] {
            let found = matcher.find_all(input.as_bytes());
            let spans = found
                .iter()
                .map(|hit| &input[hit.span.clone()])
                .collect::<Vec<_>>();
            assert_eq!(spans, expected.into_iter().collect::<Vec<_>>(), "{input}");
            assert!(plain.find_all(input.as_bytes()).is_empty(), "{input}");
        }
        // "전" can modify "정권", and the uncontracted "저는" can precede
        // the independently complete object phrase "정권 인사를".
        let determiner = engine.compile_morphology("det:전", &options).unwrap();
        let ambiguous = "전 정권 인사를 조사했다.";
        assert_eq!(
            determiner
                .find_all(ambiguous.as_bytes())
                .iter()
                .map(|hit| &ambiguous[hit.span.clone()])
                .collect::<Vec<_>>(),
            ["전"],
        );
    }

    #[test]
    fn smart_context_preserves_independent_maeil_readings() {
        let engine = contextual_engine();
        let copular = "독수리가 아니라 매일 수도 있어";
        assert_eq!(matched_surfaces(&engine, "n:매", copular), ["매"]);
        for query in ["매일", "n:매일", "adv:매일"] {
            assert!(matched_surfaces(&engine, query, copular).is_empty());
        }
        assert_eq!(matched_surfaces(&engine, "이다", copular), ["일"]);

        let repeated = "매일 매일 보고 싶어";
        assert!(matched_surfaces(&engine, "n:매", repeated).is_empty());
        for query in ["매일", "n:매일", "adv:매일"] {
            assert_eq!(matched_surfaces(&engine, query, repeated), ["매일", "매일"]);
        }

        let object = "그는 집념으로 매일을 보내고 있었다.";
        assert_eq!(matched_surfaces(&engine, "매일", object), ["매일을"]);
        assert_eq!(matched_surfaces(&engine, "n:매일", object), ["매일을"]);
        assert!(matched_surfaces(&engine, "n:매", object).is_empty());
        assert!(matched_surfaces(&engine, "adv:매일", object).is_empty());
    }

    #[test]
    fn smart_context_does_not_cross_lines_or_analysis_limits() {
        let engine = contextual_engine();
        let line_break = "아니라\n매일 것";
        assert!(matched_surfaces(&engine, "n:매", line_break).is_empty());
        assert_eq!(matched_surfaces(&engine, "n:매일", line_break), ["매일"]);

        let distant_repeat = format!("매일{}매일", " ".repeat(257));
        assert_eq!(
            matched_surfaces(&engine, "n:매일", &distant_repeat),
            ["매일", "매일"]
        );
    }

    #[test]
    fn smart_context_ignores_invalid_utf8_outside_the_bounded_evidence() {
        let engine = contextual_engine();
        let matcher = engine
            .compile_morphology("n:매일", &CompileOptions::default())
            .unwrap();
        let mut text = vec![0xff];
        text.extend(std::iter::repeat_n(b' ', 300));
        text.extend_from_slice("매일 매일".as_bytes());

        assert_eq!(
            matcher
                .find_all(&text)
                .into_iter()
                .map(|hit| hit.span)
                .collect::<Vec<_>>(),
            [301..307, 308..314]
        );
    }

    #[test]
    fn smart_context_rejects_invalid_utf8_inside_the_bounded_evidence() {
        let engine = contextual_engine();
        let matcher = engine
            .compile_morphology("n:매일", &CompileOptions::default())
            .unwrap();
        let mut text = "매일 ".as_bytes().to_vec();
        text.push(0xff);
        text.extend_from_slice(" 매일".as_bytes());

        assert!(matcher.find_all(&text).is_empty());
    }

    #[test]
    fn explicit_component_initialization_is_observable() {
        let mut without_component = Engine::new().unwrap();
        let with_component = Engine::with_component_resource(component_resource()).unwrap();

        assert!(!without_component.component_resource_loaded());
        assert!(with_component.component_resource_loaded());

        without_component
            .load_component_resource(component_resource())
            .unwrap();
        assert!(without_component.component_resource_loaded());

        assert!(
            without_component
                .load_component_resource(b"not a component resource".as_slice())
                .is_err()
        );
        assert!(without_component.component_resource_loaded());
    }

    fn test_engine() -> Engine {
        Engine::new().unwrap()
    }

    fn contextual_engine() -> Engine {
        let full_pos = encode_pos_lexicon(&collect_pos_entries(&LexiconData {
            nominals: vec![
                NominalRecord {
                    lemma: "매".to_owned(),
                    pos: DataFinePos::Nng,
                    flags: Default::default(),
                    overrides: Vec::new(),
                },
                NominalRecord {
                    lemma: "매일".to_owned(),
                    pos: DataFinePos::Nng,
                    flags: Default::default(),
                    overrides: Vec::new(),
                },
            ],
            modifiers: vec![ModifierRecord {
                lemma: "매일".to_owned(),
                pos: DataFinePos::Mag,
                flags: Default::default(),
            }],
            ..LexiconData::default()
        }))
        .unwrap();
        Engine::with_full_pos_and_component(&full_pos, component_resource()).unwrap()
    }

    fn matched_surfaces(engine: &Engine, query: &str, text: &str) -> Vec<String> {
        engine
            .compile_morphology(query, &CompileOptions::default())
            .unwrap()
            .find_all(text.as_bytes())
            .into_iter()
            .map(|matched| text[matched.span].to_owned())
            .collect()
    }

    fn component_resource() -> Vec<u8> {
        encode_component_resource(
            COMPONENT_RESOURCE_SOURCE_DIGEST,
            &[
                component_entry("걷다", "VV"),
                component_entry("매일", "MAG"),
                component_entry("매일", "NNG"),
                component_entry("매", "NNG"),
                component_entry("일", "VCP+ETM"),
                component_entry("아니", "VCN"),
                component_entry("라", "EC"),
                component_entry("것", "NNB"),
                component_entry("수도", "NNB+JX"),
                component_entry("을", "JKO"),
                component_entry("학생", "NNG"),
                component_entry("의사", "NNG"),
                component_entry("그", "NP"),
                component_entry("는", "JX"),
                component_entry("아이", "NNG"),
                component_entry("가", "JKS"),
                component_entry("전", "NP+JX"),
                component_entry("전", "MM"),
                component_entry("약간", "NNG"),
                component_entry("약간", "MAG"),
                component_entry("비린", "VA+ETM"),
                component_entry("정권", "NNG"),
                component_expression_entry("학생일", "NNG+VCP+ETM", "학생/NNG/*+이/VCP/*+ᆯ/ETM/*"),
            ],
        )
        .unwrap()
    }

    fn component_entry(surface: &str, pos: &str) -> MecabSourceMorphologyEntry {
        component_expression_entry(surface, pos, "*")
    }

    fn component_expression_entry(
        surface: &str,
        pos: &str,
        expression: &str,
    ) -> MecabSourceMorphologyEntry {
        MecabSourceMorphologyEntry {
            surface: surface.to_owned(),
            pos: pos.to_owned(),
            left_id: 1,
            right_id: 1,
            word_cost: 0,
            analysis_type: "*".to_owned(),
            start_pos: "*".to_owned(),
            end_pos: "*".to_owned(),
            expression: expression.to_owned(),
        }
    }
}
