use crate::MecabSourceMorphologyEntry;

use super::*;

#[test]
fn resource_size_limit_is_checked_without_allocating_the_input() {
    assert!(validate_encoded_size(MAX_COMPONENT_RESOURCE_BYTES, "fixture").is_ok());
    assert!(validate_encoded_size(MAX_COMPONENT_RESOURCE_BYTES + 1, "fixture").is_err());
}

#[test]
fn component_positions_keep_prefix_categories_in_one_byte() {
    assert_eq!(std::mem::size_of::<ComponentPos>(), 1);
    assert!(ComponentPos::parse("NNBC").is_nominal_tag());
    assert!(ComponentPos::parse("NNQ").is_nominal_tag());
    assert!(ComponentPos::parse("VQ").is_predicate_tag());
    assert!(ComponentPos::parse("EQ").is_ending());
    assert!(ComponentPos::parse("JQ").is_particle());
}

#[test]
fn saisiot_compound_drops_only_the_incorrect_determiner_evidence() {
    let source = concat!(
        "뒷,746,2667,7405,MM,~명사,T,뒷,*,*,*,*\n",
        "아랫,746,2667,6348,MM,~명사,T,아랫,*,*,*,*\n",
        "갖은,746,2667,165,MM,~명사,T,갖은,*,*,*,*\n",
        "뒷거래,1,1,1,NNG,*,F,뒷거래,Compound,*,*,뒷/MM/~명사+거래/NNG/*\n",
        "머름아랫대,1,1,1,NNG,*,F,머름아랫대,Compound,*,*,머름/NNG/*+아랫/MM/~명사+대/NNG/*\n",
        "갖은떡,1,1,1,NNG,*,T,갖은떡,Compound,*,*,갖은/MM/~명사+떡/NNG/*\n",
    )
    .nfd()
    .collect::<String>();
    let lexicon = crate::extract_mecab_ko_dic("fixture", source.as_bytes()).unwrap();
    let determiners = lexicon
        .candidates()
        .iter()
        .filter(|entry| entry.pos == DataFinePos::Mm)
        .map(|entry| entry.lemma.as_str())
        .collect::<Vec<_>>();
    assert_eq!(determiners, ["갖은"]);

    let extraction = crate::extract_mecab_source_morphology("fixture", source.as_bytes()).unwrap();
    assert_eq!(extraction.entries().len(), 6);
    let encoded = encode_component_resource([7; 32], extraction.entries()).unwrap();
    let resource = decode_component_resource("fixture", encoded, &[7; 32]).unwrap();
    for (surface, expected) in [
        ("뒷거래", &[(0..3, "NA"), (3..9, "NNG")][..]),
        (
            "머름아랫대",
            &[(0..6, "NNG"), (6..12, "NA"), (12..15, "NNG")],
        ),
        ("갖은떡", &[(0..6, "MM"), (6..9, "NNG")]),
    ] {
        let mut actual = Vec::new();
        resource.common_prefix_analysis_refs(surface.as_bytes(), |end, analysis| {
            if end == surface.len() {
                assert_eq!(analysis.pos(), "NNG");
                actual.extend(analysis.components().map(|part| (part.span, part.pos)));
            } else {
                assert_eq!(analysis.pos(), "MM");
                assert_eq!(&surface[..end], "갖은");
            }
        });
        assert_eq!(actual, expected);
    }
}

#[test]
fn present_declaratives_preserve_the_terminal_ending_in_component_data() {
    let source = concat!(
        "간다,1,1,1,VV+EC,*,F,간다,Inflect,VV,EC,가/VV/*+ᆫ다/EC/*\n",
        "간다,1,1,1,VV+EF,*,F,간다,Inflect,VV,EF,가/VV/*+ᆫ다/EF/*\n",
        "먹는다,1,1,1,VV+EC,*,F,먹는다,Inflect,VV,EC,먹/VV/*+는다/EC/*\n",
        "는다,1,1,1,EC,*,F,는다,*,*,*,*\n",
        "쓴다,1,1,1,VV+ETM,*,F,쓴다,Inflect,VV,ETM,쓰/VV/*+ㄴ다/ETM/*\n",
        "가더라도,1,1,1,VV+EC,*,F,가더라도,Inflect,VV,EC,가/VV/*+더라도/EC/*\n",
    );
    let extraction = crate::extract_mecab_source_morphology("fixture", source.as_bytes()).unwrap();
    assert_eq!(
        extraction
            .entries()
            .iter()
            .filter(|entry| entry.pos == "VV+EC")
            .count(),
        3
    );
    let encoded = encode_component_resource([7; 32], extraction.entries()).unwrap();
    let resource = decode_component_resource("fixture", encoded, &[7; 32]).unwrap();
    for (surface, ending) in [
        ("간다", "EF"),
        ("먹는다", "EF"),
        ("는다", "EF"),
        ("쓴다", "EF"),
        ("가더라도", "EC"),
    ] {
        let mut count = 0;
        resource.common_prefix_analysis_refs(surface.as_bytes(), |end, analysis| {
            if end == surface.len() {
                assert_eq!(
                    analysis.positions().last(),
                    Some(&ComponentPos::parse(ending))
                );
                if let Some(part) = analysis.components().last() {
                    assert_eq!(part.pos, ending);
                }
                count += 1;
            }
        });
        assert_eq!(count, 1, "{surface}");
    }
}

