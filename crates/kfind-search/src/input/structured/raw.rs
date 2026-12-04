use kfind_matcher::structured::{
    InputFormat, InputView, ProjectedMatch, RawPrefixProgress, SearchEnumeration, SearchProgram,
};
use kfind_matcher::{SearchDiagnostics, SearchStatus};
use kfind_query::RoutedMatch;

use super::{BatchPosition, Capture, FileSearchResult, InputOptions, OpenLine, PrefixAction};

pub(super) fn capture_hidden_prefix(
    matcher: &SearchProgram,
    source: &str,
    at: usize,
    records: Capture<'_>,
) -> PrefixAction {
    let advanced = matcher.is_advanced();
    let bounds = if advanced {
        matcher.advanced_raw_frontier(source, at)
    } else {
        matcher.standard_raw_frontier(source.as_bytes(), at)
    };
    let Some(bounds) = bounds else {
        return PrefixAction::Keep;
    };
    let Capture {
        state,
        options,
        store,
        emit,
        result,
    } = records;
    let offset = state.position.bytes;
    let batch = Capture {
        state: &mut *state,
        options,
        store,
        emit: &mut *emit,
        result: &mut *result,
    };
    let starts = at..bounds.end;
    let (finished, next) = if advanced {
        capture_advanced_prefix(matcher, source, InputFormat::Raw.into(), starts, batch)
    } else {
        capture(matcher, source.as_bytes(), starts, true, batch)
    };
    if !finished {
        return PrefixAction::Stop;
    }
    state.position.raw_start = offset + next;
    PrefixAction::Discard(bounds.start)
}

pub(super) fn summarize_hidden_prefix(
    matcher: &SearchProgram,
    source: &str,
    at: usize,
    options: InputOptions,
    position: &mut BatchPosition,
    result: &mut FileSearchResult,
) -> PrefixAction {
    let progress = matcher.raw_prefix_progress(
        source,
        at,
        InputFormat::Raw.into(),
        position.tail_line == OpenLine::Counted,
        options.stop_after_first_match,
    );
    let (matched, bounds) = match progress {
        Some(RawPrefixProgress::Advance {
            discard,
            next_start,
            matched,
            verification,
        }) => {
            position.pending_verification = position.pending_verification.max(verification);
            (matched, Some(discard..next_start))
        }
        Some(RawPrefixProgress::Match) => {
            (true, matcher.standard_raw_frontier(source.as_bytes(), at))
        }
        _ => return PrefixAction::Keep,
    };
    if matched && position.tail_line == OpenLine::Unmatched {
        result.matching_lines += 1;
        position.tail_line = OpenLine::Counted;
        if options.stop_after_first_match {
            result.progress.enumeration = SearchEnumeration::Limited;
            return PrefixAction::Stop;
        }
    }
    if let Some(bounds) = bounds {
        position.raw_start = position.bytes + bounds.end;
        PrefixAction::Discard(bounds.start)
    } else {
        PrefixAction::Keep
    }
}

pub(super) fn summarize_bytes(
    matcher: &SearchProgram,
    bytes: &[u8],
    position: &mut BatchPosition,
    options: InputOptions,
    result: &mut FileSearchResult,
) -> bool {
    let diagnostics = SearchDiagnostics::default();
    let at = position.raw_start.saturating_sub(position.bytes);
    let mut stop = false;
    for (index, line) in bytes.split_inclusive(|&byte| byte == b'\n').enumerate() {
        let start = if index == 0 { at } else { 0 };
        if (index > 0 || position.tail_line == OpenLine::Unmatched)
            && matcher
                .standard()
                .find_span_at_with_diagnostics(line, start, &diagnostics)
                .is_some()
        {
            result.matching_lines += 1;
            if options.stop_after_first_match {
                result.progress.enumeration = SearchEnumeration::Limited;
                stop = true;
                break;
            }
        }
    }
    position.tail_line = OpenLine::Unmatched;
    result
        .progress
        .observe_verification(matcher.initial_status(), &diagnostics);
    stop
}

pub(super) fn capture_advanced_prefix(
    matcher: &SearchProgram,
    bytes: &str,
    format: InputView,
    starts: Range<usize>,
    capture: Capture<'_>,
) -> (bool, usize) {
    let offset = capture.state.position.bytes;
    let frontier = offset + starts.end;
    let lower = offset + starts.start;
    let diagnostics = SearchDiagnostics::with_verification_starts(lower..frontier);
    let details = capture.options.capture_details;
    let plan = matcher.standard().plan();
    let consumes_phrase = plan.atoms.len() > 1 || plan.graph.is_some();
    let format = format.at(offset).with_raw_match_start(lower);
    let mut next = frontier;
    let finished = capture.matches(bytes.as_bytes(), true, &diagnostics, |records| {
        let mut consumer_open = true;
        let mut visit = |matched: ProjectedMatch| {
            if matched.routed.matched.span.start >= frontier {
                return false;
            }
            if consumes_phrase {
                next = next.max(matched.routed.matched.span.end);
            }
            consumer_open = records.push(matched);
            consumer_open
        };
        let (_, status) = if details {
            matcher.visit_source_matches(bytes, format, &diagnostics, true, &mut visit)
        } else {
            matcher.visit_matches(bytes, format, &diagnostics, &mut visit)
        };
        (consumer_open, status)
    });
    (finished, next - offset)
}

pub(super) fn capture(
    matcher: &SearchProgram,
    bytes: &[u8],
    starts: Range<usize>,
    more: bool,
    capture: Capture<'_>,
) -> (bool, usize) {
    let at = starts.start;
    let frontier = starts.end;
    let offset = capture.state.position.bytes;
    let options = capture.options;
    let diagnostics = if frontier < bytes.len() {
        SearchDiagnostics::with_verification_starts(starts)
    } else {
        SearchDiagnostics::default()
    };
    let mut next = frontier;
    let finished = capture.matches(bytes, more, &diagnostics, |records| {
        let mut position = 0;
        for line in bytes.split_inclusive(|&byte| byte == b'\n') {
            let relative_start = at.saturating_sub(position);
            let line_text = line.strip_suffix(b"\n").unwrap_or(line);
            let mut settled = true;
            matcher.standard().visit_raw_matches_from(
                line_text,
                relative_start,
                &diagnostics,
                options.capture_details,
                |matched, mut route, alternatives| {
                    if position + matched.span.start >= frontier {
                        return false;
                    }
                    next = next.max(position + matched.span.end);
                    if matcher.standard().plan().graph.is_none() {
                        route.clear();
                    }
                    let base = offset + position;
                    let routed = shifted(
                        RoutedMatch {
                            matched,
                            query_atom_indices: route,
                        },
                        base,
                    );
                    settled = records.push(ProjectedMatch {
                        routed,
                        fragments: Vec::new(),
                        atoms: Vec::new(),
                        recovered: false,
                        recoveries: Vec::new(),
                        precision: Vec::new(),
                        alternatives: alternatives
                            .into_iter()
                            .map(|route| shifted(route, base).into())
                            .collect(),
                    });
                    settled
                },
            );
            if !settled {
                return (false, SearchStatus::Complete);
            }
            position += line.len();
        }
        (true, SearchStatus::Complete)
    });
    (finished, next)
}

pub(super) fn shifted(mut route: RoutedMatch, offset: usize) -> RoutedMatch {
    route.matched.span.start += offset;
    route.matched.span.end += offset;
    for atom in &mut route.matched.atoms {
        atom.core.start += offset;
        atom.core.end += offset;
        atom.token.start += offset;
        atom.token.end += offset;
    }
    route
}
use std::ops::Range;
