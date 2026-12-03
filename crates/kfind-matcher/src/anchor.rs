use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{collections::HashMap, error::Error, fmt, mem, ops::Range};

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, FindOverlappingIter, MatchKind};
use memchr::memmem::Finder;

const LAZY_AUTOMATON_WORK_BYTES: usize = 256 * 1024;
const MIN_AUTOMATON_INPUT_BYTES: usize = 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnchorHit {
    pub anchor_index: usize,
    pub span: Range<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnchorBuildLimits {
    pub max_anchors: usize,
    pub max_memory_bytes: usize,
}

impl Default for AnchorBuildLimits {
    fn default() -> Self {
        Self {
            max_anchors: 4_096,
            max_memory_bytes: 64 * 1024 * 1024,
        }
    }
}

#[derive(Debug)]
pub enum AnchorEngine {
    One {
        finder: Box<Finder<'static>>,
        anchor_len: usize,
    },
    Many {
        finders: Box<[Finder<'static>]>,
        automaton: OnceLock<Option<AhoCorasick>>,
        searched_work_bytes: AtomicUsize,
        max_memory_bytes: usize,
    },
}

impl AnchorEngine {
    pub fn new(anchors: &[Box<[u8]>]) -> Result<Self, AnchorBuildError> {
        Self::new_with_limits(anchors, AnchorBuildLimits::default())
    }

    pub fn new_with_limits(
        anchors: &[Box<[u8]>],
        limits: AnchorBuildLimits,
    ) -> Result<Self, AnchorBuildError> {
        validate_anchors(anchors, limits.max_anchors)?;
        Self::build(anchors, limits)
    }

    pub(crate) fn from_unique_anchors(
        anchors: &[&[u8]],
        limits: AnchorBuildLimits,
    ) -> Result<Self, AnchorBuildError> {
        if !anchors.is_empty() {
            validate_anchor_count(anchors.len(), limits.max_anchors)?;
        }
        if let Some(index) = anchors.iter().position(|anchor| anchor.is_empty()) {
            return Err(AnchorBuildError::EmptyAnchor(index));
        }
        Self::build(anchors, limits)
    }

    fn build(
        anchors: &[impl AsRef<[u8]>],
        limits: AnchorBuildLimits,
    ) -> Result<Self, AnchorBuildError> {
        if anchors.len() == 1 {
            let anchor = anchors[0].as_ref();
            let engine = Self::One {
                finder: Box::new(Finder::new(anchor).into_owned()),
                anchor_len: anchor.len(),
            };
            return enforce_memory_limit(engine, limits.max_memory_bytes);
        }

        let finders = anchors
            .iter()
            .map(|anchor| Finder::new(anchor.as_ref()).into_owned())
            .collect::<Box<[_]>>();
        enforce_memory_limit(
            Self::Many {
                finders,
                automaton: OnceLock::new(),
                searched_work_bytes: AtomicUsize::new(0),
                max_memory_bytes: limits.max_memory_bytes,
            },
            limits.max_memory_bytes,
        )
    }

    pub fn hits<'engine, 'haystack>(
        &'engine self,
        haystack: &'haystack [u8],
        at: usize,
    ) -> AnchorHits<'engine, 'haystack> {
        if at > haystack.len() {
            return AnchorHits::Empty;
        }

        match self {
            Self::One { finder, anchor_len } => AnchorHits::One {
                finder,
                haystack,
                cursor: at,
                anchor_len: *anchor_len,
            },
            Self::Many {
                finders,
                automaton,
                searched_work_bytes,
                max_memory_bytes,
            } => {
                let matcher = automaton_for_search(
                    finders,
                    automaton,
                    searched_work_bytes,
                    *max_memory_bytes,
                    haystack.len() - at,
                );
                match matcher {
                    Some(matcher) => AnchorHits::Many {
                        offset: at,
                        matches: matcher.find_overlapping_iter(&haystack[at..]),
                    },
                    None => AnchorHits::Direct(DirectAnchorHits::new(finders, haystack, at)),
                }
            }
        }
    }

    pub(crate) fn first_line_local_start(&self, haystack: &[u8]) -> Option<usize> {
        match self {
            Self::One { finder, .. } => finder.find(haystack),
            Self::Many {
                finders,
                automaton,
                searched_work_bytes,
                max_memory_bytes,
            } => {
                if let Some(matcher) = automaton_for_search(
                    finders,
                    automaton,
                    searched_work_bytes,
                    *max_memory_bytes,
                    haystack.len(),
                ) {
                    // Ties may choose another anchor ending at the same byte.
                    // A line-local anchor cannot move the result to another line.
                    return matcher.find(haystack).map(|hit| hit.start());
                }
                finders
                    .iter()
                    .filter_map(|finder| {
                        let start = finder.find(haystack)?;
                        Some((start + finder.needle().len(), start))
                    })
                    .min()
                    .map(|(_, start)| start)
            }
        }
    }

    #[must_use]
    pub fn memory_usage(&self) -> usize {
        match self {
            Self::One { anchor_len, .. } => *anchor_len,
            Self::Many {
                finders, automaton, ..
            } => {
                direct_memory_usage(finders)
                    + automaton
                        .get()
                        .and_then(Option::as_ref)
                        .map_or(0, AhoCorasick::memory_usage)
            }
        }
    }

    #[cfg(test)]
    fn find_overlapping(&self, haystack: &[u8], at: usize) -> Vec<AnchorHit> {
        self.hits(haystack, at).collect()
    }
}

fn automaton_for_search<'a>(
    finders: &[Finder<'static>],
    automaton: &'a OnceLock<Option<AhoCorasick>>,
    searched_work_bytes: &AtomicUsize,
    max_memory_bytes: usize,
    searched_bytes: usize,
) -> Option<&'a AhoCorasick> {
    let work_bytes = searched_bytes.saturating_mul(finders.len());
    let previous_work = searched_work_bytes
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            Some(current.saturating_add(work_bytes))
        })
        .unwrap_or_else(|current| current);
    let total_work = previous_work.saturating_add(work_bytes);
    // Building an automaton also scales with the number of anchors. A large
    // plan needs to see enough source even when one short search costs many scans.
    let promotion_work =
        LAZY_AUTOMATON_WORK_BYTES.max(MIN_AUTOMATON_INPUT_BYTES.saturating_mul(finders.len()));
    (total_work >= promotion_work)
        .then(|| automaton.get_or_init(|| build_automaton(finders, max_memory_bytes)))
        .and_then(Option::as_ref)
}