#[test]
fn nominal_roles_can_share_a_surface_without_changing_component_analyses() {
    let source = "방,0,0,0,NNG,*,T,방,*,*,*,*\n";
    let extraction = crate::extract_mecab_source_morphology("fixture", source.as_bytes()).unwrap();
    let roles = [
        ("방", NominalRole::Spatial),
        ("방", NominalRole::DoObject),
        ("방", NominalRole::Emptyable),
        ("회의", NominalRole::Scheduled),
    ];
    let encoded =
        encode_component_resource_with_nominal_roles([7; 32], extraction.entries(), &roles)
            .unwrap();
    let resource = decode_component_resource("fixture", encoded.clone(), &[7; 32]).unwrap();
    assert!(resource.has_nominal_roles());
    assert!(resource.has_nominal_role("방", NominalRole::Spatial));
    assert!(resource.has_nominal_role("방", NominalRole::DoObject));
    assert!(resource.has_nominal_role("방", NominalRole::Emptyable));
    assert!(!resource.has_nominal_role("방", NominalRole::Person));
    assert!(resource.has_nominal_role("회의", NominalRole::Scheduled));
    assert!(!resource.has_nominal_role("회", NominalRole::Scheduled));
    assert_eq!(resource.stats().surface_count, 1);
    let mut corrupt = encoded;
    *corrupt.last_mut().unwrap() ^= 1;
    assert!(decode_component_resource("fixture", corrupt, &[7; 32]).is_err());
    let legacy = decode_component_resource("fixture", fixture_resource(), &[7; 32]).unwrap();
    assert!(!legacy.has_nominal_roles());
    let mut old_roles = encode_component_resource_with_nominal_roles(
        [7; 32],
        extraction.entries(),
        &[("방", NominalRole::Spatial)],
    )
    .unwrap();
    old_roles[MAGIC.len()..MAGIC.len() + 4]
        .copy_from_slice(&LEGACY_NOMINAL_ROLE_SCHEMA_VERSION.to_le_bytes());
    let old_roles = decode_component_resource("fixture", old_roles, &[7; 32]).unwrap();
    assert!(old_roles.has_nominal_role("방", NominalRole::Spatial));
    assert!(!old_roles.has_nominal_role("방", NominalRole::Emptyable));
}

