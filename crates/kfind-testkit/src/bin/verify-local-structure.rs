use std::collections::BTreeSet;
use std::env;
use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::sync::Arc;

use kfind_data::{COMPONENT_RESOURCE_SOURCE_DIGEST, decode_component_resource};
use kfind_matcher::{
    AnalysisWindow, AnalysisWindowError, DEFAULT_ANALYSIS_WINDOW_LIMITS, is_token_character,
};
use kfind_morph::{
    ConstraintResolver, ConstraintUnavailable, DEFAULT_LATTICE_NODE_LIMIT, LocalSyntaxEvidence,
    LocalSyntaxRole, SyntaxRelation,
};
use unicode_normalization::UnicodeNormalization;

#[path = "verify_local_structure/inventory.rs"]
mod inventory;

fn token_spans(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut start = None;
    text.char_indices()
        .chain([(text.len(), ' ')])
        .filter_map(move |(offset, ch)| {
            if is_token_character(ch) {
                start.get_or_insert(offset);
                None
            } else {
                start.take().map(|start| start..offset)
            }
        })
}

fn span_of(text: &str, selector: &str) -> Option<Range<usize>> {
    if let Some(ordinal) = selector.strip_prefix('#') {
        return token_spans(text).nth(ordinal.parse::<usize>().ok()?.checked_sub(1)?);
    }
    let mut matches = token_spans(text).filter(|span| &text[span.clone()] == selector);
    let span = matches.next()?;
    matches.next().is_none().then_some(span)
}

