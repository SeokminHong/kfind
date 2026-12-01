use super::*;

pub(super) const HEADER: &str = "id\tedges\talternative_edges\troles\ttext";

pub(super) fn verify(
    resolver: &ConstraintResolver,
    fixture: &str,
    projected: bool,
    constituents: bool,
    out: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    write!(
        out,
        "id\tform\tedge_tp\tedge_fp\tedge_fn\talternative_edges\trole_tp\trole_fp\trole_fn\tpaths\telapsed_ns\tedges\troles\tunresolved_edges\tunresolved_roles\trecords\tthrough_references\tthrough_path_indices\tstored_through_path_indices\tpossible_shared_arguments\targument_sharing_complete\tnominal_boundary_complete"
    )?;
    if constituents {
        write!(out, "\trelative_constituents")?;
    }
    writeln!(out)?;
    let mut rows = Vec::new();
    'sentence: for row in fixture.lines().skip(1) {
        rows.clear();
        let [id, edges, alternatives, roles, text]: [&str; 5] = row
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "invalid full local structure inventory row")?;
        let expected_edges = entries(edges);
        let alternatives = entries(alternatives);
        let expected_roles = entries(roles);
        if !expected_edges.is_disjoint(&alternatives) {
            return Err(format!("{id}: required and alternative edges overlap").into());
        }
        let mut nfc = None;
        for (form, text) in [
            ("NFC", text.nfc().collect::<String>()),
            ("NFD", text.nfd().collect::<String>()),
        ] {
            let window = match AnalysisWindow::extract(
                text.as_bytes(),
                0..text.len(),
                DEFAULT_ANALYSIS_WINDOW_LIMITS,
            ) {
                Ok(window) => window,
                Err(
                    error @ (AnalysisWindowError::RawBytes { .. }
                    | AnalysisWindowError::NormalizedScalars { .. }),
                ) if projected => {
                    eprintln!("{id}\t{form}\t{error:?}");
                    continue 'sentence;
                }
                Err(error) => return Err(format!("{id}: {error:?}").into()),
            };
            let start = std::time::Instant::now();
            let structure = match resolver.local_syntax(
                window.normalized(),
                0..window.normalized().len(),
                DEFAULT_LATTICE_NODE_LIMIT,
                is_token_character,
            ) {
                Ok(structure) => structure,
                Err(error @ ConstraintUnavailable::NodeLimit { .. }) if projected => {
                    eprintln!("{id}\t{form}\t{error:?}");
                    continue 'sentence;
                }
                Err(error) => return Err(format!("{id}: {error:?}").into()),
            };
            let relative = constituents.then(|| structure.relative_constituents());
            let elapsed = start.elapsed().as_nanos();
            let original_tokens = token_spans(&text).collect::<Vec<_>>();
            let mut ordinals = Vec::with_capacity(structure.paths.len());
            let mut observed_roles = BTreeSet::new();
            let mut unresolved_roles = BTreeSet::new();
            let mut records = BTreeSet::new();
            for path in &structure.paths {
                let span = window
                    .original_span(path.token.clone())
                    .ok_or("unaligned path")?;
                let index = original_tokens
                    .binary_search_by_key(&span.start, |token| token.start)
                    .map_err(|_| format!("{id}: unaligned token start"))?;
                if original_tokens[index] != span {
                    return Err(format!("{id}: path is not an original token").into());
                }
                let ordinal = index + 1;
                ordinals.push(ordinal);
                let roles = if matches!(
                    path.role,
                    LocalSyntaxRole::UnresolvedPredicate | LocalSyntaxRole::UnresolvedParticle
                ) {
                    &mut unresolved_roles
                } else {
                    &mut observed_roles
                };
                roles.insert(format!("{ordinal}:{:?}", path.role));
                if path.role == LocalSyntaxRole::Nominal
                    && structure.unresolved_tokens.contains(&path.token)
                {
                    unresolved_roles.insert(format!("{ordinal}:{:?}", path.role));
                }
                let segments = if let Some(generated) = path.generated_connective {
                    format!(
                        "generated:{}:{:?}:{:?}",
                        generated.lemma, generated.pos, generated.alternation
                    )
                } else {
                    let mut segments = path
                        .records
                        .iter()
                        .map(|(span, record)| {
                            format!(
                                "{}..{}:{}",
                                span.start - path.token.start,
                                span.end - path.token.start,
                                record.pos()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("+");
                    if let Some((stem, pos)) = path.aligned_regular_stem(window.normalized()) {
                        use std::fmt::Write as _;
                        write!(segments, "+aligned:{stem}다:{pos:?}")?;
                    }
                    segments
                };
                records.insert(format!("{ordinal}:{:?}={segments}", path.role));
            }
            let mut observed_edges = BTreeSet::new();
            let mut unresolved_edges = BTreeSet::new();
            for edge in &structure.relations {
                let edges = if edge.evidence == LocalSyntaxEvidence::MorphologySupported {
                    &mut observed_edges
                } else {
                    &mut unresolved_edges
                };
                edges.insert(format!(
                    "{:?}:{}>{}",
                    edge.relation, ordinals[edge.left], ordinals[edge.right]
                ));
            }
            unresolved_edges.retain(|edge| !observed_edges.contains(edge));
            let possible_shared_arguments = structure
                .possible_shared_arguments
                .iter()
                .map(|edge| {
                    let via = edge
                        .through
                        .iter()
                        .map(|paths| ordinals[paths[0]].to_string())
                        .collect::<Vec<_>>()
                        .join("+");
                    format!(
                        "{:?}:{}>{}/{}",
                        edge.relation, ordinals[edge.left], ordinals[edge.right], via
                    )
                })
                .collect::<BTreeSet<_>>();
            let through = structure.relations.iter().flat_map(|edge| &edge.through);
            let through_references = through.clone().count();
            let through_path_indices = through.clone().map(|paths| paths.len()).sum::<usize>();
            let mut seen = std::collections::HashSet::new();
            let stored_through_path_indices = through
                .filter(|paths| seen.insert(paths.as_ptr()))
                .map(|paths| paths.len())
                .sum::<usize>();
            let edge_tp = expected_edges
                .iter()
                .filter(|&&item| observed_edges.contains(item))
                .count();
            let alternative_count = alternatives
                .iter()
                .filter(|&&item| observed_edges.contains(item))
                .count();
            let role_tp = expected_roles
                .iter()
                .filter(|&&item| observed_roles.contains(item))
                .count();
            write!(
                rows,
                "{id}\t{form}\t{edge_tp}\t{}\t{}\t{alternative_count}\t{role_tp}\t{}\t{}\t{}\t{elapsed}\t{}\t{}\t{}\t{}\t{}\t{through_references}\t{through_path_indices}\t{stored_through_path_indices}\t{}\t{}\t{}",
                observed_edges.len() - edge_tp - alternative_count,
                expected_edges.len() - edge_tp,
                observed_roles.len() - role_tp,
                expected_roles.len() - role_tp,
                structure.paths.len(),
                joined(&observed_edges),
                joined(&observed_roles),
                joined(&unresolved_edges),
                joined(&unresolved_roles),
                joined(&records),
                joined(&possible_shared_arguments),
                structure.argument_sharing_complete,
                structure.nominal_boundary_complete,
            )?;
            if let Some(relative) = relative {
                let mut extents = BTreeSet::new();
                for candidate in relative {
                    let clause = candidate.clause;
                    let original = window
                        .original_span(clause.span)
                        .ok_or("unaligned clause")?;
                    let from = original_tokens
                        .binary_search_by_key(&original.start, |token| token.start)
                        .map_err(|_| "unaligned clause start")?
                        + 1;
                    extents.insert(format!(
                        "{from}..{}>{}{}",
                        ordinals[clause.predicate],
                        ordinals[clause.head],
                        if candidate.extent_uncertain { "?" } else { "" }
                    ));
                }
                write!(rows, "\t{}", joined(&extents))?;
            }
            writeln!(rows)?;
            let observed = (
                observed_edges,
                observed_roles,
                unresolved_edges,
                unresolved_roles,
                records,
                possible_shared_arguments,
                structure.argument_sharing_complete,
                structure.nominal_boundary_complete,
            );
            if form == "NFC" {
                nfc = Some(observed);
            } else if nfc.as_ref() != Some(&observed) {
                return Err(format!("{id}: inventory differs between NFC and NFD").into());
            }
        }
        out.write_all(&rows)?;
    }
    out.flush()?;
    Ok(())
}

fn entries(value: &str) -> BTreeSet<&str> {
    value.split(',').filter(|item| !item.is_empty()).collect()
}

fn joined(values: &BTreeSet<String>) -> String {
    values
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(",")
}
