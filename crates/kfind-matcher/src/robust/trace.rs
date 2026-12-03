use std::cell::RefCell;
use std::ops::Range;

use super::RecoveryRule;

/// An observation from the recovery pass, in execution order.
#[doc(hidden)]
#[derive(Debug)]
pub struct RecoveryTraceEvent {
    pub anchor: Range<usize>,
    pub stage: RecoveryTraceStage,
    pub rule: Option<RecoveryRule>,
    pub raw_window: Option<Range<usize>>,
    pub raw_edit: Option<Range<usize>>,
    pub raw_candidate: Option<Range<usize>>,
    pub analysis_input: Option<String>,
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub enum RecoveryTraceStage {
    Anchor,
    StandardCoverage,
    WindowLimit,
    AnchorProjection,
    AttestedSourceCompetition,
    LocalStandardCompetition,
    SeparateMarkedNominal,
    MissingComponent,
    StandardOverlap,
    EditedWindow,
    ReusedVerification,
    QueryMatch,
    EditSupport,
    SourceProjection,
    AnchorCoverage,
    WordBoundary,
    StandardSpan,
    Verified,
}

impl RecoveryTraceEvent {
    pub(super) fn new(anchor: &Range<usize>, stage: RecoveryTraceStage) -> Self {
        Self {
            anchor: anchor.clone(),
            stage,
            rule: None,
            raw_window: None,
            raw_edit: None,
            raw_candidate: None,
            analysis_input: None,
        }
    }
}

pub(super) trait RecoveryTrace {
    fn record(&self, event: impl FnOnce() -> RecoveryTraceEvent);
}

impl RecoveryTrace for () {
    fn record(&self, _: impl FnOnce() -> RecoveryTraceEvent) {}
}

impl RecoveryTrace for RefCell<Vec<RecoveryTraceEvent>> {
    fn record(&self, event: impl FnOnce() -> RecoveryTraceEvent) {
        self.borrow_mut().push(event());
    }
}
