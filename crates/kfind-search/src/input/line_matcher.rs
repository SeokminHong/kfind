use std::cell::{Cell, RefCell};
use std::fmt::{self, Display, Formatter};
use std::io;

use grep_matcher::{LineMatchKind, LineTerminator, Match, Matcher, NoCaptures};
use kfind_matcher::structured::{InputFormat, PrecisionProfile, SearchProgram, SearchProgress};
use kfind_matcher::{MatchLimitExceeded, SearchDiagnostics, SearchStatus};
use kfind_query::PhraseMatch;

use super::InputSearchError;

pub(super) const MAX_MATCHES_PER_LINE: usize = 65_536;

pub(super) struct LineMatcher<'a> {
    diagnostics: SearchDiagnostics,
    matcher: &'a SearchProgram,
    status: Cell<SearchStatus>,
    handoff_metadata: bool,
    pending: RefCell<Option<LineEvaluation>>,
}

struct LineEvaluation {
    input_len: usize,
    matches: Vec<PhraseMatch>,
    routes: Vec<Vec<usize>>,
}

#[derive(Debug)]
pub(super) enum LineMatchError {
    MatchLimitExceeded { limit: usize },
    StateBorrowed,
    UnderlyingMatcher,
    Encoding(std::str::Utf8Error),
}

impl<'a> LineMatcher<'a> {
    pub(super) fn new(matcher: &'a SearchProgram, capture_records: bool) -> Self {
        Self {
            diagnostics: SearchDiagnostics::default(),
            matcher,
            status: Cell::new(matcher.initial_status()),
            handoff_metadata: capture_records
                && Matcher::line_terminator(matcher.standard())
                    == Some(LineTerminator::byte(b'\n')),
            pending: RefCell::new(None),
        }
    }

    pub(super) fn precision_profile(&self) -> Option<PrecisionProfile> {
        self.matcher.precision_profile()
    }

    pub(super) fn finish_verification(&self, progress: &mut SearchProgress) {
        progress.observe_verification(self.status.get(), &self.diagnostics);
    }

    pub(super) fn take_line_matches(
        &self,
        bytes: &[u8],
    ) -> Result<(Vec<PhraseMatch>, Vec<Vec<usize>>), InputSearchError> {
        if !self.handoff_metadata {
            return self
                .evaluate(bytes)
                .map(|evaluation| (evaluation.matches, evaluation.routes))
                .map_err(|error| InputSearchError::MatchLimitExceeded {
                    limit: error.limit(),
                });
        }
        let mut pending = self
            .pending
            .try_borrow_mut()
            .map_err(|_| line_evaluation_state_error())?;
        let evaluation = pending.take().ok_or_else(line_evaluation_state_error)?;
        if evaluation.input_len != line_without_terminator(bytes).len() {
            return Err(line_evaluation_state_error());
        }
        Ok((evaluation.matches, evaluation.routes))
    }

    fn evaluate(&self, bytes: &[u8]) -> Result<LineEvaluation, MatchLimitExceeded> {
        let matcher = self.matcher.standard();
        if matcher.plan().graph.is_some() {
            let routed = matcher.find_all_with_route_limit_and_diagnostics(
                bytes,
                MAX_MATCHES_PER_LINE,
                &self.diagnostics,
            )?;
            let (matches, routes) = routed
                .into_iter()
                .map(|route| (route.matched, route.query_atom_indices))
                .unzip();
            return Ok(LineEvaluation {
                input_len: bytes.len(),
                matches,
                routes,
            });
        }
        let matches = matcher.find_all_with_meta_limit_and_diagnostics(
            bytes,
            MAX_MATCHES_PER_LINE,
            &self.diagnostics,
        )?;
        Ok(LineEvaluation {
            input_len: bytes.len(),
            matches,
            routes: Vec::new(),
        })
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
        let evaluation =
            self.evaluate(haystack)
                .map_err(|error| LineMatchError::MatchLimitExceeded {
                    limit: error.limit(),
                })?;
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
            Self::MatchLimitExceeded { limit } => {
                write!(formatter, "matches per line exceed limit {limit}")
            }
            Self::StateBorrowed => formatter.write_str("line evaluation state is already borrowed"),
            Self::UnderlyingMatcher => formatter.write_str("underlying matcher failed"),
            Self::Encoding(error) => write!(formatter, "invalid input encoding: {error}"),
        }
    }
}

#[cfg(test)]
pub(super) fn collect_line_matches(
    matcher: &SearchProgram,
    bytes: &[u8],
    limit: usize,
) -> Result<Vec<PhraseMatch>, InputSearchError> {
    matcher
        .standard()
        .find_all_with_meta_limit(bytes, limit)
        .map_err(|error| InputSearchError::MatchLimitExceeded {
            limit: error.limit(),
        })
}

fn line_without_terminator(bytes: &[u8]) -> &[u8] {
    bytes.strip_suffix(b"\n").unwrap_or(bytes)
}

fn line_evaluation_state_error() -> InputSearchError {
    InputSearchError::Io(io::Error::other("line evaluation state mismatch"))
}