pub enum AnchorHits<'engine, 'haystack> {
    Empty,
    One {
        finder: &'engine Finder<'static>,
        haystack: &'haystack [u8],
        cursor: usize,
        anchor_len: usize,
    },
    Many {
        offset: usize,
        matches: FindOverlappingIter<'engine, 'haystack>,
    },
    Direct(DirectAnchorHits<'engine, 'haystack>),
}

impl Iterator for AnchorHits<'_, '_> {
    type Item = AnchorHit;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Empty => None,
            Self::One {
                finder,
                haystack,
                cursor,
                anchor_len,
            } => {
                let relative_start = finder.find(&haystack[*cursor..])?;
                let start = *cursor + relative_start;
                *cursor = start + 1;
                Some(AnchorHit {
                    anchor_index: 0,
                    span: start..start + *anchor_len,
                })
            }
            Self::Many { offset, matches } => matches.next().map(|matched| AnchorHit {
                anchor_index: matched.pattern().as_usize(),
                span: *offset + matched.start()..*offset + matched.end(),
            }),
            Self::Direct(matches) => matches.next(),
        }
    }
}

pub struct DirectAnchorHits<'engine, 'haystack> {
    finders: &'engine [Finder<'static>],
    haystack: &'haystack [u8],
    next_starts: Box<[Option<usize>]>,
}

impl<'engine, 'haystack> DirectAnchorHits<'engine, 'haystack> {
    fn new(finders: &'engine [Finder<'static>], haystack: &'haystack [u8], at: usize) -> Self {
        let next_starts = finders
            .iter()
            .map(|finder| finder.find(&haystack[at..]).map(|start| at + start))
            .collect();
        Self {
            finders,
            haystack,
            next_starts,
        }
    }
}

impl Iterator for DirectAnchorHits<'_, '_> {
    type Item = AnchorHit;

    fn next(&mut self) -> Option<Self::Item> {
        let (anchor_index, start) = self
            .next_starts
            .iter()
            .enumerate()
            .filter_map(|(index, start)| start.map(|start| (index, start)))
            .min_by_key(|(index, start)| (start + self.finders[*index].needle().len(), *start))?;
        let anchor_len = self.finders[anchor_index].needle().len();
        let next_at = start.saturating_add(1);
        self.next_starts[anchor_index] = self.finders[anchor_index]
            .find(&self.haystack[next_at..])
            .map(|next| next_at + next);
        Some(AnchorHit {
            anchor_index,
            span: start..start + anchor_len,
        })
    }
}

