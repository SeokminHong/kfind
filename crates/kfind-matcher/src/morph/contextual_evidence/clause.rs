use std::ops::Range;

use kfind_data::{FrameMarker, PredicateFrames};
use kfind_morph::{LocalSyntaxRole, is_syntax_line_break};

use super::{ContextualSentence, FrameSupport, PredicateIdentity};

/// A typed clause ending that can attach to the candidate governor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContextualClauseArgument {
    /// Source coordinates of the observed predicate, which may cover only part of the clause.
    pub predicate: Range<usize>,
    pub marker: Box<str>,
    pub frame_support: FrameSupport,
}

pub(super) struct ClauseMarker<'a> {
    predicate: Range<usize>,
    surface: &'a str,
    quotation: bool,
}

pub(super) fn preceding_markers<'a>(
    sentence: &'a ContextualSentence<'_, '_>,
    governor_start: usize,
) -> Vec<ClauseMarker<'a>> {
    let paths = &sentence.syntax.paths;
    let text = sentence.window.normalized();
    let mut right = governor_start;
    let mut cursor = paths.partition_point(|path| path.token.start < right);
    let (token, preceding) = loop {
        let Some(previous) = paths[..cursor].last() else {
            return Vec::new();
        };
        let token = &previous.token;
        if !text[token.end..right]
            .chars()
            .all(|character| character.is_whitespace() && !is_syntax_line_break(character))
        {
            return Vec::new();
        }
        let first = paths[..cursor].partition_point(|path| path.token.start < token.start);
        let group = &paths[first..cursor];
        if !group
            .iter()
            .all(|path| path.role == LocalSyntaxRole::Adverbial)
        {
            break (token, group);
        }
        cursor = first;
        right = token.start;
    };
    let Some(predicate) = sentence.window.original_span(token.clone()) else {
        return Vec::new();
    };
    let mut markers: Vec<ClauseMarker<'_>> = Vec::new();
    for path in preceding {
        if path.role != LocalSyntaxRole::Connective {
            continue;
        }
        let Some(marker) = path.connective_ending(text) else {
            continue;
        };
        let quotation = ["다고", "라고", "냐고", "자고"]
            .into_iter()
            .any(|suffix| marker.ends_with(suffix));
        if (!quotation && marker != "기로") || markers.iter().any(|other| other.surface == marker)
        {
            continue;
        }
        markers.push(ClauseMarker {
            predicate: predicate.clone(),
            surface: marker,
            quotation,
        });
    }
    markers
}

pub(super) fn arguments(
    markers: &[ClauseMarker<'_>],
    identity: Option<&PredicateIdentity>,
    frames: Option<&PredicateFrames>,
) -> Vec<ContextualClauseArgument> {
    markers
        .iter()
        .map(|marker| ContextualClauseArgument {
            predicate: marker.predicate.clone(),
            marker: marker.surface.into(),
            frame_support: compare_marker(frames, identity, marker.surface, marker.quotation),
        })
        .collect()
}

fn compare_marker(
    frames: Option<&PredicateFrames>,
    identity: Option<&PredicateIdentity>,
    observed: &str,
    quotation: bool,
) -> FrameSupport {
    let Some(frames) = frames else {
        return FrameSupport::ResourceUnavailable;
    };
    let Some(identity) = identity else {
        return FrameSupport::IdentityUnresolved;
    };
    let mut has_pattern = false;
    let mut partial = false;
    for pattern in frames
        .lookup(&identity.lemma, identity.pos)
        .iter()
        .flat_map(|sense| &sense.patterns)
    {
        has_pattern = true;
        let matches = pattern
            .slots
            .iter()
            .flat_map(|slot| &slot.markers)
            .any(|marker| {
                let FrameMarker::ClauseEnding(marker) = marker else {
                    return false;
                };
                let marker = marker.trim_start_matches('-');
                marker == observed || (quotation && marker == "고")
            });
        if matches {
            if pattern.unresolved.is_empty() {
                return FrameSupport::ObservedCasesSupported;
            }
            partial = true;
        }
    }
    match (has_pattern, partial) {
        (false, _) => FrameSupport::NoRecordedPattern,
        (true, true) => FrameSupport::Partial,
        (true, false) => FrameSupport::ObservedCasesUnrecorded,
    }
}
