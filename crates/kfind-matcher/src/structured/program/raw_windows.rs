use std::iter::Peekable;
use std::vec::IntoIter;

use grep_matcher::{LineTerminator, Matcher as _};

use super::{
    InputView, ProjectedMatch, ProjectionDetails, SearchDiagnostics, SearchProgram, SearchStatus,
};

const READ_BYTES: usize = 64 * 1024;

pub(super) fn merge<'source>(
    program: &SearchProgram,
    source: &'source str,
    raw_view: InputView,
    regions: &mut dyn Iterator<Item = (&'source str, InputView)>,
    diagnostics: &SearchDiagnostics,
    (details, end): (ProjectionDetails, usize),
    emit: &mut dyn FnMut(ProjectedMatch) -> bool,
) -> (bool, SearchStatus, usize) {
    let mut windows = Windows {
        program,
        source,
        view: raw_view,
        diagnostics,
        details,
        end,
        at: raw_view
            .match_start()
            .saturating_sub(raw_view.source_offset()),
        window_start: 0,
        read_end: 0,
        matches: Vec::new().into_iter().peekable(),
        status: program.initial_status(),
    };
    let mut formatted_status = program.initial_status();
    for (region, view) in regions {
        if !windows.emit_before((view.source_offset(), 0), emit) {
            return (
                false,
                formatted_status.max(windows.status),
                windows.next_start(),
            );
        }
        let (finished, status) =
            program.visit_projected(region, view, diagnostics, details, |formatted| {
                let compare = key(&formatted);
                if !windows.emit_before(compare, emit) {
                    return false;
                }
                if let Some(hit) = windows.matches.peek_mut().filter(|hit| key(hit) == compare) {
                    hit.merge_analysis(formatted, details == ProjectionDetails::All);
                    true
                } else {
                    emit(formatted)
                }
            });
        formatted_status = formatted_status.max(status);
        if !finished {
            return (
                false,
                formatted_status.max(windows.status),
                windows.next_start(),
            );
        }
    }
    loop {
        windows.advance_through(usize::MAX);
        let Some(hit) = windows.matches.next() else {
            return (
                true,
                formatted_status.max(windows.status),
                windows.next_start(),
            );
        };
        if !emit(hit) {
            return (
                false,
                formatted_status.max(windows.status),
                windows.next_start(),
            );
        }
    }
}

fn key(hit: &ProjectedMatch) -> (usize, usize) {
    let span = &hit.routed.matched.span;
    (span.start, span.end)
}

struct Windows<'source> {
    program: &'source SearchProgram,
    source: &'source str,
    view: InputView,
    diagnostics: &'source SearchDiagnostics,
    details: ProjectionDetails,
    end: usize,
    at: usize,
    window_start: usize,
    read_end: usize,
    matches: Peekable<IntoIter<ProjectedMatch>>,
    status: SearchStatus,
}

impl Windows<'_> {
    fn next_start(&self) -> usize {
        self.view.source_offset() + self.at
    }

    fn emit_before(
        &mut self,
        position: (usize, usize),
        emit: &mut dyn FnMut(ProjectedMatch) -> bool,
    ) -> bool {
        loop {
            self.advance_through(position.0);
            if self.matches.peek().is_none_or(|hit| key(hit) >= position) {
                return true;
            }
            if !emit(self.matches.next().expect("peeked raw match")) {
                return false;
            }
        }
    }

    fn advance_through(&mut self, position: usize) {
        while self.matches.peek().is_none()
            && self.read_end < self.source.len()
            && self.next_start() <= position
            && self.next_start() < self.end
        {
            self.fill();
        }
    }

    fn fill(&mut self) {
        let at = self.at - self.window_start;
        let line_local =
            self.program.standard.line_terminator() == Some(LineTerminator::byte(b'\n'));
        let (discard, frontier) = loop {
            self.read_end = self.source.ceil_char_boundary(
                self.read_end
                    .saturating_add(READ_BYTES)
                    .min(self.source.len()),
            );
            if !line_local || self.read_end == self.source.len() {
                self.read_end = self.source.len();
                let remaining = self.read_end - self.window_start;
                break (remaining, remaining);
            }
            let window = &self.source[self.window_start..self.read_end];
            if let Some(end) = window.get(at..).and_then(|tail| tail.rfind('\n')) {
                let end = at + end + 1;
                self.read_end = self.window_start + end;
                break (end, end);
            }
            let bounds = if self.program.is_advanced() {
                self.program.advanced_raw_frontier(window, at)
            } else {
                self.program.standard_raw_frontier(window.as_bytes(), at)
            };
            if let Some(bounds) = bounds {
                break (bounds.start, bounds.end);
            }
        };
        let base = self.view.source_offset() + self.window_start;
        let accepted = self.end.min(base + frontier);
        let diagnostics = self
            .diagnostics
            .for_verification_starts(base + at..accepted);
        let view = self
            .view
            .at(self.window_start)
            .with_raw_match_start(base + at);
        let mut next = accepted;
        let mut matches = Vec::new();
        let (_, status) = self.program.visit_projected(
            &self.source[self.window_start..self.read_end],
            view,
            &diagnostics,
            self.details,
            |hit| {
                let span = &hit.routed.matched.span;
                if span.start >= accepted {
                    return false;
                }
                let plan = self.program.standard.plan();
                if !self.program.is_advanced() || plan.atoms.len() > 1 || plan.graph.is_some() {
                    next = next.max(span.end);
                }
                matches.push(hit);
                true
            },
        );
        if diagnostics.structural_verification_incomplete() {
            self.diagnostics.record_unavailable();
        }
        self.status = self.status.max(status);
        self.window_start += discard;
        self.at = next - self.view.source_offset();
        self.matches = matches.into_iter().peekable();
    }
}

