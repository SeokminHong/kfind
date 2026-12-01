use std::env;
use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::sync::Arc;
use std::time::Instant;

use kfind_data::{COMPONENT_RESOURCE_SOURCE_DIGEST, decode_component_resource};
use kfind_morph::{ConstraintResolver, SyntaxRelation};
use unicode_normalization::UnicodeNormalization;

type MarkedPair<'a> = (&'a str, &'a str, &'a str, &'a str);

const RELATIONS: [SyntaxRelation; 8] = [
    SyntaxRelation::AdnominalHead,
    SyntaxRelation::GenitiveHead,
    SyntaxRelation::DeterminerHead,
    SyntaxRelation::CountedUnit,
    SyntaxRelation::NominativePredicate,
    SyntaxRelation::AccusativePredicate,
    SyntaxRelation::GoAuxiliary,
    SyntaxRelation::ResultStateAuxiliary,
];

fn marked_pair(text: &str) -> Option<MarkedPair<'_>> {
    let (prefix, tail) = text.split_once('‹')?;
    let (left, tail) = tail.split_once('›')?;
    let (separator, tail) = tail.split_once('‹')?;
    let (right, suffix) = tail.split_once('›')?;
    (!left.is_empty()
        && !right.is_empty()
        && [prefix, left, separator, right, suffix]
            .into_iter()
            .all(|part| !part.contains(['‹', '›'])))
    .then_some((prefix, left, separator, right))
}

fn main() -> Result<(), Box<dyn Error>> {
    let [_, resource_path, fixture_path]: [String; 3] = env::args()
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "usage: verify-local-syntax COMPONENT FIXTURE")?;
    let resource = decode_component_resource(
        &resource_path,
        fs::read(&resource_path)?,
        &COMPONENT_RESOURCE_SOURCE_DIGEST,
    )?;
    let resolver = ConstraintResolver::new(Arc::new(resource));
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "split\tid\tform\trelation\tgold\tobserved\tleft_utf8\tright_utf8\tleft_utf16\tright_utf16\tall_relations\tleft_final\tleft_connective\tright_final\tright_auxiliary_final\telapsed_ns"
    )?;

    let source = fs::read_to_string(&fixture_path)?;
    if source.lines().next() != Some("구분\t사례\t관계\t판정\t근거\t원문") {
        return Err("invalid syntax fixture header".into());
    }
    let mut mismatches = 0;
    for (index, row) in source.lines().enumerate().skip(1) {
        let [split, id, relation, gold, _, marked]: [&str; 6] = row
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| format!("invalid fixture row {}", index + 1))?;
        if !matches!(gold, "present" | "absent" | "uncertain") {
            return Err(format!("invalid expected relation in {id}").into());
        }
        let target = if relation == "FiniteLeft" {
            None
        } else {
            Some(
                RELATIONS
                    .into_iter()
                    .find(|target| format!("{target:?}") == relation)
                    .ok_or_else(|| format!("unknown relation {relation} in {id}"))?,
            )
        };
        let marked = marked.replace("\\n", "\n");
        for (form, marked) in [
            ("NFC", marked.nfc().collect::<String>()),
            ("NFD", marked.nfd().collect::<String>()),
        ] {
            let (prefix, left, separator, right) =
                marked_pair(&marked).ok_or_else(|| format!("invalid marked spans in {id}"))?;
            if left.len() + separator.len() + right.len()
                > kfind_matcher::DEFAULT_ANALYSIS_WINDOW_LIMITS.max_raw_bytes
            {
                return Err(
                    format!("fixture token pair exceeds the analysis window in {id}").into(),
                );
            }
            let normalized_left: String = left.nfc().collect();
            let normalized_right: String = right.nfc().collect();
            let start = Instant::now();
            let evidence =
                resolver.observe_adjacent_syntax(&normalized_left, separator, &normalized_right);
            let elapsed = start.elapsed().as_nanos();
            let relations = evidence
                .relations
                .iter()
                .map(|relation| format!("{relation:?}"))
                .collect::<Vec<_>>();
            let observed = target.map_or(evidence.left_clause_boundary, |target| {
                evidence.relations.contains(&target)
            });
            mismatches += usize::from(gold != "uncertain" && observed != (gold == "present"));
            let left_start = prefix.len();
            let left_end = left_start + left.len();
            let right_start = left_end + separator.len();
            let right_end = right_start + right.len();
            let left_utf16_start = prefix.encode_utf16().count();
            let left_utf16_end = left_utf16_start + left.encode_utf16().count();
            let right_utf16_start = left_utf16_end + separator.encode_utf16().count();
            let right_utf16_end = right_utf16_start + right.encode_utf16().count();
            writeln!(
                out,
                "{split}\t{id}\t{form}\t{relation}\t{gold}\t{observed}\t{left_start}..{left_end}\t{right_start}..{right_end}\t{left_utf16_start}..{left_utf16_end}\t{right_utf16_start}..{right_utf16_end}\t{}\t{}\t{}\t{}\t{}\t{elapsed}",
                relations.join(","),
                evidence.left_independent_final,
                evidence.left_connective,
                evidence.right_independent_final,
                evidence.right_auxiliary_final,
            )?;
        }
    }
    out.flush()?;
    if mismatches != 0 {
        return Err(format!("{mismatches} NFC/NFD relation assertions failed").into());
    }
    Ok(())
}
