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
    entries: Vec<Review<'a>>,
}

struct Review<'a> {
    check: Check<'a>,
    returned: Vec<Range<usize>>,
    line: usize,
    verified: bool,
}

pub(super) const BASE_GOLD: &str = "기본 gold";
pub(super) const HEADER: &str = "검사\t사례 ID\t질의\t품사\t경계\t기대 종류\t검사 범위\t전체 반환\t추가 반환\t유형\t근거\t보고서 절\t원문";

impl<'a> ReviewedDifferences<'a> {
    pub fn parse(input: &'a str) -> Result<Self, String> {
        let mut lines = input.lines();
        if lines.next() != Some(HEADER) {
            return Err("invalid reviewed-differences header".into());
        }
        let mut entries: Vec<Review<'_>> = Vec::new();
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
            if entries.iter().any(|prior| prior.check == check) {
                return Err(format!("duplicate reviewed-differences row {}", index + 2));
            }
            entries.push(Review {
                check,
                returned,
                line: index + 2,
                verified: false,
            });
        }
        Ok(Self { entries })
    }

    pub fn contains_check(&self, check: &Check<'_>) -> bool {
        self.entries.iter().any(|review| &review.check == check)
    }

    pub fn verify_difference(&mut self, check: &Check<'_>, actual: &[PhraseMatch]) -> bool {
        let Some(review) = self
            .entries
            .iter_mut()
            .find(|review| &review.check == check)
        else {
            return false;
        };
        if !actual
            .iter()
            .map(|matched| &matched.span)
            .eq(&review.returned)
        {
            return false;
        }
        review.verified = true;
        true
    }

    pub fn ensure_all_verified(&self) -> Result<(), String> {
        let unverified: Vec<_> = self
            .entries
            .iter()
            .filter(|review| !review.verified)
            .map(|review| {
                format!(
                    "row {}: {} {} {:?}, query={:?}, target={:?}",
                    review.line,
                    review.check.fixture,
                    review.check.case,
                    review.check.boundary,
                    review.check.query,
                    review.check.target,
                )
            })
            .collect();
        if unverified.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "reviewed-differences entries not reproduced:\n{}",
                unverified.join("\n")
            ))
        }
    }
}

fn parse_span(value: &str, text: &str) -> Option<Range<usize>> {
    let (start, end) = value.split_once("..")?;
    let span = start.parse().ok()?..end.parse().ok()?;
    (!text.get(span.clone())?.is_empty()).then_some(span)
}
