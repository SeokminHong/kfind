use std::cell::{Cell, RefCell};
use std::fmt::{self, Display, Formatter};
use std::io;

use grep_matcher::{LineMatchKind, LineTerminator, Match, Matcher, NoCaptures};
use kfind_matcher::structured::{
    InputFormat, PrecisionProfile, SearchEnumeration, SearchProgram, SearchProgress,
};
use kfind_matcher::{SearchDiagnostics, SearchStatus};
use kfind_query::PhraseMatch;

use super::{FileMatchEvidence, InputOptions, InputSearchError};

pub(super) const MAX_MATCHES_PER_RECORD: usize = 65_536;

pub(super) struct LineMatcher<'a> {
    diagnostics: SearchDiagnostics,
    matcher: &'a SearchProgram,
    status: Cell<SearchStatus>,
    record_limited: Cell<bool>,
    handoff_metadata: bool,
    capture_details: bool,
    pending: RefCell<Option<LineEvaluation>>,
}

#[derive(Debug)]
pub(super) struct LineEvaluation {
    input_len: usize,
    pub(super) matches: Vec<PhraseMatch>,
    pub(super) routes: Vec<Vec<usize>>,
    pub(super) evidence: Vec<FileMatchEvidence>,
}

#[derive(Debug)]
pub(super) enum LineMatchError {
    StateBorrowed,
    UnderlyingMatcher,
    Encoding(std::str::Utf8Error),
}

impl<'a> LineMatcher<'a> {
    pub(super) fn new(matcher: &'a SearchProgram, options: InputOptions) -> Self {
        Self {
            diagnostics: SearchDiagnostics::default(),
            matcher,
            status: Cell::new(matcher.initial_status()),
            record_limited: Cell::new(false),
            handoff_metadata: options.capture_records
                && Matcher::line_terminator(matcher.standard())
                    == Some(LineTerminator::byte(b'\n')),
            capture_details: options.capture_details,
            pending: RefCell::new(None),
        }
    }

    pub(super) fn precision_profile(&self) -> Option<PrecisionProfile> {
        self.matcher.precision_profile()
    }

    pub(super) fn finish_progress(&self, progress: &mut SearchProgress) {
        progress.observe_verification(self.status.get(), &self.diagnostics);
        if self.record_limited.get() && progress.enumeration == SearchEnumeration::Complete {
            progress.enumeration = SearchEnumeration::Limited;
        }
    }

    pub(super) fn take_line_matches(
        &self,
        bytes: &[u8],
    ) -> Result<LineEvaluation, InputSearchError> {
        if !self.handoff_metadata {
            return Ok(self.evaluate(bytes));
        }
        let mut pending = self
            .pending
            .try_borrow_mut()
            .map_err(|_| line_evaluation_state_error())?;
        let evaluation = pending.take().ok_or_else(line_evaluation_state_error)?;
        if evaluation.input_len != line_without_terminator(bytes).len() {
            return Err(line_evaluation_state_error());
        }
        Ok(evaluation)
    }

    fn evaluate(&self, bytes: &[u8]) -> LineEvaluation {
        let mut result = LineEvaluation {
            input_len: bytes.len(),
            matches: Vec::new(),
            routes: Vec::new(),
            evidence: Vec::new(),
        };
        let routed = self.matcher.standard().plan().graph.is_some();
        let complete = self.matcher.standard().visit_with_provenance(
            bytes,
            &self.diagnostics,
            self.capture_details,
            |matched, route, alternatives| {
                if result.matches.len() == MAX_MATCHES_PER_RECORD {
                    return false;
                }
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
        self.record_limited
            .set(self.record_limited.get() || !complete);
        result
    }

    fn replace_pending(&self, evaluation: Option<LineEvaluation>) -> Result<(), LineMatchError> {
        let mut pending = self
            .pending
            .try_borrow_mut()
            .map_err(|_| LineMatchError::StateBorrowed)?;
        *pending = evaluation;
        Ok(())
    }

    fn find_advanced(&self, haystack: &[u8], at: usize) -> Result<Option<Match>, LineMatchError> {
        let text = std::str::from_utf8(haystack).map_err(LineMatchError::Encoding)?;
        let mut first = None;
        let (_, status) =
            self.matcher
                .visit_spans(text, InputFormat::Raw.into(), &self.diagnostics, |span| {
                    if span.start < at {
                        return true;
                    }
                    first = Some(Match::new(span.start, span.end));
                    false
                });
        self.status.set(self.status.get().max(status));
        Ok(first)
    }
}

impl Matcher for LineMatcher<'_> {
    type Captures = NoCaptures;
    type Error = LineMatchError;

    fn find_at(&self, haystack: &[u8], at: usize) -> Result<Option<Match>, Self::Error> {
        if self.matcher.is_advanced() {
            return self.find_advanced(haystack, at);
        }
        if !self.handoff_metadata || at != 0 {
            self.replace_pending(None)?;
            return Ok(self
                .matcher
                .standard()
                .find_span_at_with_diagnostics(haystack, at, &self.diagnostics)
                .map(|span| Match::new(span.start, span.end)));
        }
        let evaluation = self.evaluate(haystack);
        let first = evaluation
            .matches
            .first()
            .map(|matched| Match::new(matched.span.start, matched.span.end));
        self.replace_pending(first.map(|_| evaluation))?;
        Ok(first)
    }

    fn new_captures(&self) -> Result<Self::Captures, Self::Error> {
        Ok(NoCaptures::new())
    }

    fn line_terminator(&self) -> Option<LineTerminator> {
        Matcher::line_terminator(self.matcher.standard())
    }

    fn find_candidate_line(&self, haystack: &[u8]) -> Result<Option<LineMatchKind>, Self::Error> {
        if self.matcher.is_advanced() {
            return Ok((!haystack.is_empty()).then_some(LineMatchKind::Candidate(0)));
        }
        Matcher::find_candidate_line(self.matcher.standard(), haystack)
            .map_err(|_| LineMatchError::UnderlyingMatcher)
    }
}

impl Display for LineMatchError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::StateBorrowed => formatter.write_str("line evaluation state is already borrowed"),
            Self::UnderlyingMatcher => formatter.write_str("underlying matcher failed"),
            Self::Encoding(error) => write!(formatter, "invalid input encoding: {error}"),
        }
    }
}

fn line_without_terminator(bytes: &[u8]) -> &[u8] {
    bytes.strip_suffix(b"\n").unwrap_or(bytes)
}

fn line_evaluation_state_error() -> InputSearchError {
    InputSearchError::Io(io::Error::other("line evaluation state mismatch"))
}
