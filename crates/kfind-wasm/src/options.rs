use kfind::{
    BoundaryPolicy, CoarsePos, CompileOptionOverrides, CompileOptions, ExpandMode, InputScope,
    NormalizationMode, SearchMode, SearchQueryOptions, SourceOptions,
};
use serde::Deserialize;
use wasm_bindgen::{JsCast, JsError, JsValue};

const OPTION_FIELDS: [&str; 6] = [
    "boundary",
    "expand",
    "literal",
    "maxGap",
    "normalization",
    "pos",
];

const PUBLIC_QUERY_FIELDS: &[&str] = &["mode", "derived", "maxGap", "fuzzy", "precise"];
const SOURCE_FIELDS: &[&str] = &["details", "extension", "limit", "scope"];

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct JsSourceOptions {
    details: Option<bool>,
    extension: Option<String>,
    limit: Option<usize>,
    scope: Option<JsInputScope>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct JsSearchOptions {
    mode: Option<JsSearchMode>,
    derived: Option<bool>,
    max_gap: Option<usize>,
    fuzzy: Option<bool>,
    precise: Option<bool>,
    #[serde(flatten)]
    pub source: JsSourceOptions,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum JsSearchMode {
    #[default]
    Smart,
    Exact,
    Broad,
    Literal,
}

impl JsSearchOptions {
    pub fn parse(value: JsValue, include_source: bool) -> Result<Self, JsError> {
        if value.is_undefined() || value.is_null() {
            Ok(Self::default())
        } else {
            let source_fields = if include_source { SOURCE_FIELDS } else { &[] };
            validate_option_fields(&value, &[PUBLIC_QUERY_FIELDS, source_fields])?;
            serde_wasm_bindgen::from_value(value)
                .map_err(|error| JsError::new(&format!("invalid search options: {error}")))
        }
    }

    pub fn query_options(&self) -> SearchQueryOptions {
        SearchQueryOptions {
            mode: match self.mode.as_ref().unwrap_or(&JsSearchMode::Smart) {
                JsSearchMode::Smart => SearchMode::Smart,
                JsSearchMode::Exact => SearchMode::Exact,
                JsSearchMode::Broad => SearchMode::Broad,
                JsSearchMode::Literal => SearchMode::Literal,
            },
            derived: self.derived.unwrap_or_default(),
            max_gap: self.max_gap,
            fuzzy: self.fuzzy.unwrap_or_default(),
            precise: self.precise.unwrap_or_default(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum JsInputScope {
    #[default]
    Auto,
    Raw,
    Text,
    Comments,
}

impl JsSourceOptions {
    pub fn parse(value: JsValue) -> Result<Self, JsError> {
        Self::parse_with_fields(value, SOURCE_FIELDS)
    }

    pub fn parse_first(value: JsValue) -> Result<Self, JsError> {
        Self::parse_with_fields(value, &["details", "extension", "scope"])
    }

    fn parse_with_fields(value: JsValue, fields: &[&str]) -> Result<Self, JsError> {
        if value.is_undefined() || value.is_null() {
            Ok(Self::default())
        } else {
            validate_option_fields(&value, &[fields])?;
            serde_wasm_bindgen::from_value(value)
                .map_err(|error| JsError::new(&format!("invalid source options: {error}")))
        }
    }

    pub fn source_options(&self) -> SourceOptions<'_> {
        SourceOptions {
            details: self.details.unwrap_or_default(),
            extension: self.extension.as_deref().unwrap_or_default(),
            limit: self.limit,
            scope: match self.scope.as_ref().unwrap_or(&JsInputScope::Auto) {
                JsInputScope::Auto => InputScope::Auto,
                JsInputScope::Raw => InputScope::Raw,
                JsInputScope::Text => InputScope::Text,
                JsInputScope::Comments => InputScope::Comments,
            },
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct JsCompileOptions {
    expand: Option<JsExpandMode>,
    boundary: Option<JsBoundaryPolicy>,
    pos: Option<JsCoarsePos>,
    normalization: Option<JsNormalizationMode>,
    max_gap: Option<usize>,
    literal: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum JsExpandMode {
    Literal,
    Inflection,
    Derivation,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum JsBoundaryPolicy {
    Smart,
    Token,
    Any,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum JsNormalizationMode {
    Nfc,
    Canonical,
    None,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum JsCoarsePos {
    Auto,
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

pub fn parse_compile_options(value: JsValue) -> Result<CompileOptions, JsError> {
    let options = if value.is_undefined() || value.is_null() {
        JsCompileOptions::default()
    } else {
        validate_option_fields(&value, &[&OPTION_FIELDS])?;
        serde_wasm_bindgen::from_value(value)
            .map_err(|error| JsError::new(&format!("invalid compile options: {error}")))?
    };

    CompileOptions::resolve(CompileOptionOverrides {
        expand: options.expand.map(Into::into),
        boundary: options.boundary.map(Into::into),
        pos: options.pos.and_then(Into::into),
        normalization: options.normalization.map(Into::into),
        max_gap: options.max_gap,
        literal: options.literal,
        ..CompileOptionOverrides::default()
    })
    .map_err(|error| JsError::new(&format!("invalid compile options: {error}")))
}

fn validate_option_fields(value: &JsValue, allowed: &[&[&str]]) -> Result<(), JsError> {
    let object = value
        .dyn_ref::<js_sys::Object>()
        .ok_or_else(|| JsError::new("search options must be an object"))?;
    for key in js_sys::Object::keys(object).iter() {
        let key = key
            .as_string()
            .ok_or_else(|| JsError::new("search option keys must be strings"))?;
        if !allowed.iter().any(|fields| fields.contains(&key.as_str())) {
            return Err(JsError::new(&format!("unknown field `{key}`")));
        }
    }
    Ok(())
}

impl From<JsExpandMode> for ExpandMode {
    fn from(value: JsExpandMode) -> Self {
        match value {
            JsExpandMode::Literal => Self::Literal,
            JsExpandMode::Inflection => Self::Inflection,
            JsExpandMode::Derivation => Self::Derivation,
        }
    }
}

impl From<JsBoundaryPolicy> for BoundaryPolicy {
    fn from(value: JsBoundaryPolicy) -> Self {
        match value {
            JsBoundaryPolicy::Smart => Self::Smart,
            JsBoundaryPolicy::Token => Self::Token,
            JsBoundaryPolicy::Any => Self::Any,
        }
    }
}

impl From<JsNormalizationMode> for NormalizationMode {
    fn from(value: JsNormalizationMode) -> Self {
        match value {
            JsNormalizationMode::Nfc => Self::Nfc,
            JsNormalizationMode::Canonical => Self::Canonical,
            JsNormalizationMode::None => Self::None,
        }
    }
}

impl From<JsCoarsePos> for Option<CoarsePos> {
    fn from(value: JsCoarsePos) -> Self {
        Some(match value {
            JsCoarsePos::Auto => return None,
            JsCoarsePos::Noun => CoarsePos::Noun,
            JsCoarsePos::Pronoun => CoarsePos::Pronoun,
            JsCoarsePos::Numeral => CoarsePos::Numeral,
            JsCoarsePos::Verb => CoarsePos::Verb,
            JsCoarsePos::Adjective => CoarsePos::Adjective,
            JsCoarsePos::Determiner => CoarsePos::Determiner,
            JsCoarsePos::Adverb => CoarsePos::Adverb,
            JsCoarsePos::Particle => CoarsePos::Particle,
            JsCoarsePos::Interjection => CoarsePos::Interjection,
            JsCoarsePos::Literal => CoarsePos::Literal,
        })
    }
}
