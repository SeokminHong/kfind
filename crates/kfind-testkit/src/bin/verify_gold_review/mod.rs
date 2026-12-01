use std::ops::Range;

use kfind_data::FixturePos;
use kfind_query::{BoundaryPolicy, PhraseMatch};

#[derive(PartialEq, Eq)]
pub(super) struct Check<'a> {
    pub fixture: &'a str,
    pub case: &'a str,
    pub query: &'a str,
    pub pos: FixturePos,
    pub boundary: BoundaryPolicy,
    pub expectation: &'a str,
    pub target: Option<Range<usize>>,
    pub text: &'a str,
}

#[derive(Default)]
pub(super) struct ReviewedDifferences<'a> {
    entries: Vec<(Check<'a>, Vec<Range<usize>>)>,
}

pub(super) const BASE_GOLD: &str = "기본 gold";
pub(super) const HEADER: &str = "검사\t사례 ID\t질의\t품사\t경계\t기대 종류\t검사 범위\t전체 반환\t추가 반환\t유형\t근거\t보고서 절\t원문";

impl<'a> ReviewedDifferences<'a> {
    pub fn parse(input: &'a str) -> Result<Self, String> {
        let mut lines = input.lines();
        if lines.next() != Some(HEADER) {
            return Err("invalid reviewed-differences header".into());
        }
        let mut entries = Vec::new();
        for (index, line) in lines.enumerate() {
            let invalid = || format!("invalid reviewed-differences row {}", index + 2);
            let fields = line.split('\t').collect::<Vec<_>>();
            let [
                fixture,
                id,
                query,
                pos,
                boundary,
                expectation,
                target,
                actual,
                _,
                kind,
                reason,
                section,
                text,
            ] = fields.as_slice()
            else {
                return Err(invalid());
            };
            if [fixture, id, query, reason, section, text]
                .iter()
                .any(|field| field.is_empty())
                || !matches!(*kind, "1" | "2" | "3" | "4" | "5" | "6" | "7")
                || !matches!(
                    *expectation,
                    "no-match" | "no-match-both" | "only-exact" | "smart-only-exact"
                )
            {
                return Err(invalid());
            }
            let (case, target) = if *fixture == BASE_GOLD {
                let (feature, _) = id.split_once(':').ok_or_else(invalid)?;
                if *target != "문장 단위" || *expectation != "no-match" {
                    return Err(invalid());
                }
                (feature, None)
            } else {
                (*id, Some(parse_span(target, text).ok_or_else(invalid)?))
            };
            let boundary = match *boundary {
                "Smart" => BoundaryPolicy::Smart,
                "Any" => BoundaryPolicy::Any,
                _ => return Err(invalid()),
            };
            let returned = actual
                .split(", ")
                .map(|span| parse_span(span, text).ok_or_else(invalid))
                .collect::<Result<Vec<_>, _>>()?;
            let check = Check {
                fixture,
                case,
                query,
                pos: FixturePos::parse(pos).ok_or_else(invalid)?,
                boundary,
                expectation,
                target,
                text,
            };
            if entries.iter().any(|(prior, _)| prior == &check) {
                return Err(format!("duplicate reviewed-differences row {}", index + 2));
            }
            entries.push((check, returned));
        }
        Ok(Self { entries })
    }

    pub fn contains_check(&self, check: &Check<'_>) -> bool {
        self.entries.iter().any(|(entry, _)| entry == check)
    }

    pub fn accepts(&self, check: &Check<'_>, actual: &[PhraseMatch]) -> bool {
        self.entries.iter().any(|(entry, expected)| {
            entry == check && actual.iter().map(|matched| &matched.span).eq(expected)
        })
    }
}

fn parse_span(value: &str, text: &str) -> Option<Range<usize>> {
    let (start, end) = value.split_once("..")?;
    let span = start.parse().ok()?..end.parse().ok()?;
    (!text.get(span.clone())?.is_empty()).then_some(span)
}
