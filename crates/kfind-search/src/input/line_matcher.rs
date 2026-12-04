use std::fmt::{self, Display, Formatter};

use grep_matcher::{LineMatchKind, LineTerminator, Match, Matcher, NoCaptures};
use kfind_matcher::SearchDiagnostics;
use kfind_matcher::structured::{PrecisionProfile, SearchProgram, SearchProgress};
use kfind_query::PhraseMatch;

use super::{FileMatchEvidence, InputOptions};

pub(super) struct LineMatcher<'a> {
    diagnostics: SearchDiagnostics,
    matcher: &'a SearchProgram,
    capture_details: bool,
}

#[derive(Debug)]
pub(super) struct LineEvaluation {
    pub(super) matches: Vec<PhraseMatch>,
    pub(super) routes: Vec<Vec<usize>>,
    pub(super) evidence: Vec<FileMatchEvidence>,
}

#[derive(Debug)]
pub(super) struct LineMatchError;

impl<'a> LineMatcher<'a> {
    pub(super) fn new(matcher: &'a SearchProgram, options: InputOptions) -> Self {
        Self {
            diagnostics: SearchDiagnostics::default(),
            matcher,
            capture_details: options.capture_details,
        }
    }

    pub(super) fn precision_profile(&self) -> Option<PrecisionProfile> {
        self.matcher.precision_profile()
    }

    pub(super) fn finish_progress(&self, progress: &mut SearchProgress) {
        progress.observe_verification(self.matcher.initial_status(), &self.diagnostics);
    }

    pub(super) fn evaluate(&self, bytes: &[u8]) -> LineEvaluation {
        let mut result = LineEvaluation {
            matches: Vec::new(),
            routes: Vec::new(),
            evidence: Vec::new(),
        };
        let routed = self.matcher.standard().plan().graph.is_some();
        self.matcher.standard().visit_with_provenance(
            bytes,
            &self.diagnostics,
            self.capture_details,
            |matched, route, alternatives| {
                if !alternatives.is_empty() {
                    result.evidence.push(FileMatchEvidence {
                        match_index: result.matches.len(),
                        recovered: false,
                        edits: Vec::new(),
                        precision: Vec::new(),
                        alternatives: alternatives.into_iter().map(Into::into).collect(),
                    });
                }
                result.matches.push(matched);
                if routed {
                    result.routes.push(route);
                }
                true
            },
        );
        result
    }
}

impl Matcher for LineMatcher<'_> {
    type Captures = NoCaptures;
    type Error = LineMatchError;

    fn find_at(&self, haystack: &[u8], at: usize) -> Result<Option<Match>, Self::Error> {
        Ok(self
            .matcher
            .standard()
            .find_span_at_with_diagnostics(haystack, at, &self.diagnostics)
            .map(|span| Match::new(span.start, span.end)))
    }

    fn new_captures(&self) -> Result<Self::Captures, Self::Error> {
        Ok(NoCaptures::new())
    }

    fn line_terminator(&self) -> Option<LineTerminator> {
        Matcher::line_terminator(self.matcher.standard())
    }

    fn find_candidate_line(&self, haystack: &[u8]) -> Result<Option<LineMatchKind>, Self::Error> {
        Matcher::find_candidate_line(self.matcher.standard(), haystack).map_err(|_| LineMatchError)
    }
}

impl Display for LineMatchError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("underlying matcher failed")
    }
}
