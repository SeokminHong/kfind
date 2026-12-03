use std::ops::Range;

use kfind::expert::QueryPlan;
use kfind::{PhraseMatch, RecoveryEvidence, RecoverySearchReport, RobustMatch, RobustnessPolicy};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::output::Utf16Offsets;
use crate::{Kfind, parse_compile_options};

#[wasm_bindgen(typescript_custom_section)]
const ROBUST_TYPES: &str = r#"
export type RobustnessPolicy = "off" | "conservative" | "exploratory";
export interface RecoveryEvidence {
  readonly ruleId: string;
  readonly supportingRuleIds: readonly string[];
  readonly editCost: number;
  readonly rawWindow: Span;
  readonly rawEdit: Span;
  readonly analysisInput: string;
  readonly analysisEdit: Span;
  readonly analysisMatch: Span;
  readonly verification: "Morphology" | "SyntaxPrecision" | "FramePrecision";
  readonly contextualIncomplete: boolean;
  readonly rawContextualRange?: Span;
  readonly atoms: readonly { readonly rawCore: Span; readonly rawToken: Span; readonly analysisCore: Span; readonly analysisToken: Span }[];
  readonly rawConstruction?: { readonly requirement: string; readonly support: string; readonly anchor: Span; readonly analyzed: Span };
  readonly origins: readonly { readonly lemma: string; readonly pos: string; readonly rulePath: readonly string[] }[];
}
export interface RobustMatch extends Span {
  readonly recovery?: RecoveryEvidence;
}
export interface RobustSearchResult {
  readonly matches: readonly RobustMatch[];
  readonly recoveryStatus: "complete" | "partial" | "unsupported" | "missing-resource" | "verification-limit" | "failed";
  readonly recoveryPlanError?: string;
  readonly anchorHits: number;
  readonly verificationAttempts: number;
  readonly planLimitReached: boolean;
  readonly windowRejections: number;
  readonly contextualWindowRejections: number;
  readonly competingSurfaceWindows: number;
  readonly spacingContextUnavailable: boolean;
}
export interface Kfind {
  compileRobust(query: string, policy: RobustnessPolicy, options?: CompileOptions): RobustMatcher;
}
"#;

#[wasm_bindgen]
pub struct RobustMatcher(kfind::RobustMatcher);

#[wasm_bindgen]
impl Kfind {
    #[wasm_bindgen(js_name = compileRobust, skip_typescript)]
    pub fn compile_robust(
        &self,
        query: &str,
        policy: &str,
        options: JsValue,
    ) -> Result<RobustMatcher, JsError> {
        let policy = match policy {
            "off" => RobustnessPolicy::Off,
            "conservative" => RobustnessPolicy::Conservative,
            "exploratory" => RobustnessPolicy::Exploratory,
            _ => return Err(JsError::new("invalid robustness policy")),
        };
        self.inner
            .compile_robust(query, &parse_compile_options(options)?, policy)
            .map(RobustMatcher)
            .map_err(|error| JsError::new(&format!("failed to compile robust query: {error}")))
    }
}

#[wasm_bindgen]
impl RobustMatcher {
    #[wasm_bindgen(js_name = findAll, unchecked_return_type = "RobustSearchResult")]
    pub fn find_all(&self, text: &str, detailed: Option<bool>) -> Result<JsValue, JsError> {
        let (matches, report) = self.0.find_all_with_report(text);
        serialize(text, &matches, &report, &self.0, detailed.unwrap_or(false))
    }

    #[cfg(feature = "contextual-evidence")]
    #[wasm_bindgen(js_name = findAllPrecision, unchecked_return_type = "RobustSearchResult")]
    pub fn find_all_precision(
        &self,
        text: &str,
        frames: &crate::contextual::PredicateFrameResource,
        detailed: Option<bool>,
    ) -> Result<JsValue, JsError> {
        self.find_precision(text, Some(&frames.0), detailed.unwrap_or(false))
    }