fn source_window(text: &str, target: Range<usize>) -> Result<AnalysisWindow, AnalysisWindowError> {
    let limits = DEFAULT_ANALYSIS_WINDOW_LIMITS;
    let available = limits.max_raw_bytes.saturating_sub(target.len());
    let hard_break = |ch| {
        matches!(
            ch,
            '\n' | '\r' | '\u{2028}' | '\u{2029}' | '.' | '?' | '!' | '。' | '？' | '！'
        )
    };
    let mut start = target.start;
    for (offset, ch) in text[..target.start].char_indices().rev() {
        if hard_break(ch) || target.start - offset > available / 2 {
            break;
        }
        start = offset;
    }
    let mut end = target.end;
    for (offset, ch) in text[target.end..].char_indices() {
        let after = target.end + offset + ch.len_utf8();
        if hard_break(ch) || after - start > limits.max_raw_bytes {
            break;
        }
        end = after;
    }
    AnalysisWindow::extract(text.as_bytes(), start..end, limits)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let (resource, fixture, projected, constituents) = match args.as_slice() {
        [resource, fixture] => (resource, fixture, false, false),
        [resource, fixture, flag] if flag == "--projected-inventory" => {
            (resource, fixture, true, false)
        }
        [resource, fixture, flag] if flag == "--relative-constituents" => {
            (resource, fixture, false, true)
        }
        _ => {
            return Err(
                "usage: verify-local-structure COMPONENT FIXTURE [--projected-inventory | --relative-constituents]".into(),
            );
        }
    };
    let resolver = ConstraintResolver::new(Arc::new(decode_component_resource(
        resource,
        fs::read(resource)?,
        &COMPONENT_RESOURCE_SOURCE_DIGEST,
    )?));
    let mut out = io::BufWriter::new(io::stdout().lock());
    let fixture = fs::read_to_string(fixture)?;
    if fixture.lines().next() == Some(inventory::HEADER) {
        inventory::verify(&resolver, &fixture, projected, constituents, &mut out)?;
        return Ok(());
    }
    if projected
        || constituents
        || fixture.lines().next() != Some("id\trelation\tleft\tright\tjudgment\ttext")
    {
        return Err("invalid local structure fixture header".into());
    }
    writeln!(
        out,
        "id\tform\tjudgment\tobserved\ttarget_paths\twindow_bytes\tpaths\trelations\telapsed_ns\tright_context_role\tundeclared_tokens\tleft_utf8\tright_utf8\tleft_utf16\tright_utf16\tcounterparts_utf8\tauxiliary_support\tindependent_support"
    )?;
    let mut mismatches = 0;
    for row in fixture.lines().skip(1) {
        let [id, relation, left, right, judgment, text]: [&str; 6] = row
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "invalid local structure fixture row")?;
        if !matches!(judgment, "present" | "absent" | "uncertain") {
            return Err(format!("invalid judgment in {id}").into());
        }
        for (form, [text, left, right]) in [
            (
                "NFC",
                [text, left, right].map(|value| value.nfc().collect::<String>()),
            ),
            (
                "NFD",
                [text, left, right].map(|value| value.nfd().collect::<String>()),
            ),
        ] {
            let target = span_of(&text, &left)
                .ok_or_else(|| format!("{id}: missing or ambiguous target {left}"))?;
            let expected = span_of(&text, &right)
                .ok_or_else(|| format!("{id}: missing or ambiguous counterpart {right}"))?;
            let window = source_window(&text, target.clone())?;
            let normalized_target = window
                .normalized_span(target.clone())
                .ok_or("unaligned target")?;
            let start = std::time::Instant::now();
            let structure = resolver
                .local_syntax(
                    window.normalized(),
                    normalized_target,
                    DEFAULT_LATTICE_NODE_LIMIT,
                    is_token_character,
                )
                .map_err(|error| format!("{id}: {error:?}"))?;
            let elapsed = start.elapsed().as_nanos();
            let expected_edge = |structure: &kfind_morph::LocalSyntax<'_>,
                                 window: &AnalysisWindow| {
                structure.relations.iter().any(|edge| {
                    edge.evidence == LocalSyntaxEvidence::MorphologySupported
                        && format!("{:?}", edge.relation) == relation
                        && window.original_span(structure.paths[edge.left].token.clone())
                            == Some(target.clone())
                        && window.original_span(structure.paths[edge.right].token.clone())
                            == Some(expected.clone())
                })
            };
            let observed = expected_edge(&structure, &window);
            let counterparts = structure
                .relations
                .iter()
                .filter(|edge| {
                    edge.evidence == LocalSyntaxEvidence::MorphologySupported
                        && format!("{:?}", edge.relation) == relation
                        && window.original_span(structure.paths[edge.left].token.clone())
                            == Some(target.clone())
                })
                .filter_map(|edge| window.original_span(structure.paths[edge.right].token.clone()))
                .map(|span| (span.start, span.end))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .map(|(start, end)| format!("{start}..{end}"))
                .collect::<Vec<_>>()
                .join(",");
            let reverse_window = source_window(&text, expected.clone())?;
            let reverse_target = reverse_window
                .normalized_span(expected.clone())
                .ok_or("unaligned counterpart")?;
            let reverse = resolver
                .local_syntax(
                    reverse_window.normalized(),
                    reverse_target,
                    DEFAULT_LATTICE_NODE_LIMIT,
                    is_token_character,
                )
                .map_err(|error| format!("{id}: {error:?}"))?;
            if observed != expected_edge(&reverse, &reverse_window) {
                return Err(
                    format!("different local relations for the two anchors in {id}").into(),
                );
            }
            let is_expected_token = |token: &Range<usize>| {
                reverse_window.original_span(token.clone()) == Some(expected.clone())
            };
            let auxiliary_support = reverse.relations.iter().any(|edge| {
                edge.evidence == LocalSyntaxEvidence::MorphologySupported
                    && matches!(
                        edge.relation,
                        SyntaxRelation::GoAuxiliary
                            | SyntaxRelation::ResultStateAuxiliary
                            | SyntaxRelation::VowelAuxiliary
                            | SyntaxRelation::NegativeAuxiliary
                    )
                    && is_expected_token(&reverse.paths[edge.right].token)
            });
            let independent_support = reverse
                .paths
                .iter()
                .any(|path| path.role == LocalSyntaxRole::Final && is_expected_token(&path.token));
            let contextual_role = match (auxiliary_support, independent_support) {
                (true, _) => "auxiliary",
                (false, true) => "independent",
                (false, false) => "unresolved",
            };
            let utf16 = |span: &Range<usize>| {
                let start = text[..span.start].encode_utf16().count();
                let end = start + text[span.clone()].encode_utf16().count();
                format!("{start}..{end}")
            };
            let target_paths = structure
                .paths
                .iter()
                .filter(|path| window.original_span(path.token.clone()) == Some(target.clone()))
                .count();
            if judgment != "uncertain" && observed != (judgment == "present") {
                mismatches += 1;
                writeln!(io::stderr(), "{id}\t{form}\t{judgment}\t{observed}")?;
                if form == "NFC" {
                    for path in &structure.paths {
                        writeln!(
                            io::stderr(),
                            "{} {:?} {:?}",
                            &window.normalized()[path.token.clone()],
                            path.role,
                            path.records
                                .iter()
                                .map(|(_, record)| record.pos())
                                .collect::<Vec<_>>()
                        )?;
                    }
                }
            }
            writeln!(
                out,
                "{id}\t{form}\t{judgment}\t{observed}\t{target_paths}\t{}\t{}\t{}\t{elapsed}\t{contextual_role}\t{}\t{}..{}\t{}..{}\t{}\t{}\t{counterparts}\t{auxiliary_support}\t{independent_support}",
                window.raw_span().len(),
                structure.paths.len(),
                structure.relations.len(),
                structure.unresolved_tokens.len(),
                target.start,
                target.end,
                expected.start,
                expected.end,
                utf16(&target),
                utf16(&expected),
            )?;
        }
    }
    out.flush()?;
    if mismatches != 0 {
        return Err(format!("{mismatches} local structure assertions failed").into());
    }
    Ok(())
}
