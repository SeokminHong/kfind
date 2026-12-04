use kfind_matcher::structured::{InputView, ProjectedMatch, SearchEnumeration, SearchProgram};
use kfind_matcher::{SearchDiagnostics, SearchStatus};
use kfind_query::RoutedMatch;

use super::{BatchPosition, Capture, FileSearchResult, InputOptions, OpenLine};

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

fn shifted(mut route: RoutedMatch, offset: usize) -> RoutedMatch {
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