    #[cfg(feature = "contextual-evidence")]
    #[wasm_bindgen(js_name = findAllSyntaxPrecision, unchecked_return_type = "RobustSearchResult")]
    pub fn find_all_syntax_precision(
        &self,
        text: &str,
        detailed: Option<bool>,
    ) -> Result<JsValue, JsError> {
        self.find_precision(text, None, detailed.unwrap_or(false))
    }
}

#[cfg(feature = "contextual-evidence")]
impl RobustMatcher {
    fn find_precision(
        &self,
        text: &str,
        frames: Option<&kfind::PredicateFrames>,
        detailed: bool,
    ) -> Result<JsValue, JsError> {
        let (matches, report) = self
            .0
            .find_all_precision_with_report(text, frames)
            .map_err(|error| JsError::new(&error.to_string()))?;
        serialize(text, &matches, &report, &self.0, detailed)
    }
}

#[derive(Serialize)]
struct Span {
    start: usize,
    end: usize,
}

impl Span {
    fn from_range(offsets: &Utf16Offsets, range: &Range<usize>) -> Result<Self, String> {
        Ok(Self {
            start: offsets.get(range.start)?,
            end: offsets.get(range.end)?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Evidence<'a> {
    rule_id: &'static str,
    supporting_rule_ids: Vec<&'static str>,
    edit_cost: u8,
    raw_window: Span,
    raw_edit: Span,
    analysis_input: &'a str,
    analysis_edit: Span,
    analysis_match: Span,
    verification: String,
    contextual_incomplete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    raw_contextual_range: Option<Span>,
    atoms: Vec<Atom>,
    #[cfg(feature = "contextual-evidence")]
    #[serde(skip_serializing_if = "Option::is_none")]
    raw_construction: Option<Construction>,
    origins: Vec<Origin<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Atom {
    raw_core: Span,
    raw_token: Span,
    analysis_core: Span,
    analysis_token: Span,
}

#[cfg(feature = "contextual-evidence")]
#[derive(Serialize)]
struct Construction {
    requirement: String,
    support: String,
    anchor: Span,
    analyzed: Span,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Origin<'a> {
    lemma: &'a str,
    pos: String,
    rule_path: Vec<&'a str>,
}

impl<'a> Evidence<'a> {
    fn from_match(
        evidence: &'a RecoveryEvidence,
        matched: &PhraseMatch,
        raw: &Utf16Offsets,
        plan: &'a QueryPlan,
    ) -> Result<Self, String> {
        let mut offsets = vec![
            evidence.analysis_edit.start,
            evidence.analysis_edit.end,
            evidence.analysis_match.span.start,
            evidence.analysis_match.span.end,
        ];
        for atom in &evidence.analysis_match.atoms {
            offsets.extend([
                atom.core.start,
                atom.core.end,
                atom.token.start,
                atom.token.end,
            ]);
        }
        let analysis = Utf16Offsets::from_byte_offsets(&evidence.analysis_input, offsets)?;
        let atoms = matched
            .atoms
            .iter()
            .zip(&evidence.analysis_match.atoms)
            .map(|(raw_atom, analysis_atom)| {
                Ok(Atom {
                    raw_core: Span::from_range(raw, &raw_atom.core)?,
                    raw_token: Span::from_range(raw, &raw_atom.token)?,
                    analysis_core: Span::from_range(&analysis, &analysis_atom.core)?,
                    analysis_token: Span::from_range(&analysis, &analysis_atom.token)?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut origins = Vec::new();
        for atom in &evidence.analysis_match.atoms {
            for origin in &atom.origins {
                let identity = &plan.atoms[0].analyses[usize::from(origin.analysis_index)];
                origins.push(Origin {
                    lemma: &identity.lemma,
                    pos: format!("{:?}", identity.fine_pos),
                    rule_path: origin.rule_path.iter().map(|rule| rule.as_str()).collect(),
                });
            }
        }
        Ok(Self {
            rule_id: evidence.rule.id(),
            supporting_rule_ids: evidence
                .supporting_rules
                .iter()
                .map(|rule| rule.id())
                .collect(),
            edit_cost: evidence.edit_cost,
            raw_window: Span::from_range(raw, &evidence.raw_window)?,
            raw_edit: Span::from_range(raw, &evidence.raw_edit)?,
            analysis_input: &evidence.analysis_input,
            analysis_edit: Span::from_range(&analysis, &evidence.analysis_edit)?,
            analysis_match: Span::from_range(&analysis, &evidence.analysis_match.span)?,
            verification: format!("{:?}", evidence.verification),
            contextual_incomplete: evidence.contextual_incomplete,
            raw_contextual_range: evidence
                .raw_contextual_range
                .as_ref()
                .map(|range| Span::from_range(raw, range))
                .transpose()?,
            atoms,
            #[cfg(feature = "contextual-evidence")]
            raw_construction: evidence
                .raw_construction
                .as_ref()
                .map(|proof| {
                    Ok::<_, String>(Construction {
                        requirement: format!("{:?}", proof.requirement),
                        support: format!("{:?}", proof.support),
                        anchor: Span::from_range(raw, &proof.anchor)?,
                        analyzed: Span::from_range(raw, &proof.analyzed)?,
                    })
                })
                .transpose()?,
            origins,
        })
    }
}

fn serialize(
    text: &str,
    matches: &[RobustMatch],
    report: &RecoverySearchReport,
    matcher: &kfind::RobustMatcher,
    detailed: bool,
) -> Result<JsValue, JsError> {
    #[derive(Serialize)]
    struct Item<'a> {
        start: usize,
        end: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        recovery: Option<Evidence<'a>>,
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Output<'a> {
        matches: Vec<Item<'a>>,
        recovery_status: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        recovery_plan_error: Option<String>,
        anchor_hits: usize,
        verification_attempts: usize,
        window_rejections: usize,
        contextual_window_rejections: usize,
        competing_surface_windows: usize,
        plan_limit_reached: bool,
        spacing_context_unavailable: bool,
    }
    let plan = matcher.plan();
    let mut offsets = Vec::new();
    for item in matches {
        offsets.extend([item.matched.span.start, item.matched.span.end]);
        if detailed && let Some(evidence) = &item.recovery {
            offsets.extend([evidence.raw_edit.start, evidence.raw_edit.end]);
            offsets.extend([evidence.raw_window.start, evidence.raw_window.end]);
            if let Some(range) = &evidence.raw_contextual_range {
                offsets.extend([range.start, range.end]);
            }
            for atom in &item.matched.atoms {
                offsets.extend([
                    atom.core.start,
                    atom.core.end,
                    atom.token.start,
                    atom.token.end,
                ]);
            }
            #[cfg(feature = "contextual-evidence")]
            if let Some(proof) = &evidence.raw_construction {
                offsets.extend([
                    proof.anchor.start,
                    proof.anchor.end,
                    proof.analyzed.start,
                    proof.analyzed.end,
                ]);
            }
        }
    }
    let convert = || -> Result<_, String> {
        let offsets = Utf16Offsets::from_byte_offsets(text, offsets)?;
        matches
            .iter()
            .map(|item| {
                Ok(Item {
                    start: offsets.get(item.matched.span.start)?,
                    end: offsets.get(item.matched.span.end)?,
                    recovery: item
                        .recovery
                        .as_ref()
                        .filter(|_| detailed)
                        .map(|evidence| {
                            Evidence::from_match(evidence, &item.matched, &offsets, plan)
                        })
                        .transpose()?,
                })
            })
            .collect()
    };
    let matches = convert().map_err(|error| JsError::new(&error))?;
    let diagnostics = &report.diagnostics;
    serde_wasm_bindgen::to_value(&Output {
        matches,
        recovery_status: report.status.as_str(),
        recovery_plan_error: matcher.recovery_plan_error().map(ToString::to_string),
        anchor_hits: diagnostics.anchor_hits,
        verification_attempts: diagnostics.verification_attempts,
        window_rejections: diagnostics.window_rejections,
        contextual_window_rejections: diagnostics.contextual_window_rejections,
        competing_surface_windows: diagnostics.competing_surface_windows,
        plan_limit_reached: diagnostics.plan_limit_reached,
        spacing_context_unavailable: diagnostics.spacing_context_unavailable,
    })
    .map_err(|error| JsError::new(&error.to_string()))
}