fn build_automaton(finders: &[Finder<'static>], max_memory_bytes: usize) -> Option<AhoCorasick> {
    let matcher = AhoCorasickBuilder::new()
        .match_kind(MatchKind::Standard)
        .build(finders.iter().map(Finder::needle))
        .ok()?;
    (direct_memory_usage(finders).saturating_add(matcher.memory_usage()) <= max_memory_bytes)
        .then_some(matcher)
}

fn direct_memory_usage(finders: &[Finder<'static>]) -> usize {
    mem::size_of_val(finders)
        .saturating_add(finders.iter().map(|finder| finder.needle().len()).sum())
}

#[derive(Debug, Eq, PartialEq)]
pub enum AnchorBuildError {
    EmptySet,
    EmptyAnchor(usize),
    TooManyAnchors { actual: usize, limit: usize },
    MemoryLimit { estimated: usize, limit: usize },
    DuplicateAnchor { first: usize, duplicate: usize },
    Build(String),
}

impl fmt::Display for AnchorBuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySet => formatter.write_str("an anchor engine requires at least one anchor"),
            Self::EmptyAnchor(index) => write!(formatter, "anchor {index} is empty"),
            Self::TooManyAnchors { actual, limit } => {
                write!(formatter, "anchor count {actual} exceeds limit {limit}")
            }
            Self::MemoryLimit { estimated, limit } => write!(
                formatter,
                "anchor matcher requires approximately {estimated} bytes; limit is {limit}"
            ),
            Self::DuplicateAnchor { first, duplicate } => write!(
                formatter,
                "anchor {duplicate} duplicates anchor {first}; merge branch origins before matching"
            ),
            Self::Build(message) => write!(formatter, "failed to build anchor matcher: {message}"),
        }
    }
}

impl Error for AnchorBuildError {}

fn validate_anchor_count(count: usize, max_anchors: usize) -> Result<(), AnchorBuildError> {
    if count == 0 {
        return Err(AnchorBuildError::EmptySet);
    }
    if count > max_anchors {
        return Err(AnchorBuildError::TooManyAnchors {
            actual: count,
            limit: max_anchors,
        });
    }
    Ok(())
}

fn validate_anchors(anchors: &[Box<[u8]>], max_anchors: usize) -> Result<(), AnchorBuildError> {
    validate_anchor_count(anchors.len(), max_anchors)?;
    let mut seen = HashMap::<&[u8], usize>::with_capacity(anchors.len());
    for (index, anchor) in anchors.iter().enumerate() {
        if anchor.is_empty() {
            return Err(AnchorBuildError::EmptyAnchor(index));
        }
        if let Some(first) = seen.insert(anchor, index) {
            return Err(AnchorBuildError::DuplicateAnchor {
                first,
                duplicate: index,
            });
        }
    }
    Ok(())
}