#[test]
fn resource_owns_bytes_and_preserves_only_aligned_structure() {
    let resource = decode_component_resource("fixture", fixture_resource(), &[7; 32]).unwrap();
    let mut prefixes = Vec::new();
    resource.common_prefixes("가나다".as_bytes(), |length, analyses| {
        prefixes.push((length, analyses.to_vec()));
    });

    assert_eq!(resource.stats().surface_count, 2);
    assert_eq!(
        resource.stats().resource_version,
        COMPONENT_RESOURCE_VERSION
    );
    assert_eq!(resource.stats().analysis_count, 2);
    assert_eq!(resource.stats().component_count, 2);
    assert_eq!(prefixes.len(), 2);
    assert_eq!(prefixes[1].0, "가나".len());
    assert_eq!(prefixes[1].1[0].pos, "NNG+JX");
    assert_eq!(
        prefixes[1].1[0].positions,
        [ComponentPos::NNG, ComponentPos::JX]
    );
    assert_eq!(prefixes[1].1[0].components.len(), 2);
    assert_eq!(prefixes[1].1[0].components[0].span, 0.."가".len());
    assert_eq!(prefixes[1].1[0].components[0].pos, "NNG");
    assert_eq!(
        prefixes[1].1[0].components[1].span,
        "가".len().."가나".len()
    );
    assert_eq!(prefixes[1].1[0].components[1].pos, "JX");

    let mut analysis_refs = Vec::new();
    resource.common_prefix_analysis_refs("가나다".as_bytes(), |length, analysis| {
        analysis_refs.push((length, analysis));
    });
    assert_eq!(analysis_refs.len(), 2);
    assert_eq!(analysis_refs[1].0, "가나".len());
    assert_eq!(analysis_refs[1].1.pos(), "NNG+JX");
    assert_eq!(
        analysis_refs[1].1.positions(),
        [ComponentPos::NNG, ComponentPos::JX]
    );
    assert_eq!(
        analysis_refs[1].1.components().collect::<Vec<_>>(),
        prefixes[1].1[0].components
    );
    assert!(std::mem::size_of::<ComponentAnalysisRef<'_>>() <= std::mem::size_of::<usize>() * 2);

    let mut positions = Vec::new();
    resource.common_prefix_positions("가나다".as_bytes(), |length, sequence| {
        positions.push((length, sequence.to_vec()));
    });
    assert_eq!(positions.len(), 2);
    assert_eq!(
        positions[1],
        ("가나".len(), vec![ComponentPos::NNG, ComponentPos::JX])
    );
}

#[test]
fn resource_rejects_schema_source_and_content_mismatches() {
    let bytes = fixture_resource();
    assert_eq!(
        decode_component_resource("fixture", bytes.clone(), &[8; 32])
            .unwrap_err()
            .kind
            .as_ref(),
        &DataErrorKind::ComponentResourceSourceMismatch
    );

    let mut schema = bytes.clone();
    schema[MAGIC.len()..MAGIC.len() + 4]
        .copy_from_slice(&(NOMINAL_ROLE_SCHEMA_VERSION + 1).to_le_bytes());
    assert!(matches!(
        decode_component_resource("fixture", schema, &[7; 32])
            .unwrap_err()
            .kind
            .as_ref(),
        DataErrorKind::ComponentResourceSchema { .. }
    ));

    let mut version = bytes.clone();
    let version_start = MAGIC.len() + 4 + 4 + 32;
    version[version_start..version_start + RESOURCE_VERSION_LEN].fill(0);
    version[version_start..version_start + 5].copy_from_slice(b"0.0.0");
    assert!(matches!(
        decode_component_resource("fixture", version, &[7; 32])
            .unwrap_err()
            .kind
            .as_ref(),
        DataErrorKind::ComponentResourceVersionMismatch { .. }
    ));

    let mut cursor = SECTION_LENGTHS_OFFSET;
    let mut lengths = [0_usize; SECTION_COUNT];
    for length in &mut lengths {
        *length = usize::try_from(read_u64(&bytes, &mut cursor).unwrap()).unwrap();
    }
    let ranges = section_ranges("fixture", bytes.len(), HEADER_LEN, lengths).unwrap();
    for range in ranges {
        let mut content = bytes.clone();
        content[range.start] ^= 1;
        assert_eq!(
            decode_component_resource("fixture", content, &[7; 32])
                .unwrap_err()
                .kind
                .as_ref(),
            &DataErrorKind::ComponentResourceCorrupt("section digest mismatch".to_owned())
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn parallel_section_digests_match_sequential_validation() {
    let bytes = vec![7_u8; PARALLEL_DIGEST_MIN_SECTION_LEN * 2 + 8];
    let ranges = [
        0..PARALLEL_DIGEST_MIN_SECTION_LEN,
        PARALLEL_DIGEST_MIN_SECTION_LEN..PARALLEL_DIGEST_MIN_SECTION_LEN * 2,
        PARALLEL_DIGEST_MIN_SECTION_LEN * 2..bytes.len(),
    ];
    assert_eq!(
        section_digests(&bytes, &ranges),
        sequential_section_digests(&bytes, &ranges)
    );
}

fn fixture_resource() -> Vec<u8> {
    let entries = [
        entry("가", "NNG", 1, 1, 10),
        entry("가나", "NNG+JX", 1, 1, 20),
        entry("가나", "NNG+JX", 0, 0, 999),
    ];
    encode_component_resource([7; 32], &entries).unwrap()
}

fn entry(
    surface: &str,
    pos: &str,
    left_id: u16,
    right_id: u16,
    word_cost: i32,
) -> MecabSourceMorphologyEntry {
    MecabSourceMorphologyEntry {
        surface: surface.to_owned(),
        pos: pos.to_owned(),
        left_id,
        right_id,
        word_cost,
        analysis_type: if surface == "가나" { "Inflect" } else { "*" }.to_owned(),
        start_pos: if surface == "가나" { "NNG" } else { "*" }.to_owned(),
        end_pos: if surface == "가나" { "JX" } else { "*" }.to_owned(),
        expression: if surface == "가나" {
            "가/NNG/*+나/JX/*"
        } else {
            "*"
        }
        .to_owned(),
    }
}