#[cfg(all(test, feature = "robust"))]
mod tests {
    use std::sync::Arc;

    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    use super::*;
    use crate::structured::{InputScope, SearchFeatures};

    #[test]
    fn auto_merges_windows_with_the_same_ranges_routes_and_evidence() {
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let compile = CompileOptions::default();
        let example = "답이 아니라면 고친다. 답이 **아니라면** 고친다. 아**니**라면 고친다. 아니라면 아니라면 고친다. ";
        let view = InputScope::Auto.for_extension("md").at(29);
        let policies = [(false, false), (true, false), (false, true), (true, true)];
        for (fuzzy, precise) in policies {
            if precise && !cfg!(feature = "contextual-evidence") {
                continue;
            }
            let features =
                SearchFeatures::validate(compile.boundary, compile.normalization, fuzzy, precise)
                    .unwrap();
            for query in [
                "adj:아니다",
                "adj:아니다 adj:아니다",
                "adj:아니다 (v:고치다|adj:아니다)",
            ] {
                let plan = compile_query(query, &compile, &analyzer).unwrap();
                let program = SearchProgram::compile(Arc::new(plan), None, features, None).unwrap();
                for separator in ["", "\n\n"] {
                    let mut source = String::new();
                    for offset in [0, 59_000, 64_510, 126_000, 198_000] {
                        source.extend(std::iter::repeat_n(
                            "외부 ",
                            (offset - source.len()) / "외부 ".len(),
                        ));
                        source.push_str(example);
                        source.push_str(separator);
                    }
                    compare_with_collection(&program, view, &source, query);
                }
            }
        }
    }

    fn compare_with_collection(
        program: &SearchProgram,
        view: InputView,
        source: &str,
        query: &str,
    ) {
        let mut expected = Vec::new();
        let expected_diagnostics = SearchDiagnostics::default();
        let view = program.line_local_view(view);
        let mut regions = view
            .presentation_sections(source)
            .map(|(range, view)| (&source[range.clone()], view.at(range.start)));
        let baseline = program.merge_formatted_regions(
            source,
            view.raw_pass(),
            &mut regions,
            &expected_diagnostics,
            ProjectionDetails::All,
            &mut |hit| {
                expected.push(hit);
                true
            },
        );
        let mut actual = Vec::new();
        let diagnostics = SearchDiagnostics::default();
        let result = program.visit_source_matches(source, view, &diagnostics, true, |hit| {
            actual.push(hit);
            true
        });
        assert!(expected.len() >= 5, "{query}");
        assert_eq!(result, baseline, "{query}");
        assert_eq!(actual, expected, "{query}");
        assert_eq!(
            diagnostics.structural_verification_incomplete(),
            expected_diagnostics.structural_verification_incomplete()
        );
        for limit in [1, 5] {
            let mut visited = Vec::new();
            let (finished, _) = program.visit_source_matches(
                source,
                view,
                &SearchDiagnostics::default(),
                true,
                |hit| {
                    visited.push(hit);
                    visited.len() < limit
                },
            );
            assert!(!finished);
            assert_eq!(visited, expected[..limit]);
        }
    }

    #[test]
    fn detailed_recovery_retains_candidates_across_a_long_logical_line() {
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let compile = CompileOptions::default();
        let source = "답이 아니라면 고친다 아니라면 고친다 자료를 검증했다 ".repeat(3_100);
        for query in ["adj:아니다", "adj:아니다 (v:고치다|v:검증하다)"] {
            let plan = compile_query(query, &compile, &analyzer).unwrap();
            let features = SearchFeatures::validate(
                compile.boundary,
                compile.normalization,
                true,
                cfg!(feature = "contextual-evidence"),
            )
            .unwrap();
            let program = SearchProgram::compile(Arc::new(plan), None, features, None).unwrap();
            let evaluate = |scope: InputScope| {
                let mut hits = Vec::new();
                let diagnostics = SearchDiagnostics::default();
                let result = program.visit_source_matches(
                    &source,
                    scope.for_extension("md"),
                    &diagnostics,
                    true,
                    |hit| {
                        hits.push(hit);
                        true
                    },
                );
                (
                    hits,
                    result,
                    diagnostics.structural_verification_incomplete(),
                )
            };
            let raw = evaluate(InputScope::Raw);
            let text = evaluate(InputScope::Text);
            assert!(
                raw.0
                    .iter()
                    .any(|hit| hit.routed.matched.span.start > 128 * 1024),
                "{query}"
            );
            assert_eq!(raw.0.len(), text.0.len(), "{query}");
            for (raw, text) in raw.0.iter().zip(&text.0) {
                assert_eq!(raw, text, "{query}");
            }
            assert_eq!((raw.1, raw.2), (text.1, text.2), "{query}");
        }
    }
}