fn enforce_memory_limit(
    engine: AnchorEngine,
    max_memory_bytes: usize,
) -> Result<AnchorEngine, AnchorBuildError> {
    let estimated = engine.memory_usage();
    if estimated > max_memory_bytes {
        return Err(AnchorBuildError::MemoryLimit {
            estimated,
            limit: max_memory_bytes,
        });
    }
    Ok(engine)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchors(values: &[&str]) -> Vec<Box<[u8]>> {
        values.iter().map(|value| value.as_bytes().into()).collect()
    }

    #[test]
    fn first_line_local_anchor_preserves_the_first_candidate_line() {
        let matcher = AnchorEngine::new(&anchors(&["권한", "접근권한", "행정"])).unwrap();
        let head = b"first line\n";
        let body = "사용자 접근권한\n행정".as_bytes();
        let mut text = [head, body].concat();
        for minimum_bytes in [0, LAZY_AUTOMATON_WORK_BYTES] {
            text.resize(text.len().max(minimum_bytes), b' ');
            let start = matcher.first_line_local_start(&text).unwrap();
            assert!((head.len()..head.len() + "사용자 접근권한".len()).contains(&start));
        }
    }

    #[test]
    fn one_anchor_reports_overlapping_hits() {
        let matcher = AnchorEngine::new(&anchors(&["aba"])).unwrap();

        assert_eq!(
            matcher.find_overlapping(b"ababa", 0),
            [
                AnchorHit {
                    anchor_index: 0,
                    span: 0..3,
                },
                AnchorHit {
                    anchor_index: 0,
                    span: 2..5,
                },
            ]
        );
    }

    #[test]
    fn many_anchors_preserve_pattern_indices() {
        let matcher = AnchorEngine::new(&anchors(&["걸어", "걸었"])).unwrap();
        let haystack = "걸어서 걸었다".as_bytes();

        assert_eq!(
            matcher.find_overlapping(haystack, 0),
            [
                AnchorHit {
                    anchor_index: 0,
                    span: 0..6,
                },
                AnchorHit {
                    anchor_index: 1,
                    span: 10..16,
                },
            ]
        );
    }

    #[test]
    fn direct_hits_preserve_standard_overlapping_order() {
        let values = anchors(&["a", "ab", "ba", "aba"]);
        let matcher = AnchorEngine::new(&values).unwrap();
        let reference = AhoCorasickBuilder::new()
            .match_kind(MatchKind::Standard)
            .build(&values)
            .unwrap()
            .find_overlapping_iter(b"ababa")
            .map(|matched| AnchorHit {
                anchor_index: matched.pattern().as_usize(),
                span: matched.start()..matched.end(),
            })
            .collect::<Vec<_>>();

        assert_eq!(matcher.find_overlapping(b"ababa", 0), reference);
    }

    #[test]
    fn repeated_search_promotes_many_anchors_to_an_automaton() {
        let matcher = AnchorEngine::new(&anchors(&["needle", "other"])).unwrap();
        let haystack = vec![b'x'; LAZY_AUTOMATON_WORK_BYTES / 2];

        assert!(matcher.find_overlapping(&haystack, 0).is_empty());
        let AnchorEngine::Many { automaton, .. } = &matcher else {
            panic!("two anchors must use the adaptive engine");
        };
        assert!(automaton.get().is_some_and(Option::is_some));
    }

    #[test]
    fn short_inputs_amortize_a_large_plan_without_changing_hits() {
        let values = (0..1_024)
            .map(|index| format!("anchor{index}").into_bytes().into_boxed_slice())
            .collect::<Vec<_>>();
        let matcher = AnchorEngine::new(&values).unwrap();
        let AnchorEngine::Many { automaton, .. } = &matcher else {
            panic!("the large plan must use the adaptive engine");
        };
        let mut input = b"anchor18 anchor1023".to_vec();
        input.resize(LAZY_AUTOMATON_WORK_BYTES / values.len(), b' ');
        let direct = matcher.find_overlapping(&input, 0);
        assert!(!direct.is_empty());
        assert!(automaton.get().is_none());

        input.resize(MIN_AUTOMATON_INPUT_BYTES, b' ');
        assert_eq!(matcher.find_overlapping(&input, 0), direct);
        assert!(automaton.get().is_some_and(Option::is_some));
    }

    #[test]
    fn automaton_promotion_preserves_the_matcher_memory_limit() {
        let values = anchors(&["needle", "other"]);
        let direct_memory = AnchorEngine::new(&values).unwrap().memory_usage();
        let matcher = AnchorEngine::new_with_limits(
            &values,
            AnchorBuildLimits {
                max_anchors: values.len(),
                max_memory_bytes: direct_memory,
            },
        )
        .unwrap();
        let haystack = vec![b'x'; LAZY_AUTOMATON_WORK_BYTES / values.len()];

        assert!(matcher.find_overlapping(&haystack, 0).is_empty());
        let AnchorEngine::Many { automaton, .. } = &matcher else {
            panic!("two anchors must use the adaptive engine");
        };
        assert!(automaton.get().is_some_and(Option::is_none));
        assert_eq!(matcher.memory_usage(), direct_memory);
    }

    #[test]
    fn search_start_is_an_absolute_byte_offset() {
        let matcher = AnchorEngine::new(&anchors(&["가"])).unwrap();

        assert_eq!(
            matcher.find_overlapping("가 가".as_bytes(), 3),
            [AnchorHit {
                anchor_index: 0,
                span: 4..7,
            }]
        );
    }

    #[test]
    fn duplicate_anchors_are_rejected() {
        let error = AnchorEngine::new(&anchors(&["걷", "걷"])).unwrap_err();

        assert_eq!(
            error,
            AnchorBuildError::DuplicateAnchor {
                first: 0,
                duplicate: 1,
            }
        );
    }

    #[test]
    fn limits_are_checked_without_truncating() {
        let values = anchors(&["걷", "걸"]);
        let count_error = AnchorEngine::new_with_limits(
            &values,
            AnchorBuildLimits {
                max_anchors: 1,
                max_memory_bytes: usize::MAX,
            },
        )
        .unwrap_err();
        assert_eq!(
            count_error,
            AnchorBuildError::TooManyAnchors {
                actual: 2,
                limit: 1,
            }
        );

        let memory_error = AnchorEngine::new_with_limits(
            &anchors(&["걷"]),
            AnchorBuildLimits {
                max_anchors: 1,
                max_memory_bytes: 1,
            },
        )
        .unwrap_err();
        assert_eq!(
            memory_error,
            AnchorBuildError::MemoryLimit {
                estimated: "걷".len(),
                limit: 1,
            }
        );
    }
}
