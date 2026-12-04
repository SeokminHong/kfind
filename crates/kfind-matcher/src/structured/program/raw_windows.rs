use std::vec::IntoIter;

use super::{
    InputView, ProjectedMatch, ProjectionDetails, SearchDiagnostics, SearchProgram, SearchStatus,
};

pub(super) const READ_BYTES: usize = 64 * 1024;

pub(super) fn merge<'source>(
    program: &SearchProgram,
    source: &'source str,
    raw_view: InputView,
    regions: &mut dyn Iterator<Item = (&'source str, InputView)>,
    diagnostics: &SearchDiagnostics,
    details: ProjectionDetails,
    emit: &mut dyn FnMut(ProjectedMatch) -> bool,
) -> (bool, SearchStatus) {
    let mut windows = Windows {
        program,
        source,
        view: raw_view,
        diagnostics,
        details,
        at: raw_view
            .match_start()
            .saturating_sub(raw_view.source_offset()),
        window_start: 0,
        read_end: 0,
        matches: Vec::new().into_iter(),
        status: program.initial_status(),
    };
    let mut raw = (&mut windows).peekable();
    let mut formatted_status = program.initial_status();
    let mut consume = |formatted: ProjectedMatch| {
        let compare = key(&formatted);
        while raw.peek().is_some_and(|hit| key(hit) < compare) {
            if !emit(raw.next().expect("peeked raw match")) {
                return false;
            }
        }
        if let Some(hit) = raw.peek_mut().filter(|hit| key(hit) == compare) {
            hit.merge_analysis(formatted, details == ProjectionDetails::All);
            true
        } else {
            emit(formatted)
        }
    };
    for (region, view) in regions {
        let (finished, status) =
            program.visit_projected(region, view, diagnostics, details, &mut consume);
        formatted_status = formatted_status.max(status);
        if !finished {
            return (false, formatted_status.max(windows.status));
        }
    }
    let finished = raw.all(emit);
    (finished, formatted_status.max(windows.status))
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
    at: usize,
    window_start: usize,
    read_end: usize,
    matches: IntoIter<ProjectedMatch>,
    status: SearchStatus,
}

impl Iterator for Windows<'_> {
    type Item = ProjectedMatch;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(hit) = self.matches.next() {
                return Some(hit);
            }
            if self.read_end == self.source.len() {
                return None;
            }
            self.fill();
        }
    }
}

impl Windows<'_> {
    fn fill(&mut self) {
        let at = self.at - self.window_start;
        let (discard, frontier) = loop {
            self.read_end = self.source.ceil_char_boundary(
                self.read_end
                    .saturating_add(READ_BYTES)
                    .min(self.source.len()),
            );
            if self.read_end == self.source.len() {
                let remaining = self.read_end - self.window_start;
                break (remaining, remaining);
            }
            let window = &self.source[self.window_start..self.read_end];
            if let Some(bounds) = self.program.advanced_raw_frontier(window, at) {
                break (bounds.start, bounds.end);
            }
        };
        let base = self.view.source_offset() + self.window_start;
        let accepted = base + frontier;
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
                if plan.atoms.len() > 1 || plan.graph.is_some() {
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
        self.matches = matches.into_iter();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kfind_query::{CompileOptions, LexiconQueryAnalyzer, Lexicons, compile_query};

    use super::*;
    use crate::structured::{InputScope, SearchFeatures};

    #[test]
    fn auto_merges_windows_with_the_same_ranges_routes_and_evidence() {
        let analyzer = LexiconQueryAnalyzer::new(Arc::new(Lexicons::embedded().unwrap()));
        let compile = CompileOptions::default();
        let mut source = String::new();
        let example = "답이 아니라면 고친다. 답이 **아니라면** 고친다. 아**니**라면 고친다. 아니라면 아니라면 고친다. ";
        for offset in [0, 59_000, 64_510, 126_000, 198_000] {
            source.extend(std::iter::repeat_n(
                "외부 ",
                (offset - source.len()) / "외부 ".len(),
            ));
            source.push_str(example);
        }
        let view = InputScope::Auto.for_extension("md").at(29);
        let policies = [(true, false), (false, true), (true, true)];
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
                let mut expected = Vec::new();
                let expected_diagnostics = SearchDiagnostics::default();
                let view = program.line_local_view(view);
                let mut regions = view
                    .presentation_sections(&source)
                    .map(|(range, view)| (&source[range.clone()], view.at(range.start)));
                let baseline = program.merge_formatted_regions(
                    &source,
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
                let result =
                    program.visit_source_matches(&source, view, &diagnostics, true, |hit| {
                        actual.push(hit);
                        true
                    });
                assert!(expected.len() >= 5, "{query} {fuzzy}/{precise}");
                assert_eq!(result, baseline, "{query} {fuzzy}/{precise}");
                assert_eq!(actual, expected, "{query} {fuzzy}/{precise}");
                assert_eq!(
                    diagnostics.structural_verification_incomplete(),
                    expected_diagnostics.structural_verification_incomplete()
                );
            }
        }
    }
}
