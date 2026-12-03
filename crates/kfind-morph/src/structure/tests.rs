use crate::structure::graph::{Edge, EdgeGraph, Unit, UnitGraph};
use crate::structure::lexical::{
    complete_nominal_particle_host, has_exact_fine_pos, nominal_particle_hosts, numeric_unit_path,
};
use crate::structure::paths::CommonPathFacts;
use crate::structure::paths::numeral::{hangul_numeral_spans, numeral_sequence_spans};
use crate::structure::paths::predicate::has_complete_attached_auxiliary_path;
use crate::structure::relations::SyntaxRelation;
use crate::structure::{
    BoundedTokenContext, ConstraintOutcome, ConstraintResolver, ConstraintUnavailable,
    ProductPolicy, StructuralEvidence,
};
use crate::{
    CandidateSpans, PredicatePos, QueryMorphPattern, matches_negative_auxiliary_inflection,
    {CandidateTokenRelation, ComponentCapability, MorphContinuation},
};
use kfind_data::{ComponentPart, ComponentPos as StructuralPos, ComponentResource, DataFinePos};
use kfind_data::{
    MecabSourceMorphologyEntry, decode_component_resource, encode_component_resource,
};
use proptest::prelude::*;
use std::ops::Range;
use std::sync::Arc;

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn local_syntax_keeps_nominalized_predicates_and_copula_competition() {
    use crate::LocalSyntaxRole;

    let resolver = resolver_from_entries([
        atomic("학생", "NNG"),
        atomic("친구", "NNG"),
        atomic("란", "NNG"),
        expression("란", "VCP+ETM", "이/VCP/*+라는/ETM/*"),
        atomic("떠나", "VV"),
        atomic("앉", "VV"),
        atomic("기", "ETN"),
        atomic("이", "ETN"),
        atomic("음", "ETN"),
    ]);
    for (word, role, expected) in [
        ("친구란", LocalSyntaxRole::Adnominal, true),
        ("친구란", LocalSyntaxRole::Nominal, true),
        ("학생란", LocalSyntaxRole::Adnominal, false),
        ("떠나기", LocalSyntaxRole::Nominal, true),
        ("앉음", LocalSyntaxRole::Nominal, true),
        ("떠나이", LocalSyntaxRole::Nominal, false),
    ] {
        let syntax = resolver
            .local_syntax(word, 0..word.len(), 48, char::is_alphanumeric)
            .unwrap();
        assert_eq!(
            syntax.paths.iter().any(|path| path.role == role),
            expected,
            "{word}: {role:?}"
        );
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn local_case_chains_preserve_the_verified_case_through_auxiliary_particles() {
    use crate::LocalSyntaxRole;

    let resolver = resolver_from_entries([
        atomic("광장", "NNG"),
        atomic("연필", "NNG"),
        atomic("어르신", "NNG"),
        atomic("친구", "NNG"),
        atomic("에서", "JKB"),
        atomic("에게", "JKB"),
        atomic("로", "JKB"),
        atomic("으로", "JKB"),
        atomic("께서", "JKS"),
        atomic("부터", "JX"),
        atomic("도", "JX"),
        atomic("는", "JX"),
        atomic("만", "JX"),
    ]);
    for (word, role, pieces) in [
        ("광장에서는", LocalSyntaxRole::Adverbial, 3),
        ("광장에서부터는", LocalSyntaxRole::Adverbial, 4),
        ("연필로만", LocalSyntaxRole::Adverbial, 3),
        ("어르신께서", LocalSyntaxRole::Subject, 2),
        ("어르신께서도", LocalSyntaxRole::Subject, 3),
    ] {
        let syntax = resolver
            .local_syntax(word, 0..word.len(), 48, char::is_alphanumeric)
            .unwrap();
        assert!(
            syntax
                .paths
                .iter()
                .any(|path| { path.role == role && path.records.len() == pieces }),
            "{word}"
        );
    }
    for word in ["친구에게도에서", "연필으로만"] {
        let syntax = resolver
            .local_syntax(word, 0..word.len(), 48, char::is_alphanumeric)
            .unwrap();
        assert!(
            syntax
                .paths
                .iter()
                .all(|path| path.role != LocalSyntaxRole::Adverbial),
            "{word}"
        );
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn split_compound_case_requires_an_aligned_nominal_prefix_and_particle() {
    use crate::LocalSyntaxRole;

    let resolver = resolver_from_entries([
        atomic("수리", "NNG"),
        atomic("비용", "NNG"),
        atomic("자재", "NNG"),
        atomic("를", "JKO"),
        atomic("을", "JKO"),
        atomic("제", "NNG"),
        atomic("국주", "NNG"),
        atomic("제국주의", "NNG"),
        atomic("의", "JKG"),
    ]);
    for (text, expected) in [
        ("수리비용을", Some(LocalSyntaxRole::Object)),
        ("수리자재를", Some(LocalSyntaxRole::Object)),
        ("수리자재을", None),
        ("제국주의", Some(LocalSyntaxRole::UnresolvedParticle)),
    ] {
        let syntax = resolver
            .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
            .unwrap();
        let observed = syntax.paths.iter().find(|path| path.records.len() == 3);
        assert_eq!(observed.map(|path| path.role), expected, "{text}");
        if let Some(path) = observed {
            let mut end = 0;
            for (span, _) in &path.records {
                assert_eq!(span.start, end);
                end = span.end;
            }
            assert_eq!(end, text.len());
        }
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn nominal_compound_preserves_a_competing_internal_case_boundary() {
    use crate::LocalSyntaxRole;

    let resolver = resolver_from_entries([
        atomic("동생", "NNG"),
        atomic("이", "NNG"),
        atomic("이", "JKS"),
        atomic("창문", "NNG"),
        atomic("을", "JKO"),
        atomic("닫았다", "VV+EF"),
        atomic("종", "NNG"),
        atomic("종이", "NNG"),
        atomic("상자", "NNG"),
        atomic("를", "JKO"),
        atomic("접었다", "VV+EF"),
    ]);
    for (text, target, expected) in [
        (
            "동생이창문을 닫았다",
            "동생이창문을",
            LocalSyntaxRole::UnresolvedParticle,
        ),
        ("종이상자를 접었다", "종이상자를", LocalSyntaxRole::Object),
        ("동생이 창문을 닫았다", "창문을", LocalSyntaxRole::Object),
    ] {
        let graph = resolver
            .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
            .unwrap();
        let roles: Vec<_> = graph
            .paths
            .iter()
            .filter(|path| &text[path.token.clone()] == target)
            .map(|path| path.role)
            .collect();
        assert!(roles.contains(&expected), "{text}: {roles:?}");
        if expected == LocalSyntaxRole::UnresolvedParticle {
            assert!(
                !roles.contains(&LocalSyntaxRole::Object),
                "{text}: {roles:?}"
            );
        }
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn local_nominal_predicate_retains_its_head_on_the_same_path() {
    use crate::LocalSyntaxCompatibility;

    let resolver = resolver_from_entries([
        atomic("선생", "NNG"),
        atomic("이", "JKS"),
        atomic("쓴", "VV+ETM"),
        atomic("글", "NNG"),
        atomic("이었다", "VCP+EP+EF"),
    ]);
    let text = "선생이 쓴 글이었다";
    let graph = resolver
        .local_syntax(text, 0..text.len(), 32, char::is_alphanumeric)
        .unwrap();
    let modifier = graph
        .relations
        .iter()
        .find(|edge| {
            edge.relation == SyntaxRelation::AdnominalHead
                && &text[graph.paths[edge.right].token.clone()] == "글이었다"
        })
        .unwrap();
    let subject = graph
        .relations
        .iter()
        .find(|edge| {
            edge.relation == SyntaxRelation::NominativePredicate
                && &text[graph.paths[edge.right].token.clone()] == "쓴"
        })
        .unwrap();
    assert_eq!(subject.right, modifier.left);
    assert_eq!(
        graph.structure_compatibility(&[subject, modifier]),
        LocalSyntaxCompatibility::Compatible
    );
    assert_eq!(graph.paths[modifier.right].records.len(), 2);
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn relative_clause_extent_includes_nested_arguments_of_its_predicate_chain() {
    let resolver = resolver_from_entries([
        atomic("학생", "NNG"),
        atomic("이", "JKS"),
        atomic("의", "JKG"),
        atomic("친구", "NNG"),
        atomic("책", "NNG"),
        atomic("을", "JKO"),
        atomic("읽", "VV"),
        atomic("지", "EC"),
        atomic("않은", "VX+ETM"),
        atomic("이유", "NNG"),
        atomic("를", "JKO"),
        atomic("몰랐다", "VV+EF"),
    ]);
    let text = "학생이 친구의 책을 읽지 않은 이유를 몰랐다";
    let graph = resolver
        .local_syntax(text, 0..text.len(), 128, char::is_alphanumeric)
        .unwrap();
    let selected = [
        (SyntaxRelation::GenitiveHead, "친구의", "책을"),
        (SyntaxRelation::AccusativePredicate, "책을", "읽지"),
        (SyntaxRelation::NegativeAuxiliary, "읽지", "않은"),
        (SyntaxRelation::AdnominalHead, "않은", "이유를"),
    ]
    .map(|(relation, left, right)| {
        graph
            .relations
            .iter()
            .find(|edge| {
                edge.relation == relation
                    && &text[graph.paths[edge.left].token.clone()] == left
                    && &text[graph.paths[edge.right].token.clone()] == right
            })
            .unwrap_or_else(|| panic!("missing {left} {relation:?} {right}: {graph:?}"))
    });
    let structure = graph.constituents(&selected).unwrap();
    assert!(!structure.has_unresolved_relations);
    assert_eq!(structure.relative_clauses.len(), 1);
    let relative = &structure.relative_clauses[0];
    assert_eq!(&text[relative.span.clone()], "친구의 책을 읽지 않은");
    assert_eq!(
        structure
            .nominal_phrases
            .iter()
            .map(|phrase| &text[phrase.span.clone()])
            .collect::<Vec<_>>(),
        ["친구의 책을", "친구의 책을 읽지 않은 이유를"]
    );
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn relative_scope_includes_an_argument_with_competing_morphology_paths() {
    let resolver = resolver_from_entries([
        atomic("가람", "NNG"),
        atomic("가람", "NNP"),
        atomic("이", "JKS"),
        atomic("읽은", "VV+ETM"),
        atomic("책", "NNG"),
    ]);
    let text = "가람이 읽은 책";
    let syntax = resolver
        .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
        .unwrap();
    assert_eq!(
        syntax
            .relations
            .iter()
            .filter(|edge| edge.relation == SyntaxRelation::NominativePredicate)
            .count(),
        2
    );
    let relative = syntax.relative_constituents();
    assert_eq!(relative.len(), 1);
    assert_eq!(&text[relative[0].clause.span.clone()], "가람이 읽은");
    assert!(relative[0].extent_uncertain);
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn nominal_modifier_checks_the_head_paths_it_passes() {
    use crate::LocalSyntaxEvidence;

    let resolver = resolver_from_entries([
        atomic("친구", "NNG"),
        atomic("의", "JKG"),
        atomic("여행", "NNG"),
        atomic("마을", "NNG"),
        atomic("에서", "JKB"),
        atomic("기록", "NNG"),
        atomic("을", "JKO"),
        atomic("어떤", "MM"),
        atomic("미리", "MAG"),
        atomic("정한", "VV+ETM"),
        atomic("남겼다", "VV+EF"),
    ]);
    for (text, relation, nearer) in [
        (
            "친구의 여행에서 기록을 남겼다",
            SyntaxRelation::GenitiveHead,
            Some("여행에서"),
        ),
        (
            "어떤 마을에서 기록을 남겼다",
            SyntaxRelation::DeterminerHead,
            Some("마을에서"),
        ),
        (
            "어떤 미리 정한 기록을 남겼다",
            SyntaxRelation::DeterminerHead,
            None,
        ),
    ] {
        let syntax = resolver
            .local_syntax(text, 0..text.len(), 128, char::is_alphanumeric)
            .unwrap();
        let evidence = |target| {
            syntax
                .relations
                .iter()
                .find(|edge| {
                    edge.relation == relation
                        && syntax.paths[edge.left].token.start == 0
                        && &text[syntax.paths[edge.right].token.clone()] == target
                })
                .map(|edge| edge.evidence)
        };
        let expected = if let Some(nearer) = nearer {
            assert_eq!(
                evidence(nearer),
                Some(LocalSyntaxEvidence::MorphologySupported)
            );
            LocalSyntaxEvidence::UnresolvedCloserNominalHead
        } else {
            LocalSyntaxEvidence::MorphologySupported
        };
        assert_eq!(evidence("기록을"), Some(expected), "{text}");
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn local_nominal_boundary_leaves_both_argument_attachments_open() {
    use crate::LocalSyntaxEvidence;

    let resolver = resolver_from_entries([
        atomic("선생", "NNG"),
        atomic("이", "JKS"),
        atomic("쓴", "VV+ETM"),
        atomic("글", "NNG"),
        atomic("을", "JKO"),
        atomic("찾았다", "VV+EF"),
    ]);
    let text = "선생이 쓴 글을 찾았다";
    let graph = resolver
        .local_syntax(text, 0..text.len(), 32, char::is_alphanumeric)
        .unwrap();
    let outer = graph
        .relations
        .iter()
        .find(|edge| {
            edge.relation == SyntaxRelation::NominativePredicate
                && &text[graph.paths[edge.right].token.clone()] == "찾았다"
        })
        .unwrap();
    assert_eq!(
        outer.evidence,
        LocalSyntaxEvidence::UnresolvedNominalBoundary
    );
    assert_eq!(outer.through.len(), 2);
    assert!(graph.nominal_boundary_complete);
    let limited = resolver
        .local_syntax(
            text,
            0..text.len(),
            graph.paths.len() + graph.relations.len() - 1,
            char::is_alphanumeric,
        )
        .unwrap();
    assert!(!limited.nominal_boundary_complete);
    assert!(limited.relations.iter().any(|edge| {
        edge.relation == SyntaxRelation::NominativePredicate
            && &text[limited.paths[edge.right].token.clone()] == "쓴"
    }));
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn contextual_derivation_recovers_ha_only_on_an_attested_suffix_path() {
    let resolver = resolver_from_entries([
        atomic("분류", "NNG"),
        atomic("배치", "NNG"),
        atomic("정돈", "NNG"),
        expression("했", "XSV+EP", "하/XSV/*+았/EP/*"),
        expression("됐", "XSV+EP", "되/XSV/*+었/EP/*"),
        atomic("다", "EF"),
    ]);
    for (text, expected) in [
        ("분류했다", Some(("분류", PredicatePos::Verb))),
        ("배치했다", Some(("배치", PredicatePos::Verb))),
        ("정돈됐다", None),
    ] {
        let structure = resolver
            .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
            .unwrap();
        assert_eq!(
            structure
                .paths
                .iter()
                .find_map(|path| path.ha_derivation_root(text)),
            expected,
            "{text}"
        );
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn distant_adnominal_head_retains_the_competing_marked_nominal() {
    use crate::LocalSyntaxEvidence;

    let resolver = resolver_from_entries([
        atomic("짧은", "VA+ETM"),
        atomic("읽은", "VV+ETM"),
        atomic("시간", "NNG"),
        atomic("에", "JKB"),
        atomic("그", "MM"),
        atomic("계획", "NNG"),
        atomic("책", "NNG"),
        atomic("을", "JKO"),
    ]);
    for (text, head, expected) in [
        (
            "짧은 시간에 그 계획을",
            "시간에",
            LocalSyntaxEvidence::MorphologySupported,
        ),
        (
            "짧은 시간에 그 계획을",
            "계획을",
            LocalSyntaxEvidence::UnresolvedCloserNominalHead,
        ),
        (
            "그가 읽은 그 책을",
            "책을",
            LocalSyntaxEvidence::MorphologySupported,
        ),
    ] {
        let graph = resolver
            .local_syntax(text, 0..text.len(), 128, char::is_alphanumeric)
            .unwrap();
        assert!(graph.relations.iter().any(|edge| {
            edge.relation == SyntaxRelation::AdnominalHead
                && &text[graph.paths[edge.right].token.clone()] == head
                && edge.evidence == expected
        }));
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn negative_auxiliary_through_an_attested_particle_retains_the_nominal_alternative() {
    use crate::LocalSyntaxEvidence;

    let resolver = resolver_from_entries([
        atomic("감", "VV"),
        atomic("감지", "NNG"),
        atomic("접", "VV"),
        atomic("지", "EC"),
        atomic("는", "JX"),
        atomic("를", "JX"),
        atomic("를", "JKO"),
        atomic("못했다", "VX+EF"),
    ]);
    for (text, expected) in [
        ("접지는 못했다", LocalSyntaxEvidence::MorphologySupported),
        ("감지를 못했다", LocalSyntaxEvidence::UnresolvedNegativeHost),
    ] {
        let graph = resolver
            .local_syntax(text, 0..text.len(), 32, char::is_alphanumeric)
            .unwrap();
        let edge = graph
            .relations
            .iter()
            .find(|edge| edge.relation == SyntaxRelation::NegativeAuxiliary)
            .expect("negative auxiliary candidate must be retained");
        assert_eq!(edge.evidence, expected);
        assert_eq!(
            graph.paths[edge.left].records.last().unwrap().1.positions(),
            [kfind_data::ComponentPos::JX]
        );
        if expected == LocalSyntaxEvidence::UnresolvedNegativeHost {
            assert!(graph.paths.iter().any(|path| {
                path.role == crate::LocalSyntaxRole::Object
                    && path.token == graph.paths[edge.left].token
            }));
        }
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn adverbial_role_retains_the_verified_adjective_and_the_connective() {
    use crate::LocalSyntaxRole;

    let resolver = resolver_from_entries([
        atomic("그러나", "MAJ"),
        atomic("짧", "VA"),
        atomic("쓰", "VV"),
        atomic("게", "EC"),
        atomic("잘랐다", "VV+EF"),
    ]);
    let roles = |text: &str, word: &str| {
        let graph = resolver
            .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
            .unwrap();
        graph
            .paths
            .iter()
            .filter(|path| &text[path.token.clone()] == word)
            .map(|path| path.role)
            .collect::<Vec<_>>()
    };
    let sentence = "그러나 나뭇가지를 짧게 잘랐다";
    assert!(roles(sentence, "그러나").contains(&LocalSyntaxRole::Adverbial));
    assert!(roles(sentence, "짧게").contains(&LocalSyntaxRole::Adverbial));
    assert!(roles(sentence, "짧게").contains(&LocalSyntaxRole::Connective));
    assert!(roles("편지를 쓰게 했다", "쓰게").contains(&LocalSyntaxRole::Connective));
    assert!(!roles("편지를 쓰게 했다", "쓰게").contains(&LocalSyntaxRole::Adverbial));
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn plural_particle_chain_keeps_its_nominal_stem_and_case() {
    use crate::LocalSyntaxRole;

    let resolver = resolver_from_entries([
        atomic("시인", "NNG"),
        atomic("손님", "NNG"),
        atomic("고양이", "NNG"),
        atomic("들", "XSN"),
        atomic("은", "JX"),
        atomic("도", "JX"),
        atomic("을", "JKO"),
        atomic("에게", "JKB"),
        atomic("들에게", "XSN+JKB"),
        atomic("물", "NNG"),
        atomic("들", "VV"),
        atomic("었다", "EP+EF"),
    ]);
    for (token, role) in [
        ("시인들은", LocalSyntaxRole::Nominal),
        ("고양이들을", LocalSyntaxRole::Object),
        ("손님들에게도", LocalSyntaxRole::Adverbial),
        ("시인들", LocalSyntaxRole::Nominal),
    ] {
        let graph = resolver
            .local_syntax(token, 0..token.len(), 64, char::is_alphanumeric)
            .unwrap();
        assert!(
            graph.paths.iter().any(|path| {
                path.role == role
                    && path.records[0].1.positions() == [kfind_data::ComponentPos::NNG]
                    && path.records[1].1.positions()[0] == kfind_data::ComponentPos::XSN
            }),
            "{token}: {:?}",
            graph.paths
        );
    }

    let token = "물들었다";
    let graph = resolver
        .local_syntax(token, 0..token.len(), 64, char::is_alphanumeric)
        .unwrap();
    assert!(
        !graph
            .paths
            .iter()
            .any(|path| path.role == LocalSyntaxRole::Nominal)
    );
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn nominal_components_of_an_unresolved_word_do_not_prove_a_modifier_attachment() {
    use crate::LocalSyntaxEvidence;

    let resolver = resolver_from_entries([
        atomic("새", "MM"),
        atomic("주체", "NNG"),
        atomic("의식", "NNG"),
        atomic("교과서", "NNG"),
    ]);
    for (token, expected) in [
        ("주체의식", LocalSyntaxEvidence::UnresolvedBareCompoundHead),
        ("교과서", LocalSyntaxEvidence::MorphologySupported),
    ] {
        let text = format!("새 {token}");
        let graph = resolver
            .local_syntax(&text, 0..text.len(), 64, char::is_alphanumeric)
            .unwrap();
        let relation = graph
            .relations
            .iter()
            .find(|edge| edge.relation == SyntaxRelation::DeterminerHead)
            .unwrap();
        let head = &graph.paths[relation.right];
        assert_eq!(relation.evidence, expected);
        assert_eq!(&text[head.token.clone()], token);
        assert_eq!(
            graph.unresolved_tokens.contains(&head.token),
            expected == LocalSyntaxEvidence::UnresolvedBareCompoundHead
        );
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn shared_object_preserves_its_connective_path_and_the_direct_edge_budget() {
    use crate::LocalSyntaxCompatibility;

    let resolver = resolver_from_entries([
        atomic("천", "NNG"),
        atomic("을", "JKO"),
        atomic("접", "VV"),
        atomic("어", "EC"),
        atomic("다시", "MAG"),
        atomic("넣었다", "VV+EF"),
    ]);
    let text = "천을 접어 다시 넣었다";
    let graph = resolver
        .local_syntax(text, 0..text.len(), 32, char::is_alphanumeric)
        .unwrap();
    assert!(graph.argument_sharing_complete);
    let [shared] = graph.possible_shared_arguments.as_slice() else {
        panic!("expected one possible shared object");
    };
    assert_eq!(shared.relation, SyntaxRelation::AccusativePredicate);
    let via: Vec<_> = shared
        .through
        .iter()
        .map(|choices| &text[graph.paths[choices[0]].token.clone()])
        .collect();
    assert_eq!(via, ["접어", "다시"]);
    assert_eq!(
        graph.structure_compatibility(&[&graph.relations[0], shared]),
        LocalSyntaxCompatibility::Unresolved
    );
    let baseline_budget = graph.paths.len() + graph.relations.len();
    let limited = resolver
        .local_syntax(text, 0..text.len(), baseline_budget, char::is_alphanumeric)
        .unwrap();
    assert!(!limited.argument_sharing_complete);
    assert!(limited.possible_shared_arguments.is_empty());
    assert_eq!(limited.relations.len(), graph.relations.len());
    for text in ["천을 접어, 다시 넣었다", "천을 접어\n다시 넣었다"] {
        let separated = resolver
            .local_syntax(text, 0..text.len(), 32, char::is_alphanumeric)
            .unwrap();
        assert!(separated.possible_shared_arguments.is_empty(), "{text}");
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn opaque_connective_does_not_borrow_a_generated_lemma() {
    use crate::{LexicalAlternation, LocalSyntaxEvidence, LocalSyntaxRole};

    let resolver = resolver_from_entries([
        atomic("일러", "VV+EC"),
        atomic("일러", "VA+EC"),
        atomic("봤다", "VX+EF"),
    ]);
    let text = "일러 봤다";
    let syntax = resolver
        .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
        .unwrap();
    let origins = syntax
        .paths
        .iter()
        .filter_map(|path| path.generated_connective)
        .map(|origin| (origin.lemma.as_ref(), origin.pos, origin.alternation))
        .collect::<Vec<_>>();
    assert_eq!(
        origins,
        [
            (
                "이르다",
                PredicatePos::Adjective,
                LexicalAlternation::ReuDoubleL
            ),
            ("이르다", PredicatePos::Verb, LexicalAlternation::ReuDoubleL),
        ]
    );
    assert_eq!(
        syntax
            .paths
            .iter()
            .filter(|path| path.role == LocalSyntaxRole::Connective && !path.records.is_empty())
            .count(),
        2
    );
    let auxiliary_edges: Vec<_> = syntax
        .relations
        .iter()
        .filter(|relation| relation.relation == SyntaxRelation::VowelAuxiliary)
        .collect();
    assert!(auxiliary_edges.iter().any(|relation| {
        relation.evidence == LocalSyntaxEvidence::MorphologySupported
            && syntax.paths[relation.left]
                .generated_connective
                .is_some_and(|origin| origin.pos == PredicatePos::Verb)
    }));
    assert!(auxiliary_edges.iter().any(|relation| {
        relation.evidence == LocalSyntaxEvidence::UnresolvedConnectiveEnding
            && !syntax.paths[relation.left].records.is_empty()
    }));
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn an_aligned_regular_stem_coexists_with_an_irregular_identity() {
    use crate::LocalSyntaxRole;

    let resolver =
        resolver_from_entries([atomic("걸", "VV"), atomic("어", "EC"), atomic("고", "EC")]);
    let text = "걸어 걷고";
    let syntax = resolver
        .local_syntax(text, 0..text.len(), 32, char::is_alphanumeric)
        .unwrap();
    let aligned: Vec<_> = syntax
        .paths
        .iter()
        .filter_map(|path| path.aligned_regular_stem(text))
        .collect();
    assert_eq!(aligned, [("걸", PredicatePos::Verb)]);
    assert!(syntax.paths.iter().any(|path| {
        path.role == LocalSyntaxRole::Connective
            && path.generated_connective.is_some_and(|origin| {
                origin.lemma.as_ref() == "걷다" && origin.pos == PredicatePos::Verb
            })
    }));
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn frame_projection_requires_a_preceding_object_and_competing_finals() {
    let resolver = resolver_from_entries([
        atomic("그", "MM"),
        atomic("약", "NNG"),
        atomic("을", "JKO"),
        expression("먹고", "VV+EC", "먹/VV/*+고/EC/*"),
        expression("먹습니다", "VV+EF", "먹/VV/*+습니다/EF/*"),
        expression("먹었다", "VV+EP+EF", "먹/VV/*+었/EP/*+다/EF/*"),
        expression("먹었다", "VV+EF", "먹/VV/*+었다/EF/*"),
    ]);
    for (text, start, required) in [
        ("약을 먹고", "약을 ".len(), false),
        ("먹었다 약을", 0, false),
        ("약을 먹습니다", "약을 ".len(), false),
        ("그 약을 먹었다", "그 약을 ".len(), true),
    ] {
        let target = start..start + "먹".len();
        let syntax = resolver
            .local_syntax_for_precision(
                text,
                target,
                super::LocalPrecisionDemand {
                    object_frame: true,
                    ..Default::default()
                },
                64,
                char::is_alphanumeric,
            )
            .unwrap();
        if required {
            let syntax = syntax.unwrap();
            assert!(syntax.relations.iter().any(|edge| {
                edge.relation == SyntaxRelation::AccusativePredicate
                    && &text[syntax.paths[edge.left].token.clone()] == "약을"
                    && &text[syntax.paths[edge.right].token.clone()] == "먹었다"
            }));
            assert!(syntax.relations.iter().all(|edge| {
                matches!(
                    edge.relation,
                    SyntaxRelation::NominativePredicate | SyntaxRelation::AccusativePredicate
                )
            }));
            let full = resolver
                .complete_case_projection(text, 64, &syntax)
                .unwrap()
                .unwrap();
            assert!(
                full.relations
                    .iter()
                    .any(|edge| edge.relation == SyntaxRelation::DeterminerHead)
            );
        } else {
            assert!(syntax.is_none(), "{text}");
        }
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn local_relations_share_a_path_and_preserve_homographic_alternatives() {
    use crate::LocalSyntaxCompatibility;

    let resolver = resolver_from_entries([
        expression("쓴", "VV+ETM", "쓰/VV/*+ᆫ/ETM/*"),
        expression("쓴", "VA+ETM", "쓰/VA/*+ᆫ/ETM/*"),
        atomic("약", "NNG"),
        atomic("을", "JKO"),
        expression("검사했다", "VV+EF", "검사하/VV/*+았다/EF/*"),
    ]);
    let text = "쓴 약을 검사했다";
    let target = "쓴 ".len().."쓴 약을".len();
    let graph = resolver
        .local_syntax(text, target.clone(), 24, char::is_alphanumeric)
        .unwrap();
    let mut modifiers = graph
        .relations
        .iter()
        .filter(|edge| edge.relation == SyntaxRelation::AdnominalHead);
    let action = modifiers.next().unwrap();
    let property = modifiers.next().unwrap();
    assert!(modifiers.next().is_none());
    let object = graph
        .relations
        .iter()
        .find(|edge| edge.relation == SyntaxRelation::AccusativePredicate)
        .unwrap();
    assert_eq!(action.right, object.left);
    assert!(graph.relations_compatible(&[action, object]));
    assert!(graph.relations_compatible(&[property, object]));
    assert!(!graph.relations_compatible(&[action, property, object]));
    assert_eq!(
        graph.structure_compatibility(&[action, object]),
        LocalSyntaxCompatibility::Compatible
    );
    assert_eq!(
        graph.structure_compatibility(&[action, property, object]),
        LocalSyntaxCompatibility::MorphologyConflict
    );
    assert!(matches!(
        resolver.local_syntax(text, target, 1, char::is_alphanumeric),
        Err(ConstraintUnavailable::NodeLimit { limit: 1, .. })
    ));
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn direct_modifier_attachment_and_missing_morphology_have_distinct_outcomes() {
    use crate::{LocalSyntaxCompatibility, LocalSyntaxEvidence};

    let resolver = resolver_from_entries([
        atomic("어떤", "MM"),
        atomic("기호", "NNG"),
        atomic("값", "NNG"),
    ]);
    let text = "어떤 미등록 기호 값";
    let graph = resolver
        .local_syntax(text, 0..text.len(), 24, char::is_alphanumeric)
        .unwrap();
    let edge = graph.relations.first().expect("unresolved modifier edge");
    assert_eq!(graph.relations.len(), 1);
    assert_eq!(
        edge.evidence,
        LocalSyntaxEvidence::UnresolvedInterveningToken
    );
    let missing = "어떤 ".len().."어떤 미등록".len();
    assert_eq!(
        graph.unresolved_tokens.as_slice(),
        std::slice::from_ref(&missing)
    );
    assert_eq!(
        graph.structure_compatibility(&[edge]),
        LocalSyntaxCompatibility::Unresolved
    );

    // Explicitly select two direct hosts, with identical morphology assignments.
    let mut conflicting = edge.clone();
    conflicting.right = graph.paths.len() - 1;
    assert!(graph.relations_compatible(&[edge, &conflicting]));
    assert_eq!(
        graph.structure_compatibility(&[edge, &conflicting]),
        LocalSyntaxCompatibility::DirectAttachmentConflict
    );
}

#[test]
fn separate_prefinals_cannot_substitute_for_clause_endings() {
    let resolver = resolver_from_entries([
        atomic("가", "VV"),
        atomic("읽", "VV"),
        atomic("적", "VV"),
        atomic("시", "EF"),
        atomic("으시", "EC"),
        atomic("었", "EF"),
        atomic("겠", "EF"),
        atomic("시", "EP"),
        atomic("으시", "EP"),
        atomic("었", "EP"),
        atomic("겠", "EP"),
        atomic("다", "EF"),
        atomic("고", "EC"),
    ]);
    for token in ["가시", "읽으시", "읽었", "적겠"] {
        let observed = resolver.observe_adjacent_syntax("", " ", token);
        assert!(!observed.right_independent_final, "{token}");
        assert!(
            !resolver
                .observe_adjacent_syntax(token, " ", "")
                .left_connective,
            "{token}"
        );
    }
    for token in ["가시다", "읽었다", "적겠다"] {
        assert!(
            resolver
                .observe_adjacent_syntax("", " ", token)
                .right_independent_final,
            "{token}"
        );
    }
    assert!(
        resolver
            .observe_adjacent_syntax("읽으시고", " ", "")
            .left_connective
    );
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn nominal_modifier_heads_retain_their_external_case_roles() {
    use crate::LocalSyntaxRole;

    let resolver = resolver_from_entries([
        atomic("도시", "NNG"),
        atomic("의", "JKG"),
        atomic("그", "MM"),
        atomic("박물관", "NNG"),
        atomic("에서", "JKB"),
        atomic("오늘", "MAG"),
        expression("작은", "VA+ETM", "작/VA/*+은/ETM/*"),
        atomic("학교", "NNG"),
        atomic("정문", "NNG"),
    ]);
    for (text, relation, head, role) in [
        (
            "도시의 박물관에서",
            SyntaxRelation::GenitiveHead,
            "박물관에서",
            LocalSyntaxRole::Adverbial,
        ),
        (
            "그 박물관에서",
            SyntaxRelation::DeterminerHead,
            "박물관에서",
            LocalSyntaxRole::Adverbial,
        ),
        (
            "작은 학교의 정문",
            SyntaxRelation::AdnominalHead,
            "학교의",
            LocalSyntaxRole::Genitive,
        ),
    ] {
        let graph = resolver
            .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
            .unwrap();
        assert!(
            graph.relations.iter().any(|edge| {
                let path = &graph.paths[edge.right];
                edge.relation == relation && &text[path.token.clone()] == head && path.role == role
            }),
            "{text}"
        );
    }

    let text = "작은 오늘";
    let graph = resolver
        .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
        .unwrap();
    assert!(graph.relations.is_empty());
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn adnominal_auxiliary_path_can_support_both_relations() {
    use crate::LocalSyntaxRole;

    let resolver = resolver_from_entries([
        expression("읽어", "VV+EC", "읽/VV/*+어/EC/*"),
        expression("본", "VX+ETM", "보/VX/*+ᆫ/ETM/*"),
        atomic("책", "NNG"),
        expression("하고", "VV+EC", "하/VV/*+고/EC/*"),
        expression("있는", "VX+ETM", "있/VX/*+는/ETM/*"),
        atomic("일", "NNG"),
    ]);
    for (text, relation) in [
        ("읽어 본 책", SyntaxRelation::VowelAuxiliary),
        ("하고 있는 일", SyntaxRelation::GoAuxiliary),
    ] {
        let graph = resolver
            .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
            .unwrap();
        let (modifier, auxiliary) = graph
            .relations
            .iter()
            .filter(|edge| edge.relation == SyntaxRelation::AdnominalHead)
            .find_map(|modifier| {
                graph
                    .relations
                    .iter()
                    .find(|auxiliary| {
                        auxiliary.relation == relation && auxiliary.right == modifier.left
                    })
                    .map(|auxiliary| (modifier, auxiliary))
            })
            .unwrap_or_else(|| panic!("two relations must share the auxiliary path: {text}"));
        assert_eq!(
            graph.paths[modifier.left].role,
            LocalSyntaxRole::Auxiliary,
            "{text}"
        );
        assert!(graph.relations_compatible(&[modifier, auxiliary]), "{text}");
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn overt_argument_can_cross_an_adnominal_marked_adverbial_phrase() {
    use crate::LocalSyntaxEvidence;

    let resolver = resolver_from_entries([
        atomic("원고", "NNG"),
        atomic("를", "JKO"),
        atomic("교수", "NNG"),
        atomic("가", "JKS"),
        expression("정한", "VV+ETM", "정하/VV/*+ᆫ/ETM/*"),
        atomic("날짜", "NNG"),
        atomic("에", "JKB"),
        expression("제출했다", "VV+EF", "제출하/VV/*+았다/EF/*"),
    ]);
    let text = "원고를 교수가 정한 날짜에 제출했다";
    let graph = resolver
        .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
        .unwrap();
    let target = text.find("제출했다").unwrap();
    let relation = graph
        .relations
        .iter()
        .find(|edge| {
            edge.relation == SyntaxRelation::AccusativePredicate
                && graph.paths[edge.left].token.start == 0
                && graph.paths[edge.right].token.start == target
        })
        .expect("the adverbial phrase permits a later predicate");
    assert_eq!(relation.evidence, LocalSyntaxEvidence::MorphologySupported);
    assert_eq!(relation.through.len(), 3);
    for (paths, expected) in relation.through.iter().zip(["교수가", "정한", "날짜에"]) {
        assert!(
            paths
                .iter()
                .all(|&path| &text[graph.paths[path].token.clone()] == expected)
        );
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn derived_nominal_can_modify_a_head_without_governing_an_argument() {
    use crate::LocalSyntaxRole;
    use kfind_data::ComponentPos;

    let resolver = resolver_from_entries([
        atomic("민수", "NNP"),
        atomic("가", "JKS"),
        atomic("문화", "NNG"),
        atomic("적", "XSN"),
        atomic("적", "NNB"),
        atomic("사건", "NNG"),
        atomic("을", "JKO"),
    ]);
    let text = "민수가 문화적 사건을";
    let syntax = resolver
        .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
        .unwrap();
    let modifier = syntax
        .paths
        .iter()
        .position(|path| path.is_nominal_modifier())
        .unwrap();
    let records = &syntax.paths[modifier].records;
    assert_eq!(records[0].1.positions(), [ComponentPos::NNG]);
    assert_eq!(records[1].1.positions(), [ComponentPos::XSN]);
    assert!(
        syntax.relations.iter().any(|edge| {
            edge.relation == SyntaxRelation::AdnominalHead && edge.left == modifier
        })
    );
    assert!(!syntax.relations.iter().any(|edge| {
        edge.relation == SyntaxRelation::NominativePredicate && edge.right == modifier
    }));
    assert!(syntax.relative_constituents().is_empty());

    let text = "문화 적";
    let separated = resolver
        .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
        .unwrap();
    assert!(
        separated
            .paths
            .iter()
            .all(|path| { path.role != LocalSyntaxRole::Adnominal && !path.is_nominal_modifier() })
    );
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn an_arguments_relative_and_main_clause_attachments_compete() {
    use crate::LocalSyntaxEvidence;

    let resolver = resolver_from_entries([
        atomic("친구", "NNG"),
        atomic("의", "JKG"),
        atomic("빨리", "MAG"),
        atomic("상자", "NNG"),
        atomic("를", "JKO"),
        atomic("연구원", "NNG"),
        atomic("이", "JKS"),
        expression("포장한", "VV+ETM", "포장하/VV/*+ᆫ/ETM/*"),
        expression("고른", "VV+ETM", "고르/VV/*+ᆫ/ETM/*"),
        atomic("창고", "NNG"),
        atomic("재료", "NNG"),
        atomic("에", "JKB"),
        atomic("로", "JKB"),
        expression("맡겼다", "VV+EF", "맡기/VV/*+었다/EF/*"),
        expression("만들었다", "VV+EF", "만들/VV/*+었다/EF/*"),
    ]);
    for (text, argument, internal, external, relation) in [
        (
            "친구의 상자를 포장한 창고에 맡겼다",
            "상자를",
            "포장한",
            "맡겼다",
            SyntaxRelation::AccusativePredicate,
        ),
        (
            "상자를 빨리 포장한 창고에 맡겼다",
            "상자를",
            "포장한",
            "맡겼다",
            SyntaxRelation::AccusativePredicate,
        ),
        (
            "상자를 포장한 창고에 맡겼다",
            "상자를",
            "포장한",
            "맡겼다",
            SyntaxRelation::AccusativePredicate,
        ),
        (
            "연구원이 고른 재료로 만들었다",
            "연구원이",
            "고른",
            "만들었다",
            SyntaxRelation::NominativePredicate,
        ),
    ] {
        let graph = resolver
            .local_syntax(text, 0..text.len(), 128, char::is_alphanumeric)
            .unwrap();
        for (predicate, expected) in [
            (internal, LocalSyntaxEvidence::MorphologySupported),
            (external, LocalSyntaxEvidence::UnresolvedRelativeArgument),
        ] {
            assert!(
                graph.relations.iter().any(|edge| {
                    edge.relation == relation
                        && edge.evidence == expected
                        && &text[graph.paths[edge.left].token.clone()] == argument
                        && &text[graph.paths[edge.right].token.clone()] == predicate
                }),
                "{text}: {predicate}"
            );
        }
        assert!(
            graph.relative_constituents().iter().any(|candidate| {
                &text[graph.paths[candidate.clause.predicate].token.clone()] == internal
                    && candidate.clause.span == (0..text.find(internal).unwrap() + internal.len())
                    && candidate.extent_uncertain
            }),
            "{text}"
        );
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn fused_adnominal_origin_requires_the_predicate_ending_path() {
    let resolver = resolver_from_entries([
        expression("푼", "VV+ETM", "푸/VV/*+ᆫ/ETM/*"),
        atomic("푼", "NNBC"),
        expression("올", "VV+ETM", "오/VV/*+ᆯ/ETM/*"),
        expression("먹은", "VV+ETM", "먹/VV/*+은/ETM/*"),
    ]);
    for (word, expected) in [
        ("푼", &["푸", "풀"][..]),
        ("올", &["오", "올"]),
        ("먹은", &[]),
    ] {
        let syntax = resolver
            .local_syntax(word, 0..word.len(), 64, char::is_alphanumeric)
            .unwrap();
        let candidates: std::collections::BTreeSet<_> = syntax
            .paths
            .iter()
            .flat_map(|path| path.fused_adnominal_stems(word))
            .map(|(stem, pos)| {
                assert_eq!(pos, PredicatePos::Verb);
                stem
            })
            .collect();
        assert_eq!(
            candidates,
            expected.iter().map(|stem| (*stem).to_owned()).collect()
        );
        assert!(
            syntax
                .paths
                .iter()
                .filter(|path| path.role == crate::LocalSyntaxRole::Nominal)
                .all(|path| path.fused_adnominal_stems(word).next().is_none())
        );
    }
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn past_origins_require_a_verified_source_path_and_lexical_vowel_form() {
    use crate::{LexicalAlternation, LocalSyntaxRole};

    let resolver = resolver_from_entries([
        atomic("물", "VV"),
        atomic("걸", "VV"),
        atomic("지", "VV"),
        expression("도왔", "VV+EP", "돕/VV/*+았/EP/*"),
        atomic("었", "EP"),
        atomic("어", "EC"),
        atomic("다", "EF"),
    ]);
    for (text, lemma, alternation) in [
        ("물었다", "묻다", LexicalAlternation::DToL),
        ("걸었다", "걷다", LexicalAlternation::DToL),
        ("지었다", "짓다", LexicalAlternation::DropS),
        ("도왔다", "돕다", LexicalAlternation::BToWa),
    ] {
        let graph = resolver
            .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
            .unwrap();
        assert!(
            graph.paths.iter().any(|path| {
                path.role == LocalSyntaxRole::Final
                    && path.past_vowel_origins(text).any(|origin| {
                        origin.lemma.as_ref() == lemma && origin.alternation == alternation
                    })
            }),
            "{text}"
        );
    }
    let text = "물어";
    let graph = resolver
        .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
        .unwrap();
    assert!(
        graph
            .paths
            .iter()
            .all(|path| path.past_vowel_origins(text).next().is_none())
    );
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn local_predicate_paths_preserve_the_derived_stem_records() {
    use crate::LocalSyntaxRole;

    let resolver = resolver_from_entries([
        atomic("학생", "NNG"),
        atomic("이", "JKS"),
        atomic("정리", "NNG"),
        expression("했", "XSV+EP", "하/XSV/*+았/EP/*"),
        atomic("다", "EF"),
    ]);
    let text = "학생이 정리했다";
    let syntax = resolver
        .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
        .unwrap();
    let relation = syntax
        .relations
        .iter()
        .find(|edge| edge.relation == SyntaxRelation::NominativePredicate)
        .expect("derived predicate can host a subject");
    let predicate = &syntax.paths[relation.right];
    assert_eq!(predicate.role, LocalSyntaxRole::Final);
    assert_eq!(
        predicate
            .records
            .iter()
            .map(|(span, record)| (&text[span.clone()], record.pos()))
            .collect::<Vec<_>>(),
        [("정리", "NNG"), ("했", "XSV+EP"), ("다", "EF")],
    );
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn source_adverbial_case_cannot_borrow_another_standard_case_proof() {
    use crate::{LocalSyntaxEvidence, LocalSyntaxRole as Role};

    let resolver = resolver_from_entries([
        atomic("학생", "NNG"),
        atomic("화가", "NNG"),
        atomic("작가", "NNG"),
        atomic("운동장", "NNG"),
        atomic("도시", "NNG"),
        atomic("작품", "NNG"),
        atomic("이", "JKS"),
        atomic("이", "JKB"),
        atomic("의", "JKG"),
        atomic("의", "JKB"),
        atomic("에게", "JKB"),
        atomic("에서", "JKB"),
    ]);
    for (word, expected) in [
        ("학생이", &[Role::Subject, Role::UnresolvedParticle][..]),
        ("화가의", &[Role::Genitive, Role::UnresolvedParticle]),
        ("작가에게", &[Role::Adverbial]),
        ("운동장에서", &[Role::Adverbial]),
    ] {
        let graph = resolver
            .local_syntax(word, 0..word.len(), 64, char::is_alphanumeric)
            .unwrap();
        assert_eq!(graph.paths.len(), expected.len(), "{word}");
        for role in expected {
            let path = graph.paths.iter().find(|path| path.role == *role).unwrap();
            assert_eq!(path.token, 0..word.len());
            if *role == Role::UnresolvedParticle {
                assert_eq!(
                    path.records.last().unwrap().1.positions(),
                    [StructuralPos::JKB]
                );
            }
        }
    }

    let text = "도시의 화가의 작품";
    let graph = resolver
        .local_syntax(text, 0..text.len(), 64, char::is_alphanumeric)
        .unwrap();
    let across_genitive = graph
        .relations
        .iter()
        .find(|edge| {
            edge.relation == SyntaxRelation::GenitiveHead
                && graph.paths[edge.left].token.start == 0
                && graph.paths[edge.right].token.start == "도시의 화가의 ".len()
        })
        .unwrap();
    assert_eq!(
        across_genitive.evidence,
        LocalSyntaxEvidence::UnresolvedInterveningToken
    );
    assert!(graph.relations.iter().any(|edge| {
        edge.relation == SyntaxRelation::GenitiveHead
            && graph.paths[edge.left].token.start == "도시의 ".len()
            && graph.paths[edge.right].token.start == "도시의 화가의 ".len()
            && edge.evidence == LocalSyntaxEvidence::MorphologySupported
    }));
}

#[cfg(feature = "syntax-diagnostics")]
#[test]
fn documented_variant_endings_keep_records_without_claiming_standard_roles() {
    use crate::LocalSyntaxRole as Role;

    let resolver = resolver_from_entries([
        atomic("골", "VV"),
        atomic("놀", "VV"),
        atomic("가", "VV"),
        atomic("랏다", "EC"),
        atomic("ㄹ랏다", "EF"),
        atomic("제", "EF"),
        expression("골랐다", "VV+EP+EF", "고르/VV/*+았/EP/*+다/EF/*"),
        expression("놀랐다", "VV+EP+EF", "놀라/VV/*+았/EP/*+다/EF/*"),
    ]);
    for (word, ending) in [
        ("골랏다", "랏다"),
        ("놀랏다", "랏다"),
        ("가ㄹ랏다", "ㄹ랏다"),
        ("가제", "제"),
    ] {
        let graph = resolver
            .local_syntax(word, 0..word.len(), 32, char::is_alphanumeric)
            .unwrap();
        assert_eq!(graph.paths.len(), 1, "{word}");
        let path = &graph.paths[0];
        assert_eq!(path.role, Role::UnresolvedPredicate, "{word}");
        assert_eq!(&word[path.records[1].0.clone()], ending, "{word}");
    }
    for word in ["골랐다", "놀랐다"] {
        let graph = resolver
            .local_syntax(word, 0..word.len(), 32, char::is_alphanumeric)
            .unwrap();
        assert!(
            graph.paths.iter().any(|path| path.role == Role::Final),
            "{word}"
        );
    }
}

#[test]
fn local_argument_markers_require_the_nominal_allomorph() {
    let resolver = resolver_from_entries([
        atomic("아이", "NNG"),
        atomic("연필", "NNG"),
        atomic("민수", "NNP"),
        atomic("서울", "NNP"),
        atomic("이", "JKS"),
        atomic("가", "JKS"),
        atomic("을", "JKO"),
        atomic("를", "JKO"),
        atomic("은", "JX"),
        atomic("는", "JX"),
        atomic("누가", "NP+JKS"),
    ]);
    for (text, expected) in [
        ("아이가", true),
        ("연필이", true),
        ("누가", true),
        ("아이이", false),
        ("연필가", false),
    ] {
        assert_eq!(
            resolver.has_subject_marked_nominal(text),
            expected,
            "{text}"
        );
    }
    for (text, expected) in [
        ("아이를", true),
        ("연필을", true),
        ("아이을", false),
        ("연필를", false),
    ] {
        assert_eq!(resolver.has_object_marked_nominal(text), expected, "{text}");
    }
    for (text, expected) in [
        ("민수가", true),
        ("서울이", true),
        ("민수는", true),
        ("서울은", true),
        ("민수이", false),
        ("서울가", false),
        ("민수은", false),
        ("서울는", false),
    ] {
        assert_eq!(
            resolver.has_subject_or_topic_marked_proper_name(text),
            expected,
            "{text}"
        );
    }
}

#[test]
fn adjacent_auxiliary_evidence_preserves_an_independent_final_path() {
    let resolver = resolver_from_entries([
        atomic("놀", "VV"),
        atomic("고", "EC"),
        expression("있다", "VA+EF", "있/VA/*+다/EF/*"),
        expression("있다", "VX+EF", "있/VX/*+다/EF/*"),
    ]);
    let adjacent = resolver.observe_adjacent_syntax("놀고", " ", "있다");
    assert!(adjacent.left_connective);
    assert!(adjacent.right_independent_final);
    assert!(adjacent.right_auxiliary_final);
    assert_eq!(adjacent.relations, [SyntaxRelation::GoAuxiliary]);

    let separated = resolver.observe_adjacent_syntax("놀고", ".\n", "있다");
    assert!(separated.right_independent_final);
    assert!(separated.right_auxiliary_final);
    assert!(separated.relations.is_empty());
}

#[test]
fn prohibitive_auxiliary_uses_complete_generated_inflections() {
    for surface in [
        "마",
        "마요",
        "마라",
        "마세요",
        "마십시오",
        "마시고",
        "마시라고",
        "말아라",
    ] {
        assert!(
            matches_negative_auxiliary_inflection(surface, PredicatePos::AuxiliaryVerb),
            "{surface}",
        );
        assert!(
            !matches_negative_auxiliary_inflection(surface, PredicatePos::AuxiliaryAdjective),
            "{surface}",
        );
    }
    // Bare stems and a lexical word with the same prefix aren't complete auxiliaries.
    for surface in ["말", "마시", "마시멜로"] {
        assert!(
            !matches_negative_auxiliary_inflection(surface, PredicatePos::AuxiliaryVerb),
            "{surface}",
        );
    }
}

#[test]
fn uncontracted_negative_auxiliary_uses_both_dictionary_roles() {
    for pos in [
        PredicatePos::AuxiliaryVerb,
        PredicatePos::AuxiliaryAdjective,
    ] {
        for surface in ["아니하다", "아니하였다", "아니하셔서", "아니했다"] {
            assert!(
                matches_negative_auxiliary_inflection(surface, pos),
                "{surface} {pos:?}"
            );
        }
        for surface in ["아니", "아니다", "아니하", "아니하였"] {
            assert!(
                !matches_negative_auxiliary_inflection(surface, pos),
                "{surface} {pos:?}"
            );
        }
    }
    assert!(matches_negative_auxiliary_inflection(
        "아니하는",
        PredicatePos::AuxiliaryVerb
    ));
    assert!(!matches_negative_auxiliary_inflection(
        "아니하는",
        PredicatePos::AuxiliaryAdjective
    ));
}

#[test]
fn edge_graph_start_index_matches_a_linear_scan_at_every_byte() {
    let resolver = resolver();
    let text = "공부한";
    let graph = EdgeGraph::collect(resolver.resource(), text, 4_096).expect("bounded graph");

    for start in 0..=text.len() {
        let indexed = graph
            .starting_at(start)
            .iter()
            .map(|edge| edge.span.clone())
            .collect::<Vec<_>>();
        let linear = graph
            .edges()
            .iter()
            .filter(|edge| edge.span.start == start)
            .map(|edge| edge.span.clone())
            .collect::<Vec<_>>();
        assert_eq!(indexed, linear, "start={start}");
    }
}

#[test]
fn edge_graph_borrows_typed_pos_sequences_from_the_resource() {
    let resolver = resolver_from_entries(vec![
        atomic("가", "NNG"),
        atomic("가가", "NNG"),
        atomic("가가가", "VV+EC"),
    ]);
    let graph = EdgeGraph::collect(resolver.resource(), "가가가", 4_096).expect("bounded graph");

    let positions = graph
        .edges()
        .iter()
        .filter(|edge| graph.positions(edge) == [StructuralPos::NNG])
        .map(|edge| graph.positions(edge).as_ptr())
        .collect::<Vec<_>>();
    assert!(positions.len() > 1);
    assert!(positions.windows(2).all(|pair| pair[0] == pair[1]));
}

#[test]
fn edge_graph_iterates_source_components_from_resource_records() {
    let resolver = resolver_from_entries([expression("가나", "NNG+JX", "가/NNG/*+나/JX/*")]);
    let graph = EdgeGraph::collect(resolver.resource(), "가나", 4_096).expect("bounded graph");
    let edge = graph
        .edges()
        .iter()
        .find(|edge| edge.span == (0.."가나".len()))
        .expect("whole analysis");
    let components = graph.components(edge);

    assert_eq!(components.clone().count(), 2);
    assert_eq!(
        components.clone().collect::<Vec<_>>(),
        vec![
            ComponentPart {
                span: 0.."가".len(),
                pos: "NNG",
            },
            ComponentPart {
                span: "가".len().."가나".len(),
                pos: "JX",
            },
        ]
    );
    assert!(std::mem::size_of::<Edge<'_>>() <= std::mem::size_of::<usize>() * 6);
}

#[test]
fn aligned_nominal_prefix_requires_source_extent_and_grammatical_tail() {
    let resolver = resolver_from_entries([
        atomic("중", "XPN"),
        expression("중무장", "XPN+XR", "중/XPN/*+무장/XR/*"),
        expression("중무장포", "XPN+XR+NNG", "중/XPN/*+무장/XR/*+포/NNG/*"),
        expression("재무장", "XPN+XR", "재/XPN/*+무장/XR/*"),
        expression("재무장", "NNG", "재/NNG/*+무장/NNG/*"),
        atomic("관", "JKB+JX"),
        atomic("으로서", "JKB"),
        expression("대나무", "NNG", "대/NNG/*+나무/NNG/*"),
        expression("수개월", "XPN+XR", "수/XPN/*+개월/XR/*"),
        atomic("개월", "NNBC"),
        expression("반달", "XPN+XR", "반/XPN/*+달/XR/*"),
    ]);

    assert!(resolver.has_source_nominal_prefix("중"));
    assert!(resolver.has_aligned_nominal_prefix("중", "중무장"));
    assert!(resolver.has_aligned_nominal_prefix("중", "중무장포는"));
    assert!(!resolver.has_aligned_nominal_prefix("중무", "중무장포는"));
    assert!(!resolver.has_aligned_nominal_prefix("재", "중무장포는"));
    assert!(!resolver.has_aligned_nominal_prefix("재", "재무장관으로서"));
    assert!(!resolver.has_aligned_nominal_prefix("대", "대나무는"));
    assert!(resolver.has_aligned_nominal_prefix("재", "재무장은"));
    assert!(resolver.has_declared_nominal_component_at(0..3, "재무장은"));
    assert!(!resolver.has_declared_nominal_component_at(0..6, "재무장은"));
    assert!(!resolver.has_declared_nominal_component_at(0..3, "중무장포는"));
    assert!(!resolver.has_declared_nominal_component_at(0..3, "대나무은"));
    assert!(resolver.has_aligned_nominal_prefix("수", "수개월간"));
    assert!(resolver.has_aligned_nominal_prefix("수", "수개월간은"));
    assert!(resolver.has_aligned_nominal_prefix("반", "반달간"));
    assert!(!resolver.has_aligned_nominal_prefix("수", "수개월간선"));
    assert!(!resolver.has_aligned_nominal_prefix("중", "중무장간"));
}

#[test]
fn aligned_nominal_suffix_requires_grammatical_tail_and_preserves_alternative_components() {
    let resolver = resolver_from_entries([
        atomic("자", "XSN"),
        expression("가담자", "NNG", "가담/NNG/*+자/XSN/*"),
        expression("참여자", "NNG", "참여/NNG/*+자/XSN/*"),
        expression("참여자", "NNG", "참여/NNG/*+자/NNG/*"),
    ]);

    assert!(resolver.has_source_nominal_suffix("자"));
    assert!(resolver.has_aligned_nominal_suffix(6..9, "가담자"));
    assert!(resolver.has_aligned_nominal_suffix(6..9, "가담자들은"));
    assert!(resolver.has_aligned_nominal_suffix(6..9, "가담자이다"));
    assert!(!resolver.has_aligned_nominal_suffix(3..9, "가담자"));
    assert!(!resolver.has_aligned_nominal_suffix(6..9, "가담자이"));
    assert!(!resolver.has_aligned_nominal_suffix(6..9, "가담자수"));
    assert!(!resolver.has_aligned_nominal_suffix(6..9, "참여자는"));
}

#[test]
fn edge_graph_stops_allocating_after_the_node_limit() {
    let resolver = resolver_from_entries([atomic("가", "NNG"), atomic("가", "NNP")]);

    assert_eq!(
        EdgeGraph::collect(resolver.resource(), "가", 1).unwrap_err(),
        ConstraintUnavailable::NodeLimit {
            actual: 2,
            limit: 1,
        }
    );
}

#[test]
fn nominal_path_facts_match_direct_resource_traversal() {
    let resolver = resolver_from_entries(vec![
        atomic("나", "NNG"),
        atomic("나", "JX"),
        atomic("나나", "NNG"),
        atomic("나나", "JX"),
        atomic("나나나", "JX"),
        atomic("맨", "XPN"),
        atomic("맨나", "XPN+NNG"),
    ]);

    for text in ["나나", "나나나", "맨나나"] {
        let graph = EdgeGraph::collect(resolver.resource(), text, 4_096).expect("bounded graph");
        let facts = CommonPathFacts::collect(text, &graph).nominal_paths(text);

        assert_eq!(
            facts.particle_hosts.as_ref(),
            nominal_particle_hosts(resolver.resource(), text)
        );
        assert_eq!(
            facts.complete_particle_host,
            complete_nominal_particle_host(resolver.resource(), text)
        );
    }
}

#[test]
fn vowel_connective_extension_needs_a_matching_source_prefix() {
    let prefix = "키워";
    let text = "키워서";
    let fused = &[StructuralPos::VV, StructuralPos::EC];
    for extended in [None, Some(fused.as_slice())] {
        let mut edges = vec![(0..prefix.len(), fused.as_slice())];
        if let Some(extended) = extended {
            edges.push((0..text.len(), extended));
        }
        let graph = EdgeGraph::from_test_edges(text.len(), edges);
        let facts = CommonPathFacts::collect(text, &graph);
        assert_eq!(
            facts.terminal_ending_positions.contains(&prefix.len()),
            extended.is_some()
        );
    }
}

fn arbitrary_dense_nominal_resource() -> impl Strategy<Value = (String, Vec<(String, &'static str)>)>
{
    (1_usize..=12).prop_flat_map(|text_len| {
        let positions = [
            "NNG", "NNP", "JX", "JX+JC", "XPN", "XSN", "XR", "VV", "VV+EC", "VA+EP+EC", "EP", "EC",
            "EF", "ETM", "VX+EF", "XSV+ETM", "XPN+NNG",
        ];
        prop::collection::vec((1_usize..=text_len, 0_usize..positions.len()), 1..64).prop_map(
            move |entries| {
                (
                    "나".repeat(text_len),
                    entries
                        .into_iter()
                        .map(|(length, pos)| ("나".repeat(length), positions[pos]))
                        .collect(),
                )
            },
        )
    })
}

proptest! {
    #[test]
    fn nominal_path_facts_match_direct_resource_on_arbitrary_dense_prefixes(
        (text, entries) in arbitrary_dense_nominal_resource(),
    ) {
        let resolver = resolver_from_entries(
            entries
                .iter()
                .map(|(surface, pos)| atomic(surface, pos)),
        );
        let graph = EdgeGraph::collect(resolver.resource(), &text, 4_096).expect("bounded graph");
        let common = CommonPathFacts::collect(&text, &graph);
        let facts = common.nominal_paths(&text);
        let direct_hosts = nominal_particle_hosts(resolver.resource(), &text);

        prop_assert_eq!(facts.particle_hosts.as_ref(), direct_hosts.as_slice());
        prop_assert_eq!(
            facts.complete_particle_host,
            complete_nominal_particle_host(resolver.resource(), &text)
        );
        prop_assert_eq!(
            common.predicate_boundaries.iter().map(|boundary| {
                *boundary == super::paths::PredicateBoundary::Connective
            }).collect::<Vec<_>>(),
            reference_predicate_connective_boundaries(resolver.resource(), &text),
        );
        for start in text
            .char_indices()
            .map(|(offset, _)| offset)
            .chain(std::iter::once(text.len()))
        {
            prop_assert_eq!(
                common.ending_suffix[start],
                complete_suffix_raw(resolver.resource(), &text[start..], |pos| {
                    pos.starts_with('E')
                }),
            );
            prop_assert_eq!(
                common.particle_suffix[start],
                complete_suffix_raw(resolver.resource(), &text[start..], |pos| {
                    pos.starts_with('J')
                }),
            );
            prop_assert_eq!(
                common.nominal_prefix[start].iter().any(|&reachable| reachable),
                complete_suffix_raw(resolver.resource(), &text[..start], |pos| {
                    DataFinePos::parse(pos).is_some_and(DataFinePos::is_nominal)
                        || matches!(pos, "XPN" | "XSN" | "XR")
                }),
            );
            prop_assert_eq!(
                common.exact_nominal_end[start],
                has_exact_fine_pos(resolver.resource(), &text[..start], DataFinePos::is_nominal),
            );
        }
    }
}

fn complete_suffix_raw(
    resource: &ComponentResource,
    suffix: &str,
    accepts: impl Copy + Fn(&str) -> bool,
) -> bool {
    let mut reachable = vec![false; suffix.len() + 1];
    reachable[0] = true;
    for start in 0..suffix.len() {
        if !reachable[start] {
            continue;
        }
        resource.common_prefixes(&suffix.as_bytes()[start..], |length, analyses| {
            let Some(end) = start
                .checked_add(length)
                .filter(|&end| length > 0 && end <= suffix.len())
            else {
                return;
            };
            if analyses
                .iter()
                .any(|analysis| analysis.pos.split('+').all(accepts))
            {
                reachable[end] = true;
            }
        });
    }
    reachable[suffix.len()]
}

fn reference_predicate_connective_boundaries(
    resource: &ComponentResource,
    text: &str,
) -> Vec<bool> {
    let mut predicate_path = vec![false; text.len() + 1];
    let mut connective_boundary = vec![false; text.len() + 1];
    let mut edges = Vec::new();
    for start in text.char_indices().map(|(offset, _)| offset) {
        resource.common_prefix_groups(&text.as_bytes()[start..], |length, analyses| {
            edges.extend(
                analyses
                    .into_iter()
                    .map(|analysis| (start..start + length, analysis.pos)),
            );
        });
    }
    for (span, positions) in &edges {
        let ends_in_connective = if span.start == 0 {
            raw_predicate_path_ends_in_connective(positions)
        } else if predicate_path[span.start] {
            raw_ending_path_ends_in_connective(positions)
        } else {
            None
        };
        if let Some(ends_in_connective) = ends_in_connective {
            if ends_in_connective {
                let short_surface = &text[span.clone()];
                let is_ending_prefix = *positions == "EC"
                    && span.end < text.len()
                    && !matches!(short_surface, "아" | "어" | "여" | "게")
                    && edges.iter().any(|(candidate, pos)| {
                        *candidate == (span.start..text.len())
                            && matches!(*pos, "EC" | "EF" | "ETM")
                    });
                connective_boundary[span.end] |= !is_ending_prefix;
            } else {
                predicate_path[span.end] = true;
            }
        }
    }
    connective_boundary
}

fn raw_predicate_path_ends_in_connective(positions: &str) -> Option<bool> {
    let mut positions = positions.split('+');
    if !matches!(positions.next(), Some("VV" | "VA")) {
        return None;
    }
    raw_ending_positions_end_in_connective(positions)
}

fn raw_ending_path_ends_in_connective(positions: &str) -> Option<bool> {
    raw_ending_positions_end_in_connective(positions.split('+'))
}

fn raw_ending_positions_end_in_connective<'a>(
    positions: impl IntoIterator<Item = &'a str>,
) -> Option<bool> {
    let mut connective = false;
    for position in positions {
        match position {
            "EP" if !connective => {}
            "EC" if !connective => connective = true,
            _ => return None,
        }
    }
    Some(connective)
}

proptest! {
    #[test]
    fn edge_graph_start_index_matches_arbitrary_sorted_edges(
        text_len in 0_usize..=256,
        starts in prop::collection::vec(0_usize..256, 0..512),
    ) {
        let mut starts = starts
            .into_iter()
            .filter(|start| *start < text_len)
            .collect::<Vec<_>>();
        starts.sort_unstable();
        const NNG: &[StructuralPos] = &[StructuralPos::NNG];
        let edges = starts
            .into_iter()
            .map(|start| (start..start + 1, NNG))
            .collect::<Vec<_>>();
        let graph = EdgeGraph::from_test_edges(text_len, edges);

        for start in 0..=text_len {
            let indexed = graph
                .starting_at(start)
                .iter()
                .map(|edge| edge.span.clone())
                .collect::<Vec<_>>();
            let linear = graph
                .edges()
                .iter()
                .filter(|edge| edge.span.start == start)
                .map(|edge| edge.span.clone())
                .collect::<Vec<_>>();
            prop_assert_eq!(indexed, linear);
        }
        prop_assert!(graph.starting_at(usize::MAX).is_empty());
    }
}

fn arbitrary_unit_graph() -> impl Strategy<Value = (usize, Vec<Unit>, Range<usize>)> {
    (1_usize..=64).prop_flat_map(|text_len| {
        (
            Just(text_len),
            prop::collection::vec(
                (
                    0_usize..text_len,
                    1_usize..=text_len,
                    any::<bool>(),
                    any::<bool>(),
                    any::<bool>(),
                ),
                0..256,
            ),
            0_usize..text_len,
            1_usize..=text_len,
        )
            .prop_map(|(text_len, raw_units, core_start, core_end)| {
                let mut units = raw_units
                    .into_iter()
                    .filter(|(start, end, _, _, _)| start < end)
                    .map(|(start, end, nominal, source, aligned)| Unit {
                        span: start..end,
                        pos: if nominal {
                            DataFinePos::Nng
                        } else {
                            DataFinePos::Vv
                        },
                        evidence: if source {
                            StructuralEvidence::SourceComponent
                        } else {
                            StructuralEvidence::RuntimeComponent
                        },
                        from_whole_nominal: false,
                        aligned_pos: source || aligned,
                    })
                    .collect::<Vec<_>>();
                units.sort_unstable_by_key(|unit| {
                    (
                        unit.span.start,
                        unit.span.end,
                        unit.pos,
                        unit.evidence as u8,
                    )
                });
                let core_start = core_start.min(text_len - 1);
                let core_end = core_end.max(core_start + 1).min(text_len);
                (text_len, units, core_start..core_end)
            })
    })
}

proptest! {
    #[test]
    fn indexed_unit_paths_match_linear_reference(
        (text_len, units, core) in arbitrary_unit_graph(),
    ) {
        let graph = UnitGraph::from_sorted_by(text_len, units, |unit| unit.span.start);
        let selected = 0..text_len;

        prop_assert_eq!(
            graph.minimum_path_len(&selected, DataFinePos::is_nominal),
            linear_minimum_path_len(&graph, &selected, DataFinePos::is_nominal),
        );
        prop_assert_eq!(
            graph.contains_on_component_path(&core, &selected, |_| true),
            linear_component_path_contains(&graph, &core, &selected),
        );
    }
}
fn linear_component_path_contains(
    graph: &UnitGraph,
    core: &Range<usize>,
    selected: &Range<usize>,
) -> bool {
    let eligible = |unit: &Unit| unit.aligned_pos && unit.evidence != StructuralEvidence::Whole;
    let can_reach = |from, to| {
        let mut reachable = vec![false; selected.end + 1];
        reachable[from] = true;
        for offset in from..to {
            if reachable[offset] {
                for unit in graph.all().iter().filter(|unit| {
                    eligible(unit) && unit.span.start == offset && unit.span.end <= to
                }) {
                    reachable[unit.span.end] = true;
                }
            }
        }
        reachable[to]
    };
    graph
        .all()
        .iter()
        .any(|unit| eligible(unit) && unit.span == *core)
        && can_reach(selected.start, core.start)
        && can_reach(core.end, selected.end)
}

#[test]
fn component_path_survives_a_shorter_and_more_source_aligned_path() {
    let nominal = |span, evidence| Unit {
        span,
        pos: DataFinePos::Nng,
        evidence,
        from_whole_nominal: false,
        aligned_pos: true,
    };
    use StructuralEvidence::{RuntimeComponent, SourceComponent};
    let graph = UnitGraph::from_sorted_by(
        9,
        vec![
            nominal(0..3, SourceComponent),
            nominal(3..6, RuntimeComponent),
            nominal(3..9, SourceComponent),
            nominal(6..9, SourceComponent),
        ],
        |unit| unit.span.start,
    );
    assert!(graph.contains_on_component_path(&(3..6), &(0..9), |_| true));
    assert!(!graph.contains_on_component_path(&(3..6), &(0..8), |_| true));
    assert!(
        !graph
            .contains_on_component_path(&(3..6), &(0..9), |unit| unit.evidence == SourceComponent)
    );
}
fn linear_minimum_path_len(
    graph: &UnitGraph,
    span: &Range<usize>,
    accepts: impl Fn(DataFinePos) -> bool,
) -> Option<usize> {
    let mut costs = vec![None; span.len() + 1];
    costs[0] = Some(0_usize);
    for offset in 0..span.len() {
        let Some(cost) = costs[offset] else {
            continue;
        };
        let start = span.start + offset;
        for unit in graph.all().iter().filter(|unit| {
            unit.span.start == start && unit.span.end <= span.end && accepts(unit.pos)
        }) {
            let end = unit.span.end - span.start;
            let candidate = cost + 1;
            if costs[end].is_none_or(|current| candidate < current) {
                costs[end] = Some(candidate);
            }
        }
    }
    costs[span.len()]
}

#[test]
fn exact_pronoun_copula_ending_path_requires_the_complete_source_sequence() {
    let supported = resolver_from_entries([
        expression("누군가", "NP+VCP+EF", "누구/NP/*+이/VCP/*+ᆫ가/EF/*"),
        atomic("무언가", "NP+VCP+EC"),
    ]);
    assert!(supported.has_exact_pronoun_copula_ending_path("누군가"));
    assert!(supported.has_exact_pronoun_copula_ending_path("무언가"));

    for pos in ["NP", "NP+EF", "NP+VCP", "NNG+VCP+EF", "NP+VCP+ETM"] {
        let resolver = resolver_from_entries([atomic("누군가", pos)]);
        assert!(
            !resolver.has_exact_pronoun_copula_ending_path("누군가"),
            "unexpectedly accepted {pos}"
        );
    }
}

#[test]
fn lost_span_copula_ending_requires_an_unaligned_complete_source_sequence() {
    let resolver = resolver_from_entries([
        expression("걸까", "NNB+VCP+EF", "것/NNB/*+이/VCP/*+ᆯ까/EF/*"),
        expression("것이까", "NNB+VCP+EF", "것/NNB/*+이/VCP/*+까/EF/*"),
    ]);

    assert!(resolver.has_exact_lost_span_copula_ending_path("걸까"));
    assert!(!resolver.has_exact_lost_span_copula_ending_path("것이까"));

    for pos in [
        "NNB+EF",
        "NNB+VCP",
        "NNB+VCP+ETM",
        "NNB+VCP+EC+VCP",
        "VV+VCP+EF",
    ] {
        let resolver = resolver_from_entries([atomic("걸까", pos)]);
        assert!(
            !resolver.has_exact_lost_span_copula_ending_path("걸까"),
            "unexpectedly accepted {pos}"
        );
    }
}

#[test]
fn lost_span_copula_ending_preserves_a_complete_analysis_alongside_an_adverb() {
    let fused = expression("언젠가", "NP+VCP+EF", "언제/NP/*+이/VCP/*+ᆫ가/EF/*");
    let adverb = atomic("언젠가", "MAG");
    let adverb_only = resolver_from_entries([adverb.clone()]);
    let ambiguous = resolver_from_entries([adverb, fused]);

    assert!(!adverb_only.has_exact_lost_span_copula_ending_path("언젠가"));
    assert!(ambiguous.has_exact_lost_span_copula_ending_path("언젠가"));
}

#[test]
fn ordinary_adverb_context_rejects_a_runtime_nominal_prefix() {
    let resolver = resolver();
    let context = BoundedTokenContext {
        previous: None,
        current: "매일",
        next: Some("보고"),
        next_separated_by_list_punctuation: false,
    };

    let noun = resolver.resolve_candidate(
        context,
        spans(0.."매".len(), 0.."매일".len()),
        &[component_pattern(DataFinePos::Nng, "매")],
        128,
    );
    let adverb = resolver.resolve_candidate(
        context,
        spans(0.."매일".len(), 0.."매일".len()),
        &[whole_pattern(DataFinePos::Mag, "매일")],
        128,
    );

    assert_eq!(noun.outcome, ConstraintOutcome::Contradicted);
    assert_eq!(adverb.outcome, ConstraintOutcome::Supported);
}

#[test]
fn determiner_accepts_a_dependent_counter_before_derivational_homographs() {
    let resolver = resolver_from_entries([
        atomic("몇", "MM"),
        atomic("몇", "NR"),
        atomic("년", "NNB"),
        atomic("년", "NNBC"),
        atomic("년", "XSN"),
        atomic("년", "XR"),
    ]);
    let decision = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: Some("지난"),
            current: "몇",
            next: Some("년"),
            next_separated_by_list_punctuation: false,
        },
        spans(0.."몇".len(), 0.."몇".len()),
        &[whole_pattern(DataFinePos::Mm, "몇")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
}

#[test]
fn runtime_path_does_not_join_an_adverb_to_an_attached_predicate() {
    let resolver = resolver_from_entries([
        atomic("못", "MAG"),
        atomic("못", "NNG"),
        atomic("못했", "VA"),
        atomic("했다", "NNG"),
        atomic("다", "EF"),
    ]);
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("못했다"),
        CandidateSpans {
            core: 0.."못".len(),
            anchor: 0.."못".len(),
            consumed: 0.."못".len(),
            token: 0.."못했다".len(),
        },
        &[component_pattern(DataFinePos::Mag, "못")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);
    assert!(!ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn noun_derivation_requires_source_aligned_components() {
    let resolver = resolver_from_entries([
        atomic("못", "MAG"),
        atomic("못", "NNG"),
        atomic("공부", "NNG"),
        atomic("하", "XSV"),
        atomic("하다", "VV"),
        atomic("다", "EF"),
        expression("못하다", "VA+EF", "못하/VA/*+다/EF/*"),
        expression("공부하다", "NNG+XSV+EF", "공부/NNG/*+하/XSV/*+다/EF/*"),
    ]);
    let unsupported = resolver.resolve_candidate(
        BoundedTokenContext::current("못하다"),
        CandidateSpans {
            core: 0.."못".len(),
            anchor: 0.."못".len(),
            consumed: 0.."못".len(),
            token: 0.."못하다".len(),
        },
        &[
            component_pattern(DataFinePos::Nng, "못"),
            component_pattern(DataFinePos::Nnp, "못"),
            component_pattern(DataFinePos::Nnb, "못"),
        ],
        128,
    );
    let supported = resolver.resolve_candidate(
        BoundedTokenContext::current("공부하다"),
        CandidateSpans {
            core: 0.."공부".len(),
            anchor: 0.."공부".len(),
            consumed: 0.."공부".len(),
            token: 0.."공부하다".len(),
        },
        &[component_pattern(DataFinePos::Nng, "공부")],
        128,
    );

    assert_eq!(unsupported.outcome, ConstraintOutcome::Contradicted);
    assert!(!ProductPolicy::RecallFirst.accepts(&unsupported));
    assert_eq!(supported.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&supported));
    assert!(
        supported
            .supported
            .iter()
            .any(|support| support.evidence == StructuralEvidence::SourceComponent)
    );
}

#[test]
fn competing_whole_predicate_does_not_discard_an_aligned_nominal_component() {
    // Synthetic source rows verify that selection respects aligned analyses
    // independently of dictionary curation and of the component's spelling.
    for (stem, surface, predicate, nominal_analysis) in [
        (
            "못",
            "못하다",
            "못하/VA/*+다/EF/*",
            "못/NNG/*+하/XSA/*+다/EF/*",
        ),
        (
            "길",
            "길하다",
            "길하/VA/*+다/EF/*",
            "길/NNG/*+하/XSA/*+다/EF/*",
        ),
    ] {
        let resolver = resolver_from_entries([
            atomic(stem, "NNG"),
            expression(surface, "VA+EF", predicate),
            expression(surface, "NNG+XSA+EF", nominal_analysis),
        ]);
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(surface),
            CandidateSpans {
                core: 0..stem.len(),
                anchor: 0..stem.len(),
                consumed: 0..stem.len(),
                token: 0..surface.len(),
            },
            &[component_pattern(DataFinePos::Nng, stem)],
            128,
        );
        assert!(ProductPolicy::RecallFirst.accepts(&decision), "{surface}");
        assert!(
            decision
                .supported
                .iter()
                .any(|support| support.evidence == StructuralEvidence::SourceComponent),
            "{surface}"
        );
    }
}

#[test]
fn multisyllable_runtime_nominal_derivation_survives_a_whole_predicate() {
    let resolver = resolver_from_entries([
        atomic("재미", "NNG"),
        atomic("있", "VA"),
        atomic("어요", "EF"),
        atomic("재미있", "VA"),
    ]);
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("재미있어요"),
        CandidateSpans {
            core: 0.."재미".len(),
            anchor: 0.."재미".len(),
            consumed: 0.."재미".len(),
            token: 0.."재미있어요".len(),
        },
        &[component_pattern(DataFinePos::Nng, "재미")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn case_particle_overlap_requires_an_interior_boundary_and_a_verified_chain() {
    let entries = [
        atomic("리듬", "NNG"),
        atomic("체조", "NNG"),
        atomic("단원", "NNG"),
        atomic("학교", "NNG"),
        atomic("돌아서", "VV"),
    ];
    let resolver = resolver_from_entries(entries.clone());
    let with_compound = resolver_from_entries(entries.into_iter().chain([
        // Exercise a source-aligned alternative across the same boundary.
        expression("체조로서", "VV", "체조로/VV/*+서/VV/*"),
    ]));
    let verb = crate::PredicatePosSet::one(crate::PredicatePos::Verb);
    let particles = crate::ParticleVerifier::default();
    for (text, prefix, expected) in [
        ("리듬체조로서도", "리듬체조로", true),
        ("단원으로서도", "단원으로", true),
        ("학교에서도", "학교에", true),
        ("단원로서도", "단원로", false),
        ("학교에서도", "학교", false),
        ("학교에서도는", "학교에", false),
        ("돌아서도", "돌아", false),
    ] {
        let span = prefix.len()..prefix.len() + "서".len();
        assert_eq!(
            resolver.predicate_starts_inside_case_particle(text, span, verb, &particles),
            expected,
            "{text} at {prefix}"
        );
    }
    let prefix = "체조로".len();
    assert!(!with_compound.predicate_starts_inside_case_particle(
        "체조로서도",
        prefix..prefix + "서".len(),
        verb,
        &particles
    ));
}

#[test]
fn declared_nominal_predicate_tail_requires_aligned_pos_and_complete_ending() {
    use crate::PredicatePosSet;

    let verb = PredicatePosSet::one(PredicatePos::Verb);
    let adjective = PredicatePosSet::one(PredicatePos::Adjective);
    for (noun, predicate) in [("맛", "있"), ("멋", "있"), ("재미", "없")] {
        let stem = format!("{noun}{predicate}");
        let parts = format!("{noun}/NNG/*+{predicate}/VA/*");
        let entries = [
            expression(&stem, "VA", &parts),
            atomic(noun, "NNG"),
            atomic(predicate, "VA"),
            atomic(predicate, "VV"),
            atomic("어서", "EC"),
            atomic("는데", "EC"),
        ];
        let resolver = resolver_from_entries(entries.clone());
        let ambiguous = resolver_from_entries(entries.into_iter().chain([atomic(&stem, "VV")]));
        let core = noun.len()..stem.len();
        for ending in ["어서", "는데"] {
            let text = format!("{stem}{ending}");
            assert!(resolver.conflicts_with_declared_nominal_predicate_tail(
                &text,
                core.clone(),
                verb,
                128,
            ));
            assert!(!resolver.conflicts_with_declared_nominal_predicate_tail(
                &text,
                core.clone(),
                adjective | verb,
                128,
            ));
            assert!(!resolver.conflicts_with_declared_nominal_predicate_tail(
                &text,
                core.clone(),
                verb,
                0,
            ));
            assert!(!ambiguous.conflicts_with_declared_nominal_predicate_tail(
                &text,
                core.clone(),
                verb,
                128,
            ));
        }
        let text = format!("{stem}모르는꼬리");
        assert!(!resolver.conflicts_with_declared_nominal_predicate_tail(&text, core, verb, 128));
    }
}

#[test]
fn derived_nominal_prefix_requires_a_complete_derivational_predicate() {
    let resolver = resolver_from_entries([
        atomic("잠식", "NNG"),
        atomic("당", "XSN"),
        atomic("당하", "XSV"),
        atomic("하", "XSV"),
        atomic("기", "ETN"),
    ]);
    let core = 0.."잠식당".len();
    let supported = resolver.resolve_candidate(
        BoundedTokenContext::current("잠식당하기"),
        CandidateSpans {
            core: core.clone(),
            anchor: core.clone(),
            consumed: core,
            token: 0.."잠식당하기".len(),
        },
        &[nominal_pattern(DataFinePos::Nng, "잠식당")],
        128,
    );
    let internal = resolver.resolve_candidate(
        BoundedTokenContext::current("잠식당하기"),
        CandidateSpans {
            core: "잠".len().."잠식당".len(),
            anchor: "잠".len().."잠식당".len(),
            consumed: "잠".len().."잠식당".len(),
            token: 0.."잠식당하기".len(),
        },
        &[nominal_pattern(DataFinePos::Nng, "식당")],
        128,
    );
    let incomplete = resolver.resolve_candidate(
        BoundedTokenContext::current("잠식당하"),
        CandidateSpans {
            core: 0.."잠식당".len(),
            anchor: 0.."잠식당".len(),
            consumed: 0.."잠식당".len(),
            token: 0.."잠식당하".len(),
        },
        &[nominal_pattern(DataFinePos::Nng, "잠식당")],
        128,
    );

    assert_eq!(supported.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&supported));
    assert_eq!(
        internal.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence)
    );
    assert_eq!(
        incomplete.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence)
    );
}

#[test]
fn runtime_path_does_not_join_a_noun_to_an_attached_predicate() {
    let resolver = resolver_from_entries([
        atomic("못", "NNG"),
        atomic("못하", "VA"),
        atomic("하다", "VV"),
        atomic("하다", "NNG"),
        atomic("하", "XSV"),
        atomic("하", "JKV"),
        atomic("다", "EF"),
        atomic("다", "JX"),
    ]);
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("못하다"),
        CandidateSpans {
            core: 0.."못".len(),
            anchor: 0.."못".len(),
            consumed: 0.."못".len(),
            token: 0.."못하다".len(),
        },
        &[component_pattern(DataFinePos::Nng, "못")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);
    assert!(!ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn one_syllable_nominal_particle_path_survives_a_whole_predicate() {
    let resolver = resolver_from_entries([
        atomic("벼", "NNG"),
        atomic("를", "JKO"),
        atomic("벼를", "VV+ETM"),
    ]);
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("벼를"),
        CandidateSpans {
            core: 0.."벼".len(),
            anchor: 0.."벼".len(),
            consumed: 0.."벼를".len(),
            token: 0.."벼를".len(),
        },
        &[component_pattern(DataFinePos::Nng, "벼")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn single_particle_violation_checks_the_claimed_path_and_preserves_other_analyses() {
    use super::{ConstraintViolation, PartialConstraintViolation, StructuralConstraint};

    let resolver = resolver_from_entries([
        atomic("꽃", "NNG"),
        atomic("밭", "NNG"),
        atomic("나무", "NNG"),
        atomic("바다", "NNG"),
        atomic("길", "NNG"),
        atomic("꽃는", "VV"),
    ]);
    for (host, suffix, expected) in [
        ("꽃", "은", true),
        ("꽃", "는", false),
        ("밭", "을", true),
        ("밭", "를", false),
        ("나무", "는", true),
        ("나무", "은", false),
        ("바다", "를", true),
        ("바다", "을", false),
        ("길", "로", true),
        ("밭", "으로", true),
        ("길", "을", true),
        ("밭", "로", false),
    ] {
        let pattern = nominal_pattern(DataFinePos::Nng, host);
        let text = format!("{host}{suffix}");
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(&text),
            spans(0..host.len(), 0..text.len()),
            std::slice::from_ref(&pattern),
            128,
        );
        if expected {
            assert_eq!(decision.outcome, ConstraintOutcome::Supported, "{text}");
        } else {
            assert_eq!(
                decision.outcome,
                ConstraintOutcome::Violated(ConstraintViolation {
                    constraint: StructuralConstraint::ParticleAllomorph,
                    analysis: 0..text.len(),
                    evidence: host.len()..text.len(),
                }),
                "{text}"
            );
        }
        assert_eq!(decision.partial_violation, None, "{text}");
        assert_eq!(
            ProductPolicy::RecallFirst.accepts(&decision),
            expected,
            "{text}"
        );
    }

    let text = "꽃는";
    let partial_violation = Some(PartialConstraintViolation {
        violation: ConstraintViolation {
            constraint: StructuralConstraint::ParticleAllomorph,
            analysis: 0..text.len(),
            evidence: "꽃".len()..text.len(),
        },
        pattern_indices: vec![0],
    });
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current(text),
        spans(0.."꽃".len(), 0..text.len()),
        &[
            nominal_pattern(DataFinePos::Nng, "꽃"),
            predicate_pattern(DataFinePos::Vv, "꽃"),
        ],
        128,
    );
    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert_eq!(decision.partial_violation, partial_violation);
    assert!(
        decision
            .supported
            .iter()
            .all(|support| support.pattern_index == 1)
    );

    let unresolved = resolver.resolve_candidate(
        BoundedTokenContext::current(text),
        spans(0.."꽃".len(), 0..text.len()),
        &[
            nominal_pattern(DataFinePos::Nng, "꽃"),
            component_pattern(DataFinePos::Mag, "꽃"),
        ],
        128,
    );
    assert_eq!(
        unresolved.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence)
    );
    assert_eq!(unresolved.partial_violation, partial_violation);
}

#[test]
fn particle_violation_does_not_require_dictionary_support() {
    use super::{ConstraintViolation, PartialConstraintViolation, StructuralConstraint};

    let resolver = resolver_from_entries([atomic("길", "NNG"), atomic("는", "JX")]);
    let unresolved = ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence);
    for (host, suffix, expected) in [
        ("제놀", "는", true),
        ("모퀴", "은", true),
        ("제논", "로", true),
        ("제놀", "로", false),
        ("모퀴", "는", false),
        ("제놀", "를도", false),
        ("X86", "은", false),
    ] {
        let text = format!("{host}{suffix}");
        let spans = spans(0..host.len(), 0..text.len());
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(&text),
            spans,
            &[
                nominal_pattern(DataFinePos::Nng, host).with_candidate_contract(
                    CandidateTokenRelation::PrefixWithContinuation,
                    MorphContinuation::NominalParticles,
                    ComponentCapability::Source,
                ),
            ],
            128,
        );
        let expected = if expected {
            ConstraintOutcome::Violated(ConstraintViolation {
                constraint: StructuralConstraint::ParticleAllomorph,
                analysis: 0..text.len(),
                evidence: host.len()..text.len(),
            })
        } else {
            unresolved.clone()
        };
        assert_eq!(decision.outcome, expected, "{text}");
    }

    let context = BoundedTokenContext::current("길는");
    assert!(matches!(
        resolver.prepare_context(context, 0),
        Err(ConstraintUnavailable::NodeLimit { .. })
    ));
    let nominal = nominal_pattern(DataFinePos::Nng, "길");
    let matched = spans(0.."길".len(), 0..context.current.len());
    let violation =
        resolver.resolve_candidate(context, matched.clone(), std::slice::from_ref(&nominal), 0);
    assert_eq!(
        violation.outcome,
        ConstraintOutcome::Violated(ConstraintViolation {
            constraint: StructuralConstraint::ParticleAllomorph,
            analysis: 0..6,
            evidence: 3..6,
        })
    );
    let unresolved = resolver.resolve_candidate(
        context,
        matched,
        &[nominal, predicate_pattern(DataFinePos::Vv, "길")],
        0,
    );
    assert!(matches!(
        unresolved.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NodeLimit { .. })
    ));
    assert_eq!(
        unresolved.partial_violation,
        Some(PartialConstraintViolation {
            violation: ConstraintViolation {
                constraint: StructuralConstraint::ParticleAllomorph,
                analysis: 0..6,
                evidence: 3..6,
            },
            pattern_indices: vec![0],
        })
    );
}

#[test]
fn tagged_particle_does_not_prove_an_unlicensed_internal_boundary() {
    let resolver = resolver_from_entries([
        atomic("꽃", "NNG"),
        atomic("꽃을", "NNG"),
        atomic("꽃는", "NNG"),
        atomic("나무", "NNG"),
        atomic("나무를", "NNG"),
        atomic("나무은", "NNG"),
        atomic("을", "JKO"),
        atomic("를", "JKO"),
        atomic("은", "JX"),
        atomic("는", "JX"),
    ]);
    // The artificial whole entries make the particle tag compete with a whole path.
    for (host, tail, expected) in [
        ("꽃", "을", ConstraintOutcome::Supported),
        ("꽃", "는", ConstraintOutcome::Contradicted),
        ("나무", "를", ConstraintOutcome::Supported),
        ("나무", "은", ConstraintOutcome::Contradicted),
    ] {
        let text = format!("{host}{tail}");
        let core = 0..host.len();
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(&text),
            CandidateSpans {
                core: core.clone(),
                anchor: core.clone(),
                consumed: core,
                token: 0..text.len(),
            },
            &[component_pattern(DataFinePos::Nng, host)],
            128,
        );
        assert_eq!(decision.outcome, expected, "{text}");
    }
}

#[test]
fn source_nominal_component_uses_its_declared_host_or_a_verified_particle_tail() {
    let resolver = resolver_from_entries([
        atomic("당", "NNG"),
        atomic("철", "NNG"),
        atomic("분", "XSN"),
        atomic("간", "NNG"),
        atomic("을", "JKO"),
        atomic("불", "NNG"),
        atomic("꽃", "NNG"),
        atomic("놀이", "NNG"),
        expression("당분", "NNG", "당/NNG/*+분/XSN/*"),
        expression("철분", "NNG", "철/NNG/*+분/XSN/*"),
        expression("당분간", "NNG", "당분/NNG/*+간/NNG/*"),
        expression("철분제", "NNG", "철/NNG/*+분/XSN/*+제/XSN/*"),
        expression("불꽃", "NNG", "불/NNG/*+꽃/NNG/*"),
        expression("불꽃놀이", "NNG", "불꽃/NNG/*+놀이/NNG/*"),
    ]);
    for (query, text, supported) in [
        ("당", "당분", true),
        ("당", "당분을", true),
        ("당", "당분간", false),
        ("철", "철분제", true),
        ("불", "불꽃놀이", true),
    ] {
        let core = 0..query.len();
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(text),
            CandidateSpans {
                core: core.clone(),
                anchor: core.clone(),
                consumed: core,
                token: 0..text.len(),
            },
            &[component_pattern(DataFinePos::Nng, query)],
            128,
        );
        assert_eq!(
            ProductPolicy::RecallFirst.accepts(&decision),
            supported,
            "{text}"
        );
    }
}

#[test]
fn adjacent_nominal_preserves_independent_analyses() {
    let resolver = resolver_from_entries([
        atomic("서울", "NNP"),
        atomic("경기", "NNP"),
        atomic("일대", "NNG"),
        atomic("일대", "MM"),
        atomic("개혁", "NNG"),
        atomic("전환", "NNG"),
        atomic("수", "NNG"),
        atomic("수", "MM"),
        atomic("학생", "NNG"),
        atomic("사이", "NNG"),
        atomic("미터", "NNBC"),
        atomic("새", "NNG"),
        atomic("새", "MM"),
        atomic("오리", "NNG"),
        atomic("맡는", "VV+ETM"),
        atomic("한", "NNB"),
        atomic("한", "NNG"),
        atomic("한", "MM"),
        atomic("가지", "NNBC"),
        atomic("가지", "VV+EC"),
        atomic("해", "NNG"),
        atomic("달", "NNG"),
    ]);
    for (previous, current, next) in [
        (Some("서울"), "일대", "개혁"),
        (Some("경기"), "일대", "전환"),
        (Some("학생"), "수", "사이"),
        (None, "수", "미터"),
        (None, "새", "오리"),
        (Some("맡는"), "한", "가지"),
        (Some("맡는"), "한", "해였고"),
        (Some("맡는"), "한", "달이었고"),
    ] {
        let context = BoundedTokenContext {
            previous,
            current,
            next: Some(next),
            next_separated_by_list_punctuation: false,
        };
        let range = 0..current.len();
        let decision = resolver.resolve_candidate(
            context,
            spans(range.clone(), range),
            &[
                whole_pattern(DataFinePos::Nng, current),
                whole_pattern(DataFinePos::Mm, current),
            ],
            128,
        );
        assert_eq!(
            decision.outcome,
            ConstraintOutcome::Ambiguous,
            "{context:?}"
        );
        assert_eq!(decision.supported.len(), 2, "{context:?}");
    }
}

#[test]
fn contextual_adverb_reading_preserves_independent_nominals() {
    let resolver = resolver_from_entries([
        atomic("못", "MAG"),
        atomic("못", "NNG"),
        atomic("안", "MAG"),
        atomic("안", "NNG"),
        atomic("하", "VV"),
        atomic("했", "VV+EP"),
        atomic("박", "VV"),
        atomic("겠", "EP"),
        atomic("았", "EP"),
        atomic("어요", "EF"),
    ]);
    for (current, next) in [
        ("못", "하겠어요"),
        ("못", "했어요"),
        ("못", "박았어요"),
        ("못", "못"),
        ("안", "했어요"),
        ("안", "안"),
    ] {
        let context = BoundedTokenContext {
            previous: None,
            current,
            next: Some(next),
            next_separated_by_list_punctuation: false,
        };
        let range = 0..current.len();
        let decision = resolver.resolve_candidate(
            context,
            spans(range.clone(), range),
            &[
                whole_pattern(DataFinePos::Nng, current),
                whole_pattern(DataFinePos::Mag, current),
            ],
            128,
        );
        assert_eq!(
            decision.outcome,
            ConstraintOutcome::Ambiguous,
            "{context:?}"
        );
        assert_eq!(decision.supported.len(), 2, "{context:?}");
    }
}

#[test]
fn a_following_honorific_reading_preserves_independent_nominal_entries() {
    let resolver = resolver_from_entries([
        atomic("박", "NNP"),
        atomic("박", "NNG"),
        atomic("배", "NNP"),
        atomic("배", "NNG"),
        atomic("씨", "NNB"),
        atomic("씨", "NNG"),
        atomic("를", "JKO"),
        atomic("가", "JKS"),
    ]);
    for current in ["박", "배"] {
        for next in ["씨", "씨가", "씨를"] {
            let context = BoundedTokenContext {
                previous: None,
                current,
                next: Some(next),
                next_separated_by_list_punctuation: false,
            };
            let range = 0..current.len();
            let decision = resolver.resolve_candidate(
                context,
                spans(range.clone(), range),
                &[
                    whole_pattern(DataFinePos::Nnp, current),
                    whole_pattern(DataFinePos::Nng, current),
                ],
                128,
            );
            assert_eq!(
                decision.outcome,
                ConstraintOutcome::Ambiguous,
                "{context:?}"
            );
            assert_eq!(decision.supported.len(), 2, "{context:?}");
        }
    }
}

#[test]
fn following_nominal_preserves_complete_predicate_and_nominal_paths() {
    let resolver = resolver_from_entries([
        atomic("가진", "NNP"),
        atomic("가진", "VV+ETM"),
        atomic("지닌", "NNP"),
        atomic("지닌", "VV+ETM"),
        atomic("가지", "NNG"),
        atomic("가지", "VV+EC"),
        atomic("타지", "NNG"),
        atomic("타지", "VV+EC"),
        atomic("서울", "NNP"),
        atomic("인천", "NNP"),
        atomic("길", "NNG"),
        atomic("버스", "NNG"),
    ]);
    for (current, next, nominal) in [
        ("가진", "서울", DataFinePos::Nnp),
        ("지닌", "인천", DataFinePos::Nnp),
        ("가지", "길", DataFinePos::Nng),
        ("타지", "버스", DataFinePos::Nng),
    ] {
        let context = BoundedTokenContext {
            previous: None,
            current,
            next: Some(next),
            next_separated_by_list_punctuation: false,
        };
        let range = 0..current.len();
        let decision = resolver.resolve_candidate(
            context,
            spans(range.clone(), range),
            &[
                whole_pattern(nominal, current),
                whole_pattern(DataFinePos::Vv, current),
            ],
            128,
        );
        assert_eq!(
            decision.outcome,
            ConstraintOutcome::Ambiguous,
            "{context:?}"
        );
        assert_eq!(decision.supported.len(), 2, "{context:?}");
    }
}

#[test]
fn whole_adverb_outranks_a_graph_built_nominal_particle_host() {
    let resolver = resolver();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: None,
            current: "너무",
            next: Some("보고"),
            next_separated_by_list_punctuation: false,
        },
        spans(0.."너무".len(), 0.."너무".len()),
        &[whole_pattern(DataFinePos::Mag, "너무")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn copular_arrangement_selects_the_nominal_prefix_over_the_adverb() {
    let resolver = resolver();
    let context = BoundedTokenContext {
        previous: Some("아니라"),
        current: "매일",
        next: Some("수도"),
        next_separated_by_list_punctuation: false,
    };

    let noun = resolver.resolve_candidate(
        context,
        spans(0.."매".len(), 0.."매일".len()),
        &[component_pattern(DataFinePos::Nng, "매")],
        128,
    );
    let adverb = resolver.resolve_candidate(
        context,
        spans(0.."매일".len(), 0.."매일".len()),
        &[whole_pattern(DataFinePos::Mag, "매일")],
        128,
    );

    assert_eq!(noun.outcome, ConstraintOutcome::Supported);
    assert_eq!(adverb.outcome, ConstraintOutcome::Contradicted);
}

#[test]
fn semantic_alternatives_with_one_structure_do_not_become_ambiguous() {
    let resolver = resolver();
    let patterns = [
        component_pattern(DataFinePos::Vv, "걷"),
        component_pattern(DataFinePos::Vv, "걸"),
    ];
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("걸었고"),
        spans(0.."걸".len(), 0.."걸었고".len()),
        &patterns,
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert_eq!(decision.supported.len(), 2);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn adjacent_accusative_preserves_both_adnominal_positions() {
    let resolver = resolver_from_entries([
        atomic("책", "NNG"),
        atomic("불", "NNG"),
        atomic("사과", "NNG"),
        atomic("을", "JKO"),
        atomic("를", "JKO"),
        atomic("큰", "VV+ETM"),
        atomic("큰", "VA+ETM"),
        atomic("밝은", "VV+ETM"),
        atomic("밝은", "VA+ETM"),
        atomic("가방", "NNG"),
        atomic("곳", "NNG"),
        atomic("에", "JKB"),
    ]);
    for (current, next) in [("큰", "가방에"), ("밝은", "곳에")] {
        let patterns = [
            whole_pattern(DataFinePos::Vv, current),
            whole_pattern(DataFinePos::Va, current),
        ];
        for previous in ["책을", "불을", "사과를"] {
            // The object can attach to a later predicate, such as 책을 큰 가방에 넣었다.
            let context = BoundedTokenContext {
                previous: Some(previous),
                next: Some(next),
                ..BoundedTokenContext::current(current)
            };
            let decision = resolver.resolve_candidate(
                context,
                spans(0..current.len(), 0..current.len()),
                &patterns,
                128,
            );
            assert_eq!(
                decision.outcome,
                ConstraintOutcome::Ambiguous,
                "{context:?}"
            );
            assert_eq!(decision.supported.len(), 2, "{context:?}");
            assert!(ProductPolicy::RecallFirst.accepts(&decision), "{context:?}");
        }
    }
}

#[test]
fn whole_inflected_analysis_supports_a_predicate_stem_program() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Va, "곱").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("곱아"),
        CandidateSpans {
            core: 0.."곱".len(),
            anchor: 0.."곱아".len(),
            consumed: 0.."곱아".len(),
            token: 0.."곱아".len(),
        },
        std::slice::from_ref(&pattern),
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn source_aligned_compound_predicate_tails_survive_competing_whole_paths() {
    let resolver = resolver_from_entries([
        atomic("올라가", "VV"),
        atomic("올라", "VV+EC"),
        atomic("가", "VV"),
        atomic("생겨나", "VV"),
        atomic("생겨", "VV+EC"),
        atomic("나", "VV"),
        atomic("들어와서", "NNG"),
        atomic("들어", "VV+EC"),
        atomic("와", "VV"),
        atomic("서", "EC"),
        atomic("는", "JX"),
        atomic("끌어가", "VV"),
        expression("끌어가", "VV+EC+VX", "끌/VV/*+어/EC/*+가/VX/*"),
    ]);
    assert!(!resolver.has_declared_compound_predicate_component(
        "올라가",
        "올라".len().."올라가".len(),
        crate::PredicatePosSet::one(PredicatePos::Verb),
    ));
    assert!(resolver.has_declared_compound_predicate_component(
        "끌어가는",
        "끌어".len().."끌어가".len(),
        crate::PredicatePosSet::one(PredicatePos::AuxiliaryVerb),
    ));
    for (text, core, lexical_form, pos) in [
        (
            "올라가",
            "올라".len().."올라가".len(),
            "가",
            DataFinePos::Vv,
        ),
        (
            "생겨나",
            "생겨".len().."생겨나".len(),
            "나",
            DataFinePos::Vv,
        ),
        (
            "들어와서는",
            "들어".len().."들어와".len(),
            "오",
            DataFinePos::Vv,
        ),
        (
            "끌어가",
            "끌어".len().."끌어가".len(),
            "가",
            DataFinePos::Vx,
        ),
    ] {
        let consumed = core.start..text.len();
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(text),
            CandidateSpans {
                anchor: core.clone(),
                core,
                consumed,
                token: 0..text.len(),
            },
            &[predicate_pattern(pos, lexical_form)],
            128,
        );

        assert_eq!(decision.outcome, ConstraintOutcome::Supported, "{text}");
    }
}

#[test]
fn independent_predicate_tail_needs_support_inside_a_whole_adjectival_adnominal() {
    let left = "어려";
    let text = "어려운";
    let anchor = left.len()..text.len();
    let verbs = crate::PredicatePosSet::one(PredicatePos::Verb);
    let entries = [
        atomic(left, "VA+EC"),
        atomic("운", "VV+ETM"),
        atomic(text, "VA+ETM"),
    ];
    let resolver = resolver_from_entries(entries.clone());
    assert!(!resolver.has_source_aligned_compound_predicate_component(
        text,
        anchor.clone(),
        verbs,
        128,
    ));
    let resolver =
        resolver_from_entries(entries.clone().into_iter().chain([atomic(text, "VV+ETM")]));
    assert!(resolver.has_source_aligned_compound_predicate_component(
        text,
        anchor.clone(),
        verbs,
        128,
    ));
    let resolver = resolver_from_entries(entries.into_iter().chain([expression(
        text,
        "VA+EC+VV+ETM",
        "어/VA/*+려/EC/*+운/VV/*",
    )]));
    assert!(resolver.has_source_aligned_compound_predicate_component(text, anchor, verbs, 128));
}

#[test]
fn single_syllable_source_connective_needs_a_possible_fusion() {
    let resolver = resolver_from_entries([
        atomic("주", "VV+EC"),
        atomic("쓰", "VV+EC"),
        atomic("깨", "VV+EC"),
        atomic("봐", "VV+EC"),
        atomic("해", "VV+EC"),
        atomic("닦", "VV"),
        atomic("아", "EC"),
        atomic("무", "VV"),
        atomic("두", "VV"),
        atomic("세요", "EP+EF"),
    ]);
    let verbs = crate::PredicatePosSet::one(PredicatePos::Verb);
    for (first, last, fused) in [
        ("주", "무", false),
        ("쓰", "두", false),
        ("깨", "무", true),
        ("봐", "두", true),
        ("해", "두", true),
        ("닦아", "두", true),
    ] {
        let text = format!("{first}{last}세요");
        let anchor = first.len()..first.len() + last.len();
        assert_eq!(
            resolver.has_source_aligned_compound_predicate_component(&text, anchor, verbs, 128),
            fused,
            "{text}",
        );
    }
}

#[test]
fn crossing_predicate_requires_a_complete_path_and_preserves_aligned_components() {
    let entries = [
        atomic("주", "VV+EC"),
        atomic("무", "VV"),
        atomic("주무시", "VV"),
        atomic("주무셨", "VV+EP"),
        atomic("고", "EC"),
        atomic("다", "EF"),
    ];
    let resolver = resolver_from_entries(entries.clone());
    let with_aligned_component = resolver_from_entries(entries.into_iter().chain([
        expression("주무", "VV", "주/NNG/*+무/VV/*"),
        atomic("시", "EP"),
    ]));
    let verbs = crate::PredicatePosSet::one(PredicatePos::Verb);
    let anchor = "주".len().."주무".len();
    for text in ["주무시고", "주무셨다"] {
        assert!(resolver.predicate_crosses_unfusible_connective(text, anchor.clone(), verbs, 128));
        assert!(!resolver.predicate_crosses_unfusible_connective(text, anchor.clone(), verbs, 0));
    }
    assert!(!resolver.predicate_crosses_unfusible_connective("주무시", anchor.clone(), verbs, 128));
    assert!(
        !with_aligned_component.predicate_crosses_unfusible_connective(
            "주무시고",
            anchor,
            verbs,
            128
        )
    );
}

#[test]
fn nominal_derivation_across_a_connective_preserves_declared_compounds() {
    let entries = [atomic("신고", "NNG"), atomic("한", "XSV+ETM")];
    let verbs = crate::PredicatePosSet::one(PredicatePos::Verb);
    let check = |resolver: &ConstraintResolver, text: &str| {
        resolver.has_derivational_ha_after_connective(text, "신".len(), "신고".len(), verbs)
    };
    let derived = resolver_from_entries(entries.clone());
    assert!(check(&derived, "신고한"));
    assert!(!check(&derived, "신고 한"));
    assert!(!check(&derived, "신고하"));

    // This synthetic component row exercises preservation of a simultaneous
    // source-declared predicate path at the same boundary.
    let with_compound = resolver_from_entries(entries.into_iter().chain([expression(
        "신고한",
        "VV+EC+VV",
        "신/VV/*+고/EC/*+한/VV/*",
    )]));
    assert!(!check(&with_compound, "신고한"));
}

#[test]
fn split_ending_does_not_license_an_internal_predicate() {
    let entries = [
        atomic("묻", "VV"),
        atomic("거", "EC"),
        atomic("거나", "EC"),
        atomic("나", "VV+EF"),
        atomic("어", "EC"),
        atomic("어나", "EC"),
        atomic("묻어나", "VV"),
    ];
    let resolver = resolver_from_entries(entries.clone());
    let verbs = crate::PredicatePosSet::one(PredicatePos::Verb);
    let core = "묻거".len().."묻거나".len();
    for (text, supports_join) in [("묻거나", false), ("묻어나", true)] {
        assert_eq!(
            resolver.has_source_aligned_compound_predicate_component(
                text,
                core.clone(),
                verbs,
                128
            ),
            supports_join,
            "{text}"
        );
    }
    // A whole analysis with a single modifier fine POS blocks a runtime-only split.
    let with_whole_modifier = resolver_from_entries(
        entries
            .clone()
            .into_iter()
            .chain([atomic("묻어나", "MAG+EC")]),
    );
    assert!(
        !with_whole_modifier.has_source_aligned_compound_predicate_component(
            "묻어나",
            core.clone(),
            verbs,
            128,
        )
    );
    let with_nonatomic_modifier =
        resolver_from_entries(entries.into_iter().chain([atomic("묻어나", "MAG+JX")]));
    assert!(
        with_nonatomic_modifier.has_source_aligned_compound_predicate_component(
            "묻어나",
            core.clone(),
            verbs,
            128,
        )
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("묻거나"),
        CandidateSpans {
            core: core.clone(),
            anchor: core.clone(),
            consumed: core,
            token: 0.."묻거나".len(),
        },
        &[predicate_pattern(DataFinePos::Vv, "나")],
        0,
    );
    assert!(matches!(
        decision.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NodeLimit { .. })
    ));
}

#[test]
fn selected_nominal_particle_path_rejects_a_competing_predicate_tail() {
    let resolver = resolver_from_entries([
        atomic("문서", "NNG"),
        atomic("가", "JKS"),
        atomic("문", "VV"),
        atomic("서", "EC"),
        atomic("가", "VV"),
    ]);
    let text = "문서가";
    let core = "문서".len()..text.len();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current(text),
        CandidateSpans {
            anchor: core.clone(),
            core: core.clone(),
            consumed: core,
            token: 0..text.len(),
        },
        &[predicate_pattern(DataFinePos::Vv, "가")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);
}

#[test]
fn compound_tail_with_a_declared_boundary_survives_a_whole_modifier() {
    let resolver = resolver_from_entries([
        atomic("돌아오는", "MAG"),
        expression(
            "돌아오는",
            "VV+EC+VV+ETM",
            "돌/VV/*+아/EC/*+오/VV/*+는/ETM/*",
        ),
        atomic("걸어가는", "MAJ"),
        expression(
            "걸어가는",
            "VV+EC+VV+ETM",
            "걸/VV/*+어/EC/*+가/VV/*+는/ETM/*",
        ),
    ]);
    let verb = crate::PredicatePosSet::one(PredicatePos::Verb);
    for text in ["돌아오는", "걸어가는"] {
        assert!(resolver.has_whole_modifier(text), "{text}");
        assert!(
            resolver.has_source_aligned_compound_predicate_component(
                text,
                "돌아".len().."돌아오".len(),
                verb,
                128,
            ),
            "{text}",
        );
    }
}

#[test]
fn compound_tail_requires_a_complete_ending_after_a_prefinal() {
    let resolver = resolver_from_entries([
        expression("돌아오시", "VV+EC+VV+EP", "돌/VV/*+아/EC/*+오/VV/*+시/EP/*"),
        expression("걸어", "VV+EC", "걸/VV/*+어/EC/*"),
        atomic("가", "VV"),
        atomic("시", "EP"),
        atomic("겠", "EP"),
        atomic("고", "EC"),
        atomic("더니", "EC"),
        atomic("다", "EF"),
        atomic("도", "JX"),
    ]);
    let verb = crate::PredicatePosSet::one(PredicatePos::Verb);
    let anchor = "돌아".len().."돌아오".len();
    for (text, complete) in [
        ("돌아오시", false),
        ("돌아오시도", false),
        ("돌아오시겠다", true),
        ("돌아오시더니", true),
        ("돌아오시고도", true),
        ("걸어가", true),
        ("걸어가시", false),
        ("걸어가시도", false),
        ("걸어가시겠다", true),
        ("걸어가시더니", true),
        ("걸어가시고도", true),
    ] {
        assert_eq!(
            resolver.has_source_aligned_compound_predicate_component(
                text,
                anchor.clone(),
                verb,
                128,
            ),
            complete,
            "{text}",
        );
    }
}

#[test]
fn compound_tail_requires_a_particle_host_after_an_adnominal_ending() {
    let resolver = resolver_from_entries([
        expression(
            "돌아오는",
            "VV+EC+VV+ETM",
            "돌/VV/*+아/EC/*+오/VV/*+는/ETM/*",
        ),
        expression("걸어", "VV+EC", "걸/VV/*+어/EC/*"),
        atomic("가", "VV"),
        atomic("는", "ETM"),
        atomic("는지", "EC"),
        atomic("기", "ETN"),
        atomic("도", "JX"),
        atomic("만", "JX"),
    ]);
    let verb = crate::PredicatePosSet::one(crate::PredicatePos::Verb);
    let anchor = "돌아".len().."돌아오".len();
    for (text, complete) in [
        ("돌아오는", true),
        ("돌아오는도", false),
        ("걸어가는", true),
        ("걸어가는도", false),
        ("걸어가는지도", true),
        ("걸어가기만", true),
    ] {
        assert_eq!(
            resolver.has_source_aligned_compound_predicate_component(
                text,
                anchor.clone(),
                verb,
                128,
            ),
            complete,
            "{text}",
        );
    }
}

#[test]
fn compound_predicate_tail_requires_a_complete_typed_path() {
    let pattern = predicate_pattern(DataFinePos::Vv, "가");
    for entries in [
        [
            atomic("올라", "NNG+EC"),
            atomic("가", "VV"),
            atomic("말", "NNG"),
        ],
        [
            atomic("올라", "VV+EC"),
            atomic("가", "VV"),
            atomic("말", "NNG"),
        ],
    ] {
        let resolver = resolver_from_entries(entries);
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current("올라가말"),
            CandidateSpans {
                core: "올라".len().."올라가".len(),
                anchor: "올라".len().."올라가".len(),
                consumed: "올라".len().."올라가".len(),
                token: 0.."올라가말".len(),
            },
            std::slice::from_ref(&pattern),
            128,
        );

        assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);
    }

    let resolver = resolver_from_entries([
        atomic("그러나", "MAJ"),
        atomic("그러", "VV+EC"),
        atomic("나", "VV+EF"),
    ]);
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("그러나"),
        CandidateSpans {
            core: "그러".len().."그러나".len(),
            anchor: "그러".len().."그러나".len(),
            consumed: "그러".len().."그러나".len(),
            token: 0.."그러나".len(),
        },
        std::slice::from_ref(&pattern),
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);

    let resolver = resolver_from_entries([
        atomic("친", "VV+ETM"),
        atomic("구", "EC"),
        atomic("가", "VV"),
        atomic("친구", "NNG"),
        atomic("가", "JKS"),
    ]);
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("친구가"),
        CandidateSpans {
            core: "친구".len().."친구가".len(),
            anchor: "친구".len().."친구가".len(),
            consumed: "친구".len().."친구가".len(),
            token: 0.."친구가".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);
}

#[test]
fn consumed_predicate_prefix_is_valid_inside_the_surrounding_token() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Va, "곱").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("곱아다"),
        CandidateSpans {
            core: 0.."곱".len(),
            anchor: 0.."곱아".len(),
            consumed: 0.."곱아".len(),
            token: 0.."곱아다".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn copula_prefix_remains_valid_after_a_nominal_host() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Vcp, "이").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("학생일"),
        CandidateSpans {
            core: "학생".len().."학생이".len(),
            anchor: "학생".len().."학생일".len(),
            consumed: "학생".len().."학생일".len(),
            token: 0.."학생일".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn copula_components_follow_complete_nominal_hosts() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Vcp, "이").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    for (text, core, anchor, consumed) in [
        ("동안이었습니다", 6..9, 6..21, 6..21),
        ("끝인가", 3..6, 3..6, 3..9),
        ("곳인", 3..6, 3..6, 3..6),
        ("공학입니다", 6..9, 6..15, 6..15),
    ] {
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(text),
            CandidateSpans {
                core,
                anchor,
                consumed,
                token: 0..text.len(),
            },
            std::slice::from_ref(&pattern),
            128,
        );

        assert_eq!(decision.outcome, ConstraintOutcome::Supported, "{text}");
        assert!(ProductPolicy::RecallFirst.accepts(&decision), "{text}");
    }
}

#[test]
fn nominal_hosts_before_complete_copula_suffixes_are_supported() {
    let resolver = resolver();
    for (text, host, pos) in [
        ("결과이다", "결과", DataFinePos::Nng),
        ("왕친입니다", "왕친", DataFinePos::Nnp),
        ("고체이긴", "고체", DataFinePos::Nng),
        ("것이었다", "것", DataFinePos::Nnb),
        ("바튼반도이다", "바튼반도", DataFinePos::Nnp),
    ] {
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(text),
            CandidateSpans {
                core: 0..host.len(),
                anchor: 0..host.len(),
                consumed: 0..host.len(),
                token: 0..text.len(),
            },
            &[nominal_pattern(pos, host)],
            128,
        );

        assert_eq!(decision.outcome, ConstraintOutcome::Supported, "{text}");
        assert!(ProductPolicy::RecallFirst.accepts(&decision), "{text}");
    }
}

#[test]
fn nominal_copula_hosts_do_not_skip_or_overlap_the_copula() {
    let resolver = resolver();
    let unresolved = ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence);
    for (text, host, pos, outcome) in [
        (
            "홍씨이다",
            "홍",
            DataFinePos::Nnp,
            ConstraintOutcome::Contradicted,
        ),
        (
            "맛있다",
            "맛",
            DataFinePos::Nng,
            ConstraintOutcome::Contradicted,
        ),
        (
            "이다",
            "이",
            DataFinePos::Nng,
            ConstraintOutcome::Contradicted,
        ),
        ("반는", "반", DataFinePos::Nng, unresolved),
    ] {
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(text),
            CandidateSpans {
                core: 0..host.len(),
                anchor: 0..host.len(),
                consumed: 0..host.len(),
                token: 0..text.len(),
            },
            &[nominal_pattern(pos, host)],
            128,
        );

        assert_eq!(decision.outcome, outcome, "{text}");
        assert!(!ProductPolicy::RecallFirst.accepts(&decision), "{text}");
    }
}

#[test]
fn nominal_copula_hosts_require_a_surface_ending_after_the_stem_and_prefinals() {
    let resolver = resolver_from_entries([
        atomic("나", "NP"),
        atomic("나이", "NNG"),
        atomic("이", "VCP"),
        atomic("이", "VCP+EF"),
        atomic("입", "VCP"),
        atomic("입", "VCP+EF"),
        atomic("이었", "VCP+EP"),
        atomic("었", "EP"),
        atomic("다", "EF"),
        atomic("니다", "EF"),
        atomic("도", "JX"),
    ]);
    for (text, expected) in [
        ("나이", false),
        ("나입", false),
        ("나이도", false),
        ("나이었", false),
        ("나이었도", false),
        ("나이다", true),
        ("나입니다", true),
        ("나이었다", true),
    ] {
        let prepared = resolver
            .prepare_context_for_candidate(BoundedTokenContext::current(text), 128, true, false)
            .expect("bounded token");
        assert_eq!(
            prepared.has_nominal_copula_host(&(0.."나".len())),
            expected,
            "{text}"
        );
    }
}

#[test]
fn whole_adverb_still_rejects_a_copula_suffix() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Vcp, "이").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: None,
            current: "매일",
            next: Some("보고"),
            next_separated_by_list_punctuation: false,
        },
        CandidateSpans {
            core: 3..6,
            anchor: 3..6,
            consumed: 3..6,
            token: 0..6,
        },
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);
    assert!(!ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn longest_nominal_particle_host_hides_an_inner_component() {
    let resolver = resolver();
    let inner = resolver.resolve_candidate(
        BoundedTokenContext::current("매일을"),
        spans(0.."매".len(), 0.."매일을".len()),
        &[component_pattern(DataFinePos::Nng, "매")],
        128,
    );
    let host = resolver.resolve_candidate(
        BoundedTokenContext::current("매일을"),
        spans(0.."매일".len(), 0.."매일을".len()),
        &[component_pattern(DataFinePos::Nng, "매일")],
        128,
    );

    assert_eq!(inner.outcome, ConstraintOutcome::Contradicted);
    assert_eq!(host.outcome, ConstraintOutcome::Supported);
}

#[test]
fn competing_nominal_particle_hosts_are_all_preserved() {
    let resolver = resolver_from_entries([
        atomic("후", "NNG"),
        atomic("후에", "NNP"),
        atomic("에", "JKB"),
        atomic("도", "JX"),
    ]);
    let shorter = resolver.resolve_candidate(
        BoundedTokenContext::current("후에도"),
        spans(0.."후".len(), 0.."후에도".len()),
        &[nominal_pattern(DataFinePos::Nng, "후")],
        128,
    );
    let longer = resolver.resolve_candidate(
        BoundedTokenContext::current("후에도"),
        spans(0.."후에".len(), 0.."후에도".len()),
        &[nominal_pattern(DataFinePos::Nnp, "후에")],
        128,
    );

    assert_eq!(shorter.outcome, ConstraintOutcome::Supported);
    assert_eq!(longer.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&shorter));
    assert!(ProductPolicy::RecallFirst.accepts(&longer));
}

#[test]
fn exact_nominal_particle_host_outranks_a_longer_runtime_decomposition() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Nng, "학교").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::NominalParticles,
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("학교에서"),
        spans(0.."학교".len(), 0.."학교에서".len()),
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn exact_nominal_particle_host_preserves_an_alternate_source_component() {
    let resolver = resolver_from_entries([
        atomic("산길", "NNG"),
        expression("산길", "NNG+NNG", "산/NNG/*+길/NNG/*"),
        atomic("밤길", "NNG"),
        expression("밤길", "NNG", "밤/NNG/*+길/NNG/*"),
        atomic("숲길", "NNG"),
        atomic("을", "JKO"),
        atomic("로", "JKB"),
    ]);
    let core = "산".len().."산길".len();
    for (text, supported) in [("산길을", true), ("밤길로", true), ("숲길을", false)] {
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(text),
            spans(core.clone(), core.start..text.len()),
            &[nominal_pattern(DataFinePos::Nng, "길")],
            128,
        );
        assert_eq!(
            ProductPolicy::RecallFirst.accepts(&decision),
            supported,
            "{text}"
        );
        if supported {
            assert_eq!(decision.outcome, ConstraintOutcome::Supported, "{text}");
            assert_eq!(
                decision.supported[0].evidence,
                StructuralEvidence::SourceComponent
            );
        }
    }
}

#[test]
fn preferred_leading_source_component_accepts_a_particle_tail() {
    let resolver = resolver_from_entries([
        atomic("물", "NNG"),
        expression("물줄기", "NNG", "물/NNG/*+줄기/NNG/*"),
        atomic("는", "JX"),
    ]);
    let core = 0.."물".len();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("물줄기는"),
        CandidateSpans {
            core: core.clone(),
            anchor: core.clone(),
            consumed: 0.."물줄기는".len(),
            token: 0.."물줄기는".len(),
        },
        &[nominal_pattern(DataFinePos::Nng, "물")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn whole_nominal_source_component_outranks_a_shorter_particle_host() {
    let resolver = resolver();
    let core = "자본".len().."자본주의".len();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("자본주의"),
        CandidateSpans {
            core: core.clone(),
            anchor: core.clone(),
            consumed: core,
            token: 0.."자본주의".len(),
        },
        &[component_pattern(DataFinePos::Nng, "주의")],
        128,
    );
    let crossing = resolver.resolve_candidate(
        BoundedTokenContext::current("자본주의"),
        CandidateSpans {
            core: "자".len().."자본주".len(),
            anchor: "자".len().."자본주".len(),
            consumed: "자".len().."자본주".len(),
            token: 0.."자본주의".len(),
        },
        &[component_pattern(DataFinePos::Nng, "본주")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(
        decision
            .supported
            .iter()
            .any(|support| support.evidence == StructuralEvidence::SourceComponent)
    );
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
    assert_eq!(
        crossing.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence)
    );
    assert!(!ProductPolicy::RecallFirst.accepts(&crossing));
}

#[test]
fn modifier_led_nominal_path_preserves_exact_tail_components() {
    let resolver = resolver_from_entries([
        atomic("어", "VV"),
        atomic("느", "NNG"),
        atomic("어느", "MM"),
        atomic("어느", "NP"),
        atomic("날", "NNG"),
        atomic("날", "JKO"),
        atomic("매", "MM"),
        atomic("매", "NNG"),
        atomic("일", "NNG"),
        atomic("일", "JKO"),
        atomic("매일", "MAG"),
        atomic("아무", "MM"),
        atomic("아무", "NP"),
        atomic("나", "NP"),
        atomic("나", "JKO"),
        atomic("칠", "MM"),
        atomic("칠", "NR"),
        atomic("월", "NNG"),
        atomic("월", "NNBC"),
        atomic("소", "MM"),
        atomic("소", "NNG"),
        atomic("년", "NNG"),
        atomic("년", "NNB"),
        atomic("은", "JX"),
    ]);
    let day = "어느".len().."어느날".len();
    let day_decision = resolver.resolve_candidate(
        BoundedTokenContext::current("어느날"),
        CandidateSpans {
            core: day.clone(),
            anchor: day.clone(),
            consumed: day,
            token: 0.."어느날".len(),
        },
        &[component_pattern(DataFinePos::Nng, "날")],
        128,
    );
    let every_day = "매".len().."매일".len();
    let every_day_decision = resolver.resolve_candidate(
        BoundedTokenContext::current("매일"),
        CandidateSpans {
            core: every_day.clone(),
            anchor: every_day.clone(),
            consumed: every_day,
            token: 0.."매일".len(),
        },
        &[component_pattern(DataFinePos::Nng, "일")],
        128,
    );
    let anyone = "아무".len().."아무나".len();
    let anyone_decision = resolver.resolve_candidate(
        BoundedTokenContext::current("아무나"),
        CandidateSpans {
            core: anyone.clone(),
            anchor: anyone.clone(),
            consumed: anyone,
            token: 0.."아무나".len(),
        },
        &[component_pattern(DataFinePos::Np, "나")],
        128,
    );
    let month = "칠".len().."칠월".len();
    let month_decision = resolver.resolve_candidate(
        BoundedTokenContext::current("칠월"),
        CandidateSpans {
            core: month.clone(),
            anchor: month.clone(),
            consumed: month,
            token: 0.."칠월".len(),
        },
        &[component_pattern(DataFinePos::Nng, "월")],
        128,
    );
    let year = "소".len().."소년".len();
    let boy_decision = resolver.resolve_candidate(
        BoundedTokenContext::current("소년은"),
        CandidateSpans {
            core: year.clone(),
            anchor: year.clone(),
            consumed: "소".len().."소년은".len(),
            token: 0.."소년은".len(),
        },
        &[component_pattern(DataFinePos::Nng, "년")],
        128,
    );

    assert_eq!(day_decision.outcome, ConstraintOutcome::Supported);
    assert_eq!(every_day_decision.outcome, ConstraintOutcome::Contradicted);
    assert_eq!(anyone_decision.outcome, ConstraintOutcome::Contradicted);
    assert_eq!(month_decision.outcome, ConstraintOutcome::Supported);
    assert_eq!(boy_decision.outcome, ConstraintOutcome::Contradicted);
}

#[test]
fn exact_nominal_token_survives_a_graph_only_decomposition() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Nng, "선거운동").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::NominalParticles,
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("선거운동"),
        spans(0.."선거운동".len(), 0.."선거운동".len()),
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn complete_graph_nominal_host_consumes_its_particle() {
    let resolver = resolver();
    let host = 0.."선거운동".len();
    let pattern = nominal_pattern(DataFinePos::Nng, "선거운동");
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("선거운동과"),
        CandidateSpans {
            core: host.clone(),
            anchor: host.clone(),
            consumed: 0.."선거운동과".len(),
            token: 0.."선거운동과".len(),
        },
        std::slice::from_ref(&pattern),
        128,
    );
    let incomplete = resolver.resolve_candidate(
        BoundedTokenContext::current("선거운동과"),
        CandidateSpans {
            core: host.clone(),
            anchor: host.clone(),
            consumed: host,
            token: 0.."선거운동과".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
    assert_eq!(
        incomplete.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence)
    );
}

#[test]
fn graph_only_nominal_token_still_rejects_an_internal_substring() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Nng, "거운동").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::NominalParticles,
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("선거운동"),
        CandidateSpans {
            core: "선".len().."선거운동".len(),
            anchor: "선".len().."선거운동".len(),
            consumed: "선".len().."선거운동".len(),
            token: 0.."선거운동".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(
        decision.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence)
    );
    assert!(!ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn multisyllable_nominal_prefix_survives_a_graph_built_particle_host() {
    let resolver = resolver();
    let core = 0.."둥그스름".len();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("둥그스름하게"),
        CandidateSpans {
            core: core.clone(),
            anchor: core.clone(),
            consumed: core,
            token: 0.."둥그스름하게".len(),
        },
        &[component_pattern(DataFinePos::Nng, "둥그스름")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn dependent_noun_after_a_proper_noun_consumes_its_particle() {
    let resolver = resolver();
    let core = "요코".len().."요코씨".len();
    let pattern = QueryMorphPattern::new(DataFinePos::Nnb, "씨").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::NominalParticles,
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("요코씨는"),
        CandidateSpans {
            core: core.clone(),
            anchor: core.clone(),
            consumed: core.start.."요코씨는".len(),
            token: 0.."요코씨는".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn one_syllable_suffix_without_a_proper_noun_frame_is_rejected() {
    let resolver = resolver();
    let core = "날".len().."날씨".len();
    let pattern = QueryMorphPattern::new(DataFinePos::Nnb, "씨").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::NominalParticles,
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("날씨는"),
        CandidateSpans {
            core: core.clone(),
            anchor: core.clone(),
            consumed: core.start.."날씨는".len(),
            token: 0.."날씨는".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);
    assert!(!ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn attached_nominal_suffix_requires_a_complete_nominal_particle_path() {
    let resolver = resolver_from_entries([
        atomic("책임", "NNG"),
        atomic("하", "NNG"),
        atomic("하", "JKV"),
        atomic("에서", "JKB"),
        atomic("날", "NNG"),
        atomic("씨", "NNG"),
        atomic("날씨", "NNG"),
        atomic("는", "JX"),
        atomic("빙원", "NNG"),
        atomic("옆", "NNG"),
        atomic("에", "JKB"),
    ]);
    let target_start = "책임".len();
    let target_end = "책임하".len();
    let supported = resolver.resolve_candidate(
        BoundedTokenContext::current("책임하에서"),
        CandidateSpans {
            core: target_start..target_end,
            anchor: target_start..target_end,
            consumed: target_start.."책임하에서".len(),
            token: 0.."책임하에서".len(),
        },
        &[nominal_pattern(DataFinePos::Nng, "하")],
        128,
    );
    let lexicalized_start = "날".len();
    let lexicalized_end = "날씨".len();
    let lexicalized = resolver.resolve_candidate(
        BoundedTokenContext::current("날씨는"),
        CandidateSpans {
            core: lexicalized_start..lexicalized_end,
            anchor: lexicalized_start..lexicalized_end,
            consumed: lexicalized_start.."날씨는".len(),
            token: 0.."날씨는".len(),
        },
        &[nominal_pattern(DataFinePos::Nng, "씨")],
        128,
    );
    let without_particle = resolver.resolve_candidate(
        BoundedTokenContext::current("책임하"),
        CandidateSpans {
            core: target_start..target_end,
            anchor: target_start..target_end,
            consumed: target_start..target_end,
            token: 0..target_end,
        },
        &[nominal_pattern(DataFinePos::Nng, "하")],
        128,
    );
    let independent_start = "빙원".len();
    let independent_end = "빙원옆".len();
    let independent = resolver.resolve_candidate(
        BoundedTokenContext::current("빙원옆에"),
        CandidateSpans {
            core: independent_start..independent_end,
            anchor: independent_start..independent_end,
            consumed: independent_start.."빙원옆에".len(),
            token: 0.."빙원옆에".len(),
        },
        &[nominal_pattern(DataFinePos::Nng, "옆")],
        128,
    );

    assert_eq!(supported.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&supported));
    assert_eq!(lexicalized.outcome, ConstraintOutcome::Contradicted);
    assert_eq!(without_particle.outcome, ConstraintOutcome::Contradicted);
    assert_eq!(independent.outcome, ConstraintOutcome::Contradicted);
}

#[test]
fn ascii_number_supports_only_an_aligned_numeric_unit() {
    let resolver = resolver();
    let year_start = "2014".len();
    let year = resolver.resolve_candidate(
        BoundedTokenContext::current("2014년"),
        CandidateSpans {
            core: year_start.."2014년".len(),
            anchor: year_start.."2014년".len(),
            consumed: year_start.."2014년".len(),
            token: 0.."2014년".len(),
        },
        &[component_pattern(DataFinePos::Nnb, "년")],
        128,
    );
    let thousand_start = "4".len();
    let thousand = resolver.resolve_candidate(
        BoundedTokenContext::current("4천"),
        CandidateSpans {
            core: thousand_start.."4천".len(),
            anchor: thousand_start.."4천".len(),
            consumed: thousand_start.."4천".len(),
            token: 0.."4천".len(),
        },
        &[component_pattern(DataFinePos::Nr, "천")],
        128,
    );

    assert_eq!(year.outcome, ConstraintOutcome::Supported);
    assert_eq!(thousand.outcome, ConstraintOutcome::Supported);
}

#[test]
fn numeric_unit_symbol_selects_nominative_by_its_korean_name() {
    let resolver = resolver();
    for unit in [
        "ms", "m", "cm", "µm", "μm", "dam", "A", "mA", "cd", "%", "Hz", "W", "°C", "V", "S", "Wb",
        "T", "H", "lx", "Gy", "Sv",
    ] {
        assert!(resolver.has_nominative_numeric_unit(unit, "가"), "{unit}");
        assert!(!resolver.has_nominative_numeric_unit(unit, "이"), "{unit}");
    }
    for unit in [
        "kg", "mg", "K", "mol", "mmol", "rad", "sr", "N", "Pa", "kPa", "J", "C", "F", "Ω", "kΩ",
        "lm", "Bq", "kat",
    ] {
        assert!(resolver.has_nominative_numeric_unit(unit, "이"), "{unit}");
        assert!(!resolver.has_nominative_numeric_unit(unit, "가"), "{unit}");
    }
    // 의도적으로 복합 접두어, 대문자 오기, 접두어가 붙은 백분율 기호를 거부한다.
    for unit in ["mkg", "Kg", "k%", "x", ""] {
        assert!(!resolver.has_nominative_numeric_unit(unit, "가"), "{unit}");
        assert!(!resolver.has_nominative_numeric_unit(unit, "이"), "{unit}");
    }
}

#[test]
fn ascii_numeric_unit_consumes_a_complete_particle_chain() {
    let resolver = resolver();
    let unit_start = "197".len();
    let unit_end = "197명".len();
    let pattern = QueryMorphPattern::new(DataFinePos::Nnb, "명").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::NominalParticles,
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("197명이"),
        CandidateSpans {
            core: unit_start..unit_end,
            anchor: unit_start..unit_end,
            consumed: unit_start.."197명이".len(),
            token: 0.."197명이".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
}

#[test]
fn ascii_numeric_unit_keeps_an_exact_dependent_noun_tail() {
    let resolver = resolver();
    let unit = "1".len().."1년".len();
    let tail = "1년".len().."1년간".len();
    for text in ["1년간", "1년간의"] {
        let tail_decision = resolver.resolve_candidate(
            BoundedTokenContext::current(text),
            CandidateSpans {
                core: tail.clone(),
                anchor: tail.clone(),
                consumed: tail.start..text.len(),
                token: 0..text.len(),
            },
            &[nominal_pattern(DataFinePos::Nnb, "간")],
            128,
        );
        let unit_decision = resolver.resolve_candidate(
            BoundedTokenContext::current(text),
            CandidateSpans {
                core: unit.clone(),
                anchor: unit.clone(),
                consumed: unit.clone(),
                token: 0..text.len(),
            },
            &[component_pattern(DataFinePos::Nnb, "년")],
            128,
        );

        assert_eq!(
            tail_decision.outcome,
            ConstraintOutcome::Supported,
            "{text}"
        );
        assert_eq!(
            unit_decision.outcome,
            ConstraintOutcome::Supported,
            "{text}"
        );
    }
}

#[test]
fn ascii_numeric_unit_prefers_a_longer_complete_unit_over_a_tail_split() {
    let resolver = resolver_from_entries([
        atomic("시", "NNBC"),
        atomic("간", "NNB"),
        atomic("시간", "NNBC"),
    ]);
    let unit = "10".len().."10시간".len();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("10시간"),
        CandidateSpans {
            core: unit.clone(),
            anchor: unit.clone(),
            consumed: unit,
            token: 0.."10시간".len(),
        },
        &[component_pattern(DataFinePos::Nnb, "시간")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
}

#[test]
fn ascii_numeric_unit_rejects_an_ordinary_noun_tail() {
    let resolver = resolver();
    let core = "197명".len().."197명사".len();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("197명사"),
        CandidateSpans {
            core: core.clone(),
            anchor: core.clone(),
            consumed: core,
            token: 0.."197명사".len(),
        },
        &[component_pattern(DataFinePos::Nng, "사")],
        128,
    );

    assert_eq!(
        decision.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence)
    );
    assert!(!ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn numeric_unit_rule_rejects_nonnumeric_and_nonparticle_neighbors() {
    let resolver = resolver();

    for text in ["소년", "추천", "익명이", "197명사"] {
        assert!(
            numeric_unit_path(resolver.resource(), text).is_none(),
            "{text}"
        );
    }
}

#[test]
fn hangul_numeral_sequences_support_only_aligned_numerals() {
    let resolver = resolver();
    let cases = [
        ("수십만의", "수십".len().."수십만".len(), "만"),
        ("십일월에", "십".len().."십일".len(), "일"),
        ("백명", 0.."백".len(), "백"),
    ];

    for (text, core, query) in cases {
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(text),
            CandidateSpans {
                anchor: core.clone(),
                core: core.clone(),
                consumed: core,
                token: 0..text.len(),
            },
            &[component_pattern(DataFinePos::Nr, query)],
            128,
        );
        assert_eq!(decision.outcome, ConstraintOutcome::Supported, "{text}");
    }
}

#[test]
fn ascii_prefixed_numeral_sequences_require_a_dependent_unit() {
    let resolver = resolver();
    let cases = [
        ("5천톤의", "5".len().."5천".len(), "천"),
        ("6백미터", "6".len().."6백".len(), "백"),
    ];

    for (text, core, query) in cases {
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(text),
            CandidateSpans {
                anchor: core.clone(),
                core: core.clone(),
                consumed: core,
                token: 0..text.len(),
            },
            &[component_pattern(DataFinePos::Nr, query)],
            128,
        );
        assert_eq!(decision.outcome, ConstraintOutcome::Supported, "{text}");
    }

    for text in ["3천사", "197명사", "5천톤사"] {
        let graph = EdgeGraph::collect(resolver.resource(), text, 4_096).expect("bounded graph");
        let numeric_end = text.bytes().take_while(u8::is_ascii_digit).count();
        assert!(
            numeral_sequence_spans(text.len(), numeric_end, &graph, true).is_empty(),
            "{text}"
        );
    }
}

#[test]
fn hangul_numeral_sequences_reject_an_ordinary_noun_tail() {
    let resolver = resolver();
    for text in ["백명사전", "일월산맥길"] {
        let graph = EdgeGraph::collect(resolver.resource(), text, 4_096).expect("bounded graph");
        assert!(
            hangul_numeral_spans(text.len(), &graph).is_empty(),
            "{text}"
        );
    }
}

#[test]
fn competing_predicate_and_nominal_continuations_remain_available() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Vv, "들").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("들지"),
        spans(0.."들".len(), 0.."들지".len()),
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn same_host_competition_still_requires_the_program_to_consume_its_ending() {
    let resolver = resolver();
    let bare = QueryMorphPattern::new(DataFinePos::Vv, "걸").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let completed = resolver.resolve_candidate(
        BoundedTokenContext::current("걸을"),
        CandidateSpans {
            core: 0.."걸".len(),
            anchor: 0.."걸을".len(),
            consumed: 0.."걸을".len(),
            token: 0.."걸을".len(),
        },
        std::slice::from_ref(&bare),
        128,
    );
    let incomplete = resolver.resolve_candidate(
        BoundedTokenContext::current("걸을"),
        CandidateSpans {
            core: 0.."걸".len(),
            anchor: 0.."걸".len(),
            consumed: 0.."걸".len(),
            token: 0.."걸을".len(),
        },
        &[bare],
        128,
    );

    assert_eq!(completed.outcome, ConstraintOutcome::Supported);
    assert_eq!(incomplete.outcome, ConstraintOutcome::Contradicted);
}

#[test]
fn adnominal_frame_preserves_a_homographic_adverb_before_a_later_head() {
    let resolver = resolver_from_entries([
        expression("좋아하던", "VV+ETM", "좋아하/VV/*+던/ETM/*"),
        atomic("참", "NNB"),
        atomic("참", "MAG"),
        expression("예쁜", "VA+ETM", "예쁘/VA/*+ᆫ/ETM/*"),
    ]);
    let context = BoundedTokenContext {
        previous: Some("좋아하던"),
        current: "참",
        next: Some("예쁜"),
        next_separated_by_list_punctuation: false,
    };
    let adverb = resolver.resolve_candidate(
        context,
        spans(0.."참".len(), 0.."참".len()),
        &[whole_pattern(DataFinePos::Mag, "참")],
        128,
    );
    let noun = resolver.resolve_candidate(
        BoundedTokenContext {
            next: None,
            ..context
        },
        spans(0.."참".len(), 0.."참".len()),
        &[whole_pattern(DataFinePos::Nnb, "참")],
        128,
    );

    assert_eq!(noun.outcome, ConstraintOutcome::Supported);
    assert_eq!(adverb.outcome, ConstraintOutcome::Supported);
}

#[test]
fn adjacent_nominal_frames_preserve_competing_whole_analyses() {
    let resolver = resolver_from_entries([
        atomic("한", "MM"),
        atomic("박자", "NNG"),
        atomic("못을", "NNG+JKO"),
        atomic("주", "MM"),
        atomic("주", "VV"),
        atomic("지", "EC"),
        atomic("주지", "NNG"),
        atomic("스님이", "NNG+JKS"),
        atomic("말", "NNG"),
        atomic("말", "VX"),
        atomic("자", "JX"),
        atomic("자", "EF"),
        atomic("나서", "NNG"),
        expression("나서", "VV+EC", "나/VV/*+서/EC/*"),
        atomic("흥화문", "NNP"),
        atomic("단지", "MAG"),
        atomic("단지", "NNG"),
        expression("단지", "VV+EC", "단/VV/*+지/EC/*"),
        atomic("바람", "NNG"),
        atomic("놀자던", "VV+ETM"),
        atomic("젊은", "NNG"),
        expression("젊은", "VA+ETM", "젊/VA/*+은/ETM/*"),
        atomic("대원", "NNG"),
    ]);
    let noun = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: Some("한"),
            current: "박자",
            next: Some("늦게"),
            next_separated_by_list_punctuation: false,
        },
        spans(0.."박자".len(), 0.."박자".len()),
        &[whole_pattern(DataFinePos::Nng, "박자")],
        128,
    );
    let predicate_spans = CandidateSpans {
        core: 0.."박".len(),
        anchor: 0.."박자".len(),
        consumed: 0.."박자".len(),
        token: 0.."박자".len(),
    };
    let predicate = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: Some("한"),
            current: "박자",
            next: Some("늦게"),
            next_separated_by_list_punctuation: false,
        },
        predicate_spans.clone(),
        &[predicate_pattern(DataFinePos::Vv, "박")],
        128,
    );
    let predicate_after_object = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: Some("못을"),
            current: "박자",
            next: Some("바로"),
            next_separated_by_list_punctuation: false,
        },
        predicate_spans,
        &[predicate_pattern(DataFinePos::Vv, "박")],
        128,
    );
    let connective_spans = CandidateSpans {
        core: 0.."주".len(),
        anchor: 0.."주지".len(),
        consumed: 0.."주지".len(),
        token: 0.."주지".len(),
    };
    let abbot = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: None,
            current: "주지",
            next: Some("스님이"),
            next_separated_by_list_punctuation: false,
        },
        spans(0.."주지".len(), 0.."주지".len()),
        &[whole_pattern(DataFinePos::Nng, "주지")],
        128,
    );
    let connective_before_noun = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: None,
            current: "주지",
            next: Some("스님이"),
            next_separated_by_list_punctuation: false,
        },
        connective_spans.clone(),
        &[predicate_pattern(DataFinePos::Vv, "주")],
        128,
    );
    let connective_before_auxiliary = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: None,
            current: "주지",
            next: Some("말자"),
            next_separated_by_list_punctuation: false,
        },
        connective_spans,
        &[predicate_pattern(DataFinePos::Vv, "주")],
        128,
    );
    let other_connective_before_noun = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: None,
            current: "나서",
            next: Some("흥화문"),
            next_separated_by_list_punctuation: false,
        },
        CandidateSpans {
            core: 0.."나".len(),
            anchor: 0.."나서".len(),
            consumed: 0.."나서".len(),
            token: 0.."나서".len(),
        },
        &[predicate_pattern(DataFinePos::Vv, "나")],
        128,
    );
    let adverb_before_noun = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: None,
            current: "단지",
            next: Some("바람"),
            next_separated_by_list_punctuation: false,
        },
        spans(0.."단지".len(), 0.."단지".len()),
        &[whole_pattern(DataFinePos::Mag, "단지")],
        128,
    );
    let stacked_adnominal = resolver.resolve_candidate(
        BoundedTokenContext {
            previous: Some("놀자던"),
            current: "젊은",
            next: Some("대원"),
            next_separated_by_list_punctuation: false,
        },
        spans(0.."젊".len(), 0.."젊은".len()),
        &[predicate_pattern(DataFinePos::Va, "젊")],
        128,
    );

    assert_eq!(noun.outcome, ConstraintOutcome::Supported);
    assert_eq!(predicate.outcome, ConstraintOutcome::Supported);
    assert_eq!(predicate_after_object.outcome, ConstraintOutcome::Supported);
    assert_eq!(abbot.outcome, ConstraintOutcome::Supported);
    assert_eq!(connective_before_noun.outcome, ConstraintOutcome::Supported);
    assert_eq!(
        connective_before_auxiliary.outcome,
        ConstraintOutcome::Supported
    );
    assert_eq!(
        other_connective_before_noun.outcome,
        ConstraintOutcome::Supported
    );
    assert_eq!(adverb_before_noun.outcome, ConstraintOutcome::Supported);
    assert_eq!(stacked_adnominal.outcome, ConstraintOutcome::Supported);
}

#[test]
fn predicate_nominalization_aligns_with_whole_and_source_nominal_spans() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Vv, "걷").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: true,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let whole = resolver.resolve_candidate(
        BoundedTokenContext::current("걷기와"),
        CandidateSpans {
            core: 0.."걷".len(),
            anchor: 0.."걷기".len(),
            consumed: 0.."걷기와".len(),
            token: 0.."걷기와".len(),
        },
        std::slice::from_ref(&pattern),
        128,
    );
    let component = resolver.resolve_candidate(
        BoundedTokenContext::current("발걸음"),
        CandidateSpans {
            core: "발".len().."발걸".len(),
            anchor: "발".len().."발걸음".len(),
            consumed: "발".len().."발걸음".len(),
            token: 0.."발걸음".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(whole.outcome, ConstraintOutcome::Supported);
    assert_eq!(component.outcome, ConstraintOutcome::Supported);
}

#[test]
fn predicate_nominalization_keeps_same_syllable_stem_composition() {
    let resolver = resolver_from_entries([
        atomic("봄", "NNG"),
        atomic("으로써", "JKB"),
        atomic("봄으로써", "NNG+JKB"),
    ]);
    let pattern = QueryMorphPattern::new(DataFinePos::Vv, "보").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: true,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("봄으로써"),
        CandidateSpans {
            core: 0.."봄".len(),
            anchor: 0.."봄".len(),
            consumed: 0.."봄으로써".len(),
            token: 0.."봄으로써".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
}

#[test]
fn predicate_nominalization_does_not_relax_an_internal_left_boundary() {
    let resolver = resolver_from_entries([atomic("민감", "NNG"), atomic("감", "VV")]);
    let pattern = QueryMorphPattern::new(DataFinePos::Vv, "가").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: true,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let text = "민감";
    let core = "민".len()..text.len();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current(text),
        CandidateSpans {
            anchor: core.clone(),
            core: core.clone(),
            consumed: core,
            token: 0..text.len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(
        decision.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence)
    );
    assert!(!ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn predicate_ending_path_consumes_an_open_ended_ending_sequence() {
    let resolver = resolver();

    assert!(resolver.supports_predicate_ending_path(
        "걷더니",
        "걷".len(),
        crate::PredicatePos::Verb,
        128,
    ));
    assert!(!resolver.supports_predicate_ending_path(
        "걷사람",
        "걷".len(),
        crate::PredicatePos::Verb,
        128,
    ));
    assert!(resolver.has_whole_modifier("어떤가"));
    assert!(resolver.supports_predicate_ending_path(
        "어떤가",
        "어떤".len(),
        crate::PredicatePos::Adjective,
        128,
    ));
}

#[test]
fn aspirated_negative_host_requires_the_contracted_analysis_and_a_matching_stem() {
    use crate::{CoarsePos, ParticleVerifier};

    let resolver = resolver_from_entries([
        atomic("흔하", "VA"),
        atomic("원하", "VV"),
        atomic("여의ㅎ", "VA"),
        atomic("통하", "VV"),
        atomic("통치", "NNG"),
        expression("흔치", "VA+EC", "흔하/VA/*+지/EC/*"),
        expression("원치", "VV+EC", "원하/VV/*+지/EC/*"),
        expression("여의치", "VA+EC", "여의ㅎ/VA/*+지/EC/*"),
        expression("통치", "VV+EC", "통하/VV/*+지/EC/*"),
        expression("가까우리만치", "VA+EC", "가깝/VA/*+으리만치/EC/*"),
    ]);
    let particles = ParticleVerifier::new(Default::default());
    for (host, expected) in [
        ("흔치도", Some(CoarsePos::Adjective)),
        ("원치는", Some(CoarsePos::Verb)),
        ("여의치", Some(CoarsePos::Adjective)),
        ("통치도", None),
        ("흔치에서", None),
        ("가까우리만치", None),
    ] {
        assert_eq!(
            resolver.separate_negative_host_pos(host, &particles, 128),
            expected,
            "{host}",
        );
    }
}

#[test]
fn contracted_negative_host_uses_the_same_particle_model_as_the_open_form() {
    use crate::{ParticleChainModel, ParticleKind, ParticleVerifier};

    let resolver = resolver_from_entries([atomic("깊", "VA"), atomic("흔하", "VA")]);
    let standard = ParticleVerifier::new(ParticleChainModel::default());
    for (contracted, open, kind) in [
        ("깊진", "깊지는", ParticleKind::Topic),
        ("깊질", "깊지를", ParticleKind::Object),
        ("흔친", "흔치는", ParticleKind::Topic),
        ("흔칠", "흔치를", ParticleKind::Object),
    ] {
        let mut restricted = ParticleChainModel::default();
        restricted.allomorphs = restricted
            .allomorphs
            .iter()
            .filter(|form| form.kind != kind)
            .cloned()
            .collect();
        let restricted = ParticleVerifier::new(restricted);
        for host in [open, contracted] {
            assert!(
                resolver.has_negative_connective_host_with_particles(host, &standard),
                "{host}"
            );
            assert!(
                !resolver.has_negative_connective_host_with_particles(host, &restricted),
                "{host}"
            );
        }
    }
}

#[test]
fn a_nominal_component_can_complete_a_longer_assembled_host() {
    let resolver = resolver_from_entries([
        atomic("도시", "NNG"),
        atomic("철도", "NNG"),
        atomic("도시철도", "NNG"),
        expression("도시철도", "NNG", "도시/NNG/*+철도/NNG/*"),
        atomic("박물관", "NNG"),
        atomic("을", "JKO"),
    ]);
    let text = "도시철도박물관을";
    let core = "도시".len().."도시철도".len();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current(text),
        CandidateSpans {
            core: core.clone(),
            anchor: core.clone(),
            consumed: core,
            token: 0..text.len(),
        },
        &[component_pattern(DataFinePos::Nng, "철도")],
        128,
    );
    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
}

#[test]
fn structural_ending_paths_need_an_ending_after_prefinals() {
    use crate::PredicatePos::Verb;

    let resolver = resolver_from_entries([
        atomic("먹", "VV"),
        atomic("먹었", "VV+EP"),
        atomic("먹었겠다", "VV+EP+EP+EF"),
        atomic("었", "EP"),
        atomic("겠", "EP"),
        atomic("었겠", "EP+EP"),
        atomic("지만", "EC"),
        atomic("다", "EF"),
        atomic("네", "EP"),
        atomic("네", "EF"),
    ]);
    for (tail, complete) in [
        ("었", false),
        ("었겠", false),
        ("었겠다", true),
        ("었겠지만", true),
        ("네", true),
    ] {
        let text = format!("먹{tail}");
        assert_eq!(
            resolver.supports_ending_suffix_path(&text, "먹".len(), 128),
            complete,
            "{text}",
        );
        assert_eq!(
            resolver.supports_predicate_ending_path(&text, "먹".len(), Verb, 128),
            complete,
            "{text}",
        );
        assert!(!resolver.supports_predicate_ending_path(&text, "먹".len(), Verb, 0));
    }

    assert!(!resolver.supports_predicate_ending_path("먹었겠", "먹었".len(), Verb, 128));
    assert!(resolver.supports_predicate_ending_path("먹었겠다", "먹었".len(), Verb, 128));
    assert!(!resolver.has_exact_predicate_ending_path("먹었", Verb));
    assert!(resolver.has_exact_predicate_ending_path("먹었겠다", Verb));
}

#[test]
fn structural_ending_paths_do_not_join_independent_word_final_endings() {
    use crate::PredicatePos::Verb;

    let resolver = resolver_from_entries([
        atomic("가", "VV"),
        atomic("읽", "VV"),
        atomic("갔", "VV+EP"),
        atomic("갔", "VV+EF"),
        atomic("던", "ETM"),
        atomic("던", "EF"),
        atomic("던", "EC"),
        atomic("는", "ETM"),
        atomic("고", "EC"),
        atomic("도", "EC"),
        atomic("도", "JX"),
        atomic("다", "EF"),
        atomic("었", "EP"),
        atomic("더", "EP"),
        atomic("니", "EC"),
        atomic("다고", "EF+EC"),
        atomic("던고", "EF"),
    ]);
    for (stem, tail, supported) in [
        ("가", "는도", false),
        ("읽", "다도", false),
        ("읽", "고도", false),
        ("가", "던도", false),
        ("읽", "다고", true),
        ("읽", "던고", true),
        ("읽", "었더니", true),
        ("읽", "었다", true),
        ("갔", "다", true),
    ] {
        let text = format!("{stem}{tail}");
        assert_eq!(
            resolver.supports_predicate_ending_path(&text, stem.len(), Verb, 128),
            supported,
            "{text}"
        );
    }
    assert!(!resolver.supports_ending_suffix_path("가는도", "가".len(), 128));
    assert!(resolver.supports_predicate_ending_particle_path(
        "읽고도",
        "읽".len(),
        "읽고".len(),
        Verb,
        128
    ));
}

#[test]
fn derived_action_predicate_can_continue_through_attached_progressive() {
    let resolver = resolver_from_entries([
        atomic("일", "NNG"),
        atomic("연구", "NNG"),
        atomic("하", "XSV"),
        atomic("고", "EC"),
    ]);
    let verb = crate::PredicatePosSet::one(crate::PredicatePos::Verb);
    for (host, tail, supported) in [
        ("일", "하고있는", true),
        ("연구", "하고있었다", true),
        ("일", "하고있", false),
        ("일", "하며있는", false),
    ] {
        let text = format!("{host}{tail}");
        assert_eq!(
            resolver.has_conflicting_derived_ha_suffix(
                &text,
                host.len()..host.len() + "하".len(),
                verb,
            ),
            supported,
            "{text}",
        );
    }
}

#[test]
fn internal_doe_requires_attested_derivational_host_and_suffix() {
    let verb = crate::PredicatePosSet::one(PredicatePos::Verb);
    let resolver =
        resolver_from_entries([atomic("되", "XSV"), atomic("었", "EP"), atomic("고", "EC")]);
    let without_derivation =
        resolver_from_entries([atomic("되", "EC"), atomic("었", "EP"), atomic("고", "EC")]);
    for (host, attested) in [("시작", true), ("축적", true), ("방은작", false)] {
        for (tail, has_ending) in [
            ("었고그", true),
            ("고그", true),
            ("었그", false),
            ("", false),
        ] {
            let token = format!("{host}되{tail}");
            let stem = host.len() - "작".len()..host.len();
            let end = host.len() + "되".len();
            assert_eq!(
                resolver.connective_splits_doeda_suffix(&token, stem.clone(), end, verb),
                attested && has_ending,
                "{token}"
            );
            assert!(!without_derivation.connective_splits_doeda_suffix(&token, stem, end, verb));
        }
    }

    // A synthetic source declares a second predicate segmentation at the same range.
    let aligned = resolver_from_entries([
        atomic("되", "XSV"),
        atomic("고", "EC"),
        expression("재개발되", "VV+EC+VV+EC", "재/VV/*+개/EC/*+발/VV/*+되/EC/*"),
    ]);
    assert!(!aligned.connective_splits_doeda_suffix(
        "재개발되고그",
        "재개".len().."재개발".len(),
        "재개발되".len(),
        verb,
    ));
}

#[test]
fn predicate_ending_particle_path_requires_endings_before_particles() {
    let resolver = resolver();

    assert!(resolver.supports_predicate_ending_particle_path(
        "위해서는",
        "위해".len(),
        "위해서".len(),
        crate::PredicatePos::Verb,
        128,
    ));
    assert!(!resolver.supports_predicate_ending_particle_path(
        "위해서",
        "위해".len(),
        "위해서".len(),
        crate::PredicatePos::Verb,
        128,
    ));
    assert!(!resolver.supports_predicate_ending_particle_path(
        "위해서는더니",
        "위해".len(),
        "위해서".len(),
        crate::PredicatePos::Verb,
        128,
    ));
}

#[test]
fn ambiguous_incomplete_particle_suffix_uses_bounded_reachability() {
    let repetitions = 64;
    let mut entries = vec![atomic("가", "VV"), atomic("다", "EF")];
    let mut surface = String::new();
    for _ in 0..repetitions {
        surface.push('나');
        entries.push(atomic(&surface, "JX"));
    }
    let resolver = resolver_from_entries(entries);
    let text = format!("가다{}끝", "나".repeat(repetitions));

    assert!(!resolver.supports_predicate_ending_particle_path(
        &text,
        "가".len(),
        "가다".len(),
        crate::PredicatePos::Verb,
        4_096,
    ));
}

#[test]
fn adnominal_dependent_noun_particle_path_requires_each_typed_segment() {
    let resolver = resolver();

    assert!(resolver.supports_adnominal_dependent_noun_particle_path(
        "온지를",
        "온".len(),
        "온".len(),
        crate::PredicatePos::Verb,
        128,
    ));
    assert!(!resolver.supports_adnominal_dependent_noun_particle_path(
        "온지",
        "온".len(),
        "온".len(),
        crate::PredicatePos::Verb,
        128,
    ));
    assert!(!resolver.supports_adnominal_dependent_noun_particle_path(
        "온를",
        "온".len(),
        "온".len(),
        crate::PredicatePos::Verb,
        128,
    ));
}

#[test]
fn auxiliary_sequence_requires_an_auxiliary_predicate() {
    let resolver = resolver();

    assert!(resolver.supports_auxiliary_sequence("놓을", 128));
    assert!(!resolver.supports_auxiliary_sequence("능하게", 128));
}

#[test]
fn auxiliary_splits_require_an_ending_to_complete_the_path() {
    let resolver = resolver_from_entries([
        atomic("보", "VX"),
        atomic("보기", "VX+ETN"),
        atomic("봤", "VX+EP"),
        atomic("봤다", "VX+EP+EF"),
        atomic("지", "VX"),
        atomic("지고", "VX+EC"),
    ]);

    for (text, boundaries) in [
        ("보", vec![]),
        ("봤", vec![]),
        ("지", vec![]),
        ("보기", vec!["보".len(), "보기".len()]),
        ("봤다", vec!["봤다".len()]),
        ("지고", vec!["지".len(), "지고".len()]),
    ] {
        assert_eq!(resolver.auxiliary_splits(text), boundaries, "{text}");
    }
}

#[test]
fn vowel_auxiliary_frame_checks_host_pos_and_complete_inflection() {
    use crate::PredicatePos::{Adjective, Verb};

    let resolver = resolver();
    for text in [
        "준다고",
        "줬더라",
        "버렸고",
        "버리세요",
        "내기",
        "냈다",
        "치우고",
    ] {
        assert!(
            resolver.has_vowel_auxiliary_inflection(text, Verb),
            "{text}"
        );
        assert!(
            !resolver.has_vowel_auxiliary_inflection(text, Adjective),
            "{text}"
        );
    }
    assert!(resolver.has_vowel_auxiliary_inflection("죽겠어", Adjective));
    assert!(!resolver.has_vowel_auxiliary_inflection("죽겠어", Verb));
    for text in ["싶다", "않고", "냈", "버렸", "버렸나무"] {
        assert!(
            !resolver.has_vowel_auxiliary_inflection(text, Verb),
            "{text}"
        );
    }
}

#[test]
fn attached_resultative_requires_a_complete_inflection() {
    use crate::PredicatePos::{Adjective, Verb};

    let resolver = resolver();
    assert!(resolver.has_attached_resultative_inflection("졌지만", Adjective));
    assert!(resolver.has_attached_resultative_inflection("지겠습니다", Verb));
    assert!(!resolver.has_attached_resultative_inflection("졌", Verb));
    assert!(!resolver.has_attached_resultative_inflection("지내다", Adjective));
}

#[test]
fn attached_request_checks_ending_alignment_and_preserves_other_analyses() {
    let resolver = resolver_from_entries([
        atomic("먹", "VV"),
        atomic("어", "EC"),
        atomic("고", "EC"),
        expression("보게", "VV+EC", "보/VV/*+게/EC/*"),
        atomic("그려", "VV+EC"),
        // Synthetic source alignment exercises the competing compound path.
        expression("먹고달", "VV+EC+VV", "먹/VV/*+고/EC/*+달/VV/*"),
    ]);
    for (text, host, expected) in [
        ("먹어달라", "먹어", Some(true)),
        ("그려달라", "그려", Some(true)),
        ("보게달라", "보게", Some(false)),
        ("먹고달라", "먹고", None),
        ("덧달라", "덧", None),
    ] {
        let core = host.len()..host.len() + "달".len();
        assert_eq!(
            resolver.request_auxiliary_host(text, core),
            expected,
            "{text}"
        );
    }
}

#[test]
fn an_inflected_predicate_without_a_join_does_not_support_an_internal_predicate() {
    let resolver = resolver_from_entries([
        expression("닫았다", "VV+EP+EF", "닫/VV/*+았/EP/*+다/EF/*"),
        atomic("정리", "NNG"),
        expression("했으며", "XSV+EP+EC", "하/XSV/*+았/EP/*+으며/EC/*"),
        expression("닫는", "VV+ETM", "닫/VV/*+는/ETM/*"),
        atomic("달렸", "VV"),
        atomic("달렸", "VX"),
        atomic("다", "EF"),
    ]);
    for prefix in ["닫았다", "정리했으며", "닫는"] {
        let text = format!("{prefix}달렸다");
        let core = prefix.len()..prefix.len() + "달렸".len();
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(&text),
            spans(core, prefix.len()..text.len()),
            &[
                predicate_pattern(DataFinePos::Vv, "달리"),
                predicate_pattern(DataFinePos::Vx, "달리"),
            ],
            128,
        );
        assert_eq!(
            decision.outcome,
            ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence),
            "{text}",
        );
    }
    let independent = resolver.resolve_candidate(
        BoundedTokenContext::current("달렸다"),
        spans(0.."달렸".len(), 0.."달렸다".len()),
        &[predicate_pattern(DataFinePos::Vv, "달리")],
        128,
    );
    assert_eq!(independent.outcome, ConstraintOutcome::Supported);
}

#[test]
fn a_separate_ending_after_a_predicate_also_requires_join_evidence() {
    let resolver = resolver_from_entries([
        atomic("찾", "VV"),
        atomic("았", "EP"),
        atomic("다", "EF"),
        atomic("는", "ETM"),
        atomic("달렸", "VV"),
        atomic("달렸", "VX"),
    ]);
    for prefix in ["찾았다", "찾는"] {
        let text = format!("{prefix}달렸다");
        let core = prefix.len()..prefix.len() + "달렸".len();
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(&text),
            spans(core, prefix.len()..text.len()),
            &[
                predicate_pattern(DataFinePos::Vv, "달리"),
                predicate_pattern(DataFinePos::Vx, "달리"),
            ],
            128,
        );
        assert_eq!(
            decision.outcome,
            ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence),
            "{text}",
        );
    }
}

#[test]
fn homographic_connective_tags_do_not_create_attached_predicate_paths() {
    let resolver = resolver_from_entries([
        atomic("찾", "VV"),
        atomic("았", "EP"),
        atomic("았", "EF"),
        atomic("았", "EC"),
        atomic("다", "EF"),
        atomic("다", "EC"),
        atomic("는", "ETM"),
        atomic("는", "EC"),
        atomic("달렸", "VV"),
    ]);
    for prefix in ["찾았", "찾았다", "찾는"] {
        let text = format!("{prefix}달렸다");
        let core = prefix.len()..prefix.len() + "달렸".len();
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(&text),
            spans(core, prefix.len()..text.len()),
            &[predicate_pattern(DataFinePos::Vv, "달리")],
            128,
        );
        assert_eq!(
            decision.outcome,
            ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence),
            "{text}",
        );
    }
}

#[test]
fn the_ending_of_a_prefinal_path_does_not_supply_an_independent_stem() {
    let resolver = resolver_from_entries([
        expression("끝냈", "VV+EP", "끝내/VV/*+었/EP/*"),
        atomic("찾", "VV"),
        atomic("았", "EP"),
        atomic("다는", "ETM"),
        atomic("다", "VV"),
        atomic("는", "ETM"),
    ]);
    let pattern = predicate_pattern(DataFinePos::Vv, "달");
    for prefix in ["끝냈", "찾았"] {
        let text = format!("{prefix}다는");
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(&text),
            spans(
                prefix.len()..prefix.len() + "다".len(),
                prefix.len()..text.len(),
            ),
            std::slice::from_ref(&pattern),
            128,
        );
        assert_eq!(
            decision.outcome,
            ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence),
            "{text}",
        );
    }
    let independent = resolver.resolve_candidate(
        BoundedTokenContext::current("다는"),
        spans(0.."다".len(), 0.."다는".len()),
        &[pattern],
        128,
    );
    assert_eq!(independent.outcome, ConstraintOutcome::Supported);
}

#[test]
fn attached_auxiliary_requires_a_predicate_connective_path() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Vx, "지").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let supported = resolver.resolve_candidate(
        BoundedTokenContext::current("길어진"),
        CandidateSpans {
            core: "길어".len().."길어진".len(),
            anchor: "길어".len().."길어진".len(),
            consumed: "길어".len().."길어진".len(),
            token: 0.."길어진".len(),
        },
        std::slice::from_ref(&pattern),
        128,
    );
    let rejected = resolver.resolve_candidate(
        BoundedTokenContext::current("사진"),
        CandidateSpans {
            core: "사".len().."사진".len(),
            anchor: "사".len().."사진".len(),
            consumed: "사".len().."사진".len(),
            token: 0.."사진".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(supported.outcome, ConstraintOutcome::Supported);
    assert_eq!(rejected.outcome, ConstraintOutcome::Contradicted);
}

#[test]
fn attached_auxiliary_accepts_a_contracted_whole_source_analysis() {
    let resolver = resolver_from_entries([
        expression("빨라져", "VA+EC+VX+EC", "빠르/VA/*+아/EC/*+지/VX/*+어/EC/*"),
        expression(
            "알려진",
            "VV+EC+VX+ETM",
            "알리/VV/*+어/EC/*+지/VX/*+ㄴ/ETM/*",
        ),
        expression(
            "뚜렷해졌다",
            "XR+XSA+EC+VX+EP+EF",
            "뚜렷/XR/*+하/XSA/*+어/EC/*+지/VX/*+었/EP/*+다/EF/*",
        ),
        atomic("비춰", "VV+EC"),
        atomic("볼", "VX+ETM"),
        atomic("사진", "NNG"),
    ]);
    let pattern = QueryMorphPattern::new(DataFinePos::Vx, "지").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    for (token, core_start) in [
        ("빨라져", "빨라".len()),
        ("알려진", "알려".len()),
        ("뚜렷해졌다", "뚜렷해".len()),
    ] {
        let supported = resolver.resolve_candidate(
            BoundedTokenContext::current(token),
            CandidateSpans {
                core: core_start..token.len(),
                anchor: core_start..token.len(),
                consumed: core_start..token.len(),
                token: 0..token.len(),
            },
            std::slice::from_ref(&pattern),
            128,
        );
        assert_eq!(supported.outcome, ConstraintOutcome::Supported, "{token}");
    }
    let rejected = resolver.resolve_candidate(
        BoundedTokenContext::current("사진"),
        CandidateSpans {
            core: "사".len().."사진".len(),
            anchor: "사".len().."사진".len(),
            consumed: "사".len().."사진".len(),
            token: 0.."사진".len(),
        },
        &[pattern],
        128,
    );
    let unrelated = QueryMorphPattern::new(DataFinePos::Vx, "빠지").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let unrelated = resolver.resolve_candidate(
        BoundedTokenContext::current("빨라져"),
        CandidateSpans {
            core: "빨".len().."빨라져".len(),
            anchor: "빨".len().."빨라져".len(),
            consumed: "빨".len().."빨라져".len(),
            token: 0.."빨라져".len(),
        },
        &[unrelated],
        128,
    );
    let aligned_auxiliary = QueryMorphPattern::new(DataFinePos::Vx, "보").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let aligned_auxiliary = resolver.resolve_candidate(
        BoundedTokenContext::current("비춰볼"),
        CandidateSpans {
            core: "비춰".len().."비춰볼".len(),
            anchor: "비춰".len().."비춰볼".len(),
            consumed: "비춰".len().."비춰볼".len(),
            token: 0.."비춰볼".len(),
        },
        &[aligned_auxiliary],
        128,
    );

    assert_eq!(
        rejected.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence)
    );
    assert!(!ProductPolicy::RecallFirst.accepts(&rejected));
    assert_eq!(
        unrelated.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence)
    );
    assert_eq!(aligned_auxiliary.outcome, ConstraintOutcome::Supported);
}

#[test]
fn attached_auxiliary_path_composes_a_split_derivational_source_analysis() {
    const ROOT: &[StructuralPos] = &[StructuralPos::XR];
    const AUXILIARY: &[StructuralPos] = &[
        StructuralPos::XSA,
        StructuralPos::EC,
        StructuralPos::VX,
        StructuralPos::EP,
    ];
    const AUXILIARY_WITHOUT_CONNECTIVE: &[StructuralPos] =
        &[StructuralPos::XSA, StructuralPos::VX, StructuralPos::EP];
    const ENDING: &[StructuralPos] = &[StructuralPos::EF];
    let root_end = "뚜렷".len();
    let auxiliary_end = "뚜렷해졌".len();
    let token_end = "뚜렷해졌다".len();
    let edges = vec![
        (0..root_end, ROOT),
        (root_end..auxiliary_end, AUXILIARY),
        (auxiliary_end..token_end, ENDING),
    ];
    let graph = EdgeGraph::from_test_edges(token_end, edges);
    assert!(has_complete_attached_auxiliary_path(token_end, &graph));

    let without_connective = vec![
        (0..root_end, ROOT),
        (root_end..auxiliary_end, AUXILIARY_WITHOUT_CONNECTIVE),
        (auxiliary_end..token_end, ENDING),
    ];
    let without_connective = EdgeGraph::from_test_edges(token_end, without_connective);
    assert!(!has_complete_attached_auxiliary_path(
        token_end,
        &without_connective,
    ));
}

#[test]
fn a_different_whole_predicate_blocks_a_prefix_fallback() {
    let resolver = resolver();

    assert!(resolver.whole_predicate_conflicts("걸려", "걸".len(), crate::PredicatePos::Verb,));
    assert!(!resolver.whole_predicate_conflicts("걷더니", "걷".len(), crate::PredicatePos::Verb,));
    assert!(resolver.whole_predicate_conflicts_at(
        "미친다",
        "미".len().."미친".len(),
        crate::PredicatePos::Verb,
    ));
}

#[test]
fn predicate_ending_does_not_become_a_terminal_nominal_component() {
    let resolver = resolver();
    let start = "입니".len();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("입니다"),
        CandidateSpans {
            core: start.."입니다".len(),
            anchor: start.."입니다".len(),
            consumed: start.."입니다".len(),
            token: 0.."입니다".len(),
        },
        &[component_pattern(DataFinePos::Nng, "다")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);
}

#[test]
fn source_nominal_component_needs_a_path_to_its_host() {
    let resolver = resolver_from_entries([
        atomic("읽었는", "VV+EP+ETM"),
        atomic("들었는", "VV+EP+ETM"),
        atomic("기록", "NNG"),
        atomic("읽었는지요", "VV+EP+EF"),
        atomic("들었는지요", "VV+EP+EF"),
        expression("지요", "NNG", "지/NNG/*+요/NNG/*"),
    ]);
    for (prefix, expected) in [
        ("읽었는", false),
        ("들었는", false),
        ("기록", true),
        ("", true),
    ] {
        let text = format!("{prefix}지요");
        let core = prefix.len()..prefix.len() + "지".len();
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(&text),
            CandidateSpans {
                core: core.clone(),
                anchor: core.clone(),
                consumed: core,
                token: 0..text.len(),
            },
            &[component_pattern(DataFinePos::Nng, "지")],
            128,
        );
        assert_eq!(
            ProductPolicy::RecallFirst.accepts(&decision),
            expected,
            "{text}"
        );
    }
}

#[test]
fn aligned_noun_after_an_adnominal_form_keeps_its_particle_span() {
    let resolver = resolver_from_entries([
        atomic("꺼진", "VV+ETM"),
        atomic("개선", "NNG"),
        atomic("된", "XSV+ETM"),
        expression("신호등", "NNG", "신호/NNG/*+등/NNG/*"),
        atomic("과", "JC"),
    ]);
    for prefix in ["꺼진", "개선된"] {
        let text = format!("{prefix}신호등과");
        let start = prefix.len() + "신호".len();
        let core = start..start + "등".len();
        let decision = resolver.resolve_candidate(
            BoundedTokenContext::current(&text),
            CandidateSpans {
                core: core.clone(),
                anchor: core,
                consumed: start..text.len(),
                token: 0..text.len(),
            },
            &[component_pattern(DataFinePos::Nng, "등")],
            128,
        );
        assert!(ProductPolicy::RecallFirst.accepts(&decision), "{text}");
    }
}

#[test]
fn glued_dependent_noun_after_an_adnominal_ending_remains_supported() {
    let resolver = resolver();
    let start = "공부한".len();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("공부한지"),
        CandidateSpans {
            core: start.."공부한지".len(),
            anchor: start.."공부한지".len(),
            consumed: start.."공부한지".len(),
            token: 0.."공부한지".len(),
        },
        &[component_pattern(DataFinePos::Nnb, "지")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
}

#[test]
fn whole_token_predicate_program_does_not_require_a_dictionary_surface() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Va, "정의롭").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("정의롭지"),
        spans(0.."정의롭".len(), 0.."정의롭지".len()),
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Supported);
    assert!(ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn runtime_surface_with_another_pos_does_not_support_the_query_pattern() {
    let resolver = resolver();
    let pattern = QueryMorphPattern::new(DataFinePos::Vv, "가").with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    );
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("가계"),
        CandidateSpans {
            core: 0.."가".len(),
            anchor: 0.."가".len(),
            consumed: 0.."가".len(),
            token: 0.."가계".len(),
        },
        &[pattern],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);
    assert!(!ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn different_nominal_and_predicate_hosts_do_not_force_ambiguity() {
    let resolver = resolver();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("때문에"),
        CandidateSpans {
            core: 0.."때".len(),
            anchor: 0.."때".len(),
            consumed: 0.."때".len(),
            token: 0.."때문에".len(),
        },
        &[component_pattern(DataFinePos::Nng, "때")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);
    assert!(!ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn exact_modifier_inside_an_unknown_token_is_not_a_component() {
    let resolver = resolver();
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("유면한"),
        CandidateSpans {
            core: "유면".len().."유면한".len(),
            anchor: "유면".len().."유면한".len(),
            consumed: "유면".len().."유면한".len(),
            token: 0.."유면한".len(),
        },
        &[whole_pattern(DataFinePos::Mm, "한")],
        128,
    );

    assert_eq!(
        decision.outcome,
        ConstraintOutcome::Unavailable(ConstraintUnavailable::NoPatternEvidence)
    );
    assert!(!ProductPolicy::RecallFirst.accepts(&decision));
}

#[test]
fn modifier_component_inside_a_derived_nominal_predicate_is_rejected() {
    let resolver = resolver_from_entries([
        atomic("전", "MM"),
        atomic("망", "NNG"),
        atomic("전망", "NNG"),
        atomic("해야", "XSV+EC"),
        expression(
            "전망해야",
            "MM+NNG+XSV+EC",
            "전/MM/*+망/NNG/*+해야/XSV+EC/*",
        ),
    ]);
    let decision = resolver.resolve_candidate(
        BoundedTokenContext::current("전망해야"),
        CandidateSpans {
            core: 0.."전".len(),
            anchor: 0.."전".len(),
            consumed: 0.."전".len(),
            token: 0.."전망해야".len(),
        },
        &[component_pattern(DataFinePos::Mm, "전")],
        128,
    );

    assert_eq!(decision.outcome, ConstraintOutcome::Contradicted);
    assert!(!ProductPolicy::RecallFirst.accepts(&decision));
}

fn resolver() -> ConstraintResolver {
    let entries = [
        atomic("매", "NNG"),
        atomic("매일", "MAG"),
        atomic("매일", "NNG"),
        atomic("너", "NNG"),
        atomic("무", "JX"),
        atomic("너무", "MAG"),
        atomic("을", "JKO"),
        atomic("학교", "NNG"),
        atomic("동안", "NNG"),
        atomic("동안", "MAG"),
        atomic("이", "VCP"),
        atomic("었습니다", "EP+EF"),
        atomic("끝", "NNG"),
        atomic("인", "VCP"),
        atomic("인", "JKS"),
        atomic("가", "JKS"),
        atomic("인가", "VCP+EF"),
        atomic("곳", "NNB"),
        atomic("공학", "NNG"),
        atomic("결과", "NNG"),
        atomic("왕친", "NNP"),
        atomic("고체", "NNG"),
        atomic("이긴", "VCP+ETN+JX"),
        atomic("것", "NNB"),
        atomic("이었다", "VCP+EP+EF"),
        atomic("바튼", "NNP"),
        atomic("반도", "NNG"),
        atomic("는", "VCP+ETM"),
        atomic("홍", "NNP"),
        atomic("맛", "NNG"),
        atomic("있다", "VA+EF"),
        atomic("입", "VCP"),
        atomic("니다", "EF"),
        atomic("에", "NNG"),
        atomic("에서", "JKB"),
        atomic("서", "JKB"),
        atomic("둥그스름", "NNG"),
        atomic("하", "NNG"),
        atomic("게", "JKB"),
        atomic("요코", "NNP"),
        atomic("씨", "NNB"),
        atomic("요코씨", "NNP"),
        atomic("년", "NNBC"),
        atomic("간", "NNB"),
        atomic("수십", "NR"),
        atomic("십", "NR"),
        atomic("일", "NR"),
        atomic("월", "NNBC"),
        atomic("백", "NR"),
        atomic("만", "NR"),
        atomic("천", "NR"),
        atomic("명", "NNBC"),
        atomic("톤", "NNBC"),
        atomic("미터", "NNBC"),
        atomic("의", "JKG"),
        atomic("조", "NNG"),
        atomic("족", "NNG"),
        atomic("산", "NNG"),
        atomic("맥", "NNG"),
        atomic("길", "NNG"),
        atomic("전", "NNG"),
        atomic("사", "NNG"),
        atomic("소", "NNG"),
        atomic("이", "JKS"),
        atomic("날", "NNG"),
        atomic("날씨", "NNG"),
        atomic("자본주", "NNG"),
        expression("자본주의", "NNG", "자본/NNG/*+주의/NNG/*"),
        atomic("는", "JX"),
        atomic("을", "ETM"),
        atomic("보고", "VV+EC"),
        atomic("아니라", "VCN+EC"),
        atomic("수도", "NNB+JX"),
        expression("일", "VCP+ETM", "이/VCP/*+ᆯ/ETM/*"),
        expression("걸었고", "VV+EP+EC", "걸/VV/*+었/EP/*+고/EC/*"),
        expression("곱아", "VA+EC", "곱/VA/*+아/EC/*"),
        atomic("다", "EF"),
        atomic("들", "VV"),
        atomic("들", "NNB"),
        atomic("지", "EC"),
        atomic("지", "JX"),
        atomic("정의", "NNG"),
        atomic("롭지", "NNG"),
        atomic("가", "NNG"),
        atomic("계", "NNG"),
        atomic("가계", "NNB"),
        atomic("때", "NNG"),
        atomic("때", "VV"),
        atomic("때문", "NNB"),
        atomic("문에", "EC"),
        atomic("에", "JKB"),
        atomic("유", "NNG"),
        atomic("면", "NNG"),
        atomic("유면", "NNG"),
        atomic("면한", "NNG"),
        atomic("한", "MM"),
        atomic("걸", "VV"),
        atomic("걸", "NNB"),
        expression("하는", "VV+ETM", "하/VV/*+는/ETM/*"),
        atomic("걷", "VV"),
        atomic("더니", "EC"),
        atomic("위해", "VV+EC"),
        atomic("서", "EC"),
        atomic("사람", "NNG"),
        atomic("걸", "VV"),
        expression("걸려", "VV+EC", "걸리/VV/*+어/EC/*"),
        expression("미친다", "VV+EF", "미치/VV/*+ᆫ다/EF/*"),
        atomic("온", "MM"),
        expression("온", "VV+ETM", "오/VV/*+ᆫ/ETM/*"),
        atomic("어떤", "VA"),
        atomic("어떤가", "MM+EC"),
        atomic("가", "EC"),
        atomic("를", "JKO"),
        atomic("입니", "VCP+EF"),
        expression("입니다", "VCP+EF", "이/VCP/*+ᆸ니다/EF/*"),
        atomic("다", "NNG"),
        atomic("공부한", "NNG+XSV+ETM"),
        atomic("지", "NNB"),
        atomic("걷기", "NNG"),
        atomic("와", "JC"),
        expression("발걸음", "NNG", "발/NNG/*+걸음/NNG/*"),
        atomic("선거", "NNG"),
        atomic("운동", "NNG"),
        atomic("놓", "VX"),
        atomic("을", "ETM"),
        atomic("능하", "VA"),
        atomic("게", "EC"),
        atomic("길", "VA"),
        atomic("어", "EC"),
        atomic("어", "MAG"),
        atomic("진", "VX+ETM"),
        atomic("길어진", "VV+ETM"),
        atomic("사", "NNG"),
        atomic("사진", "NNG"),
    ];
    resolver_from_entries(entries)
}

#[test]
fn annotated_nominal_requires_explicit_alignment_to_exclude_a_component() {
    // Conflicting and incomplete records exercise the proof boundary for one surface.
    let root = expression(
        "건수(乾水)",
        "NNG",
        "건/XR/*+수/XR/*+(/SSO/*+乾水/SH/*+)/SSC/*",
    );
    let nominal = expression(
        "건수(乾水)",
        "NNG",
        "건/NNB/*+수/NNG/*+(/SSO/*+乾水/SH/*+)/SSC/*",
    );
    let counter = expression(
        "건수(乾水)",
        "NNG",
        "건/NNBC/*+수/NNG/*+(/SSO/*+乾水/SH/*+)/SSC/*",
    );
    let incomplete = atomic("건수(乾水)", "NNG");
    for (entries, excludes) in [
        (vec![root.clone()], true),
        (vec![incomplete.clone()], false),
        (vec![root.clone(), incomplete], false),
        (vec![root.clone(), nominal], false),
        (vec![root, counter], false),
    ] {
        let resolver = resolver_from_entries(entries);
        assert_eq!(
            resolver.has_annotated_nominal_without_component(0..3, "건수", "乾水"),
            excludes,
        );
        assert!(!resolver.has_annotated_nominal_without_component(0..3, "건수", "件數"));
        assert!(!resolver.has_annotated_nominal_without_component(0..6, "건수", "乾水"));
    }
}

fn resolver_from_entries(
    entries: impl IntoIterator<Item = MecabSourceMorphologyEntry>,
) -> ConstraintResolver {
    let entries = entries.into_iter().collect::<Vec<_>>();
    let bytes = encode_component_resource([9; 32], &entries).expect("valid resource");
    let resource =
        decode_component_resource("fixture", bytes, &[9; 32]).expect("decodable resource");
    ConstraintResolver::new(Arc::new(resource))
}

fn atomic(surface: &str, pos: &str) -> MecabSourceMorphologyEntry {
    expression(surface, pos, "*")
}

fn expression(surface: &str, pos: &str, expression: &str) -> MecabSourceMorphologyEntry {
    MecabSourceMorphologyEntry {
        surface: surface.to_owned(),
        pos: pos.to_owned(),
        left_id: 0,
        right_id: 0,
        word_cost: 0,
        analysis_type: "*".to_owned(),
        start_pos: pos.split('+').next().unwrap_or(pos).to_owned(),
        end_pos: pos.split('+').next_back().unwrap_or(pos).to_owned(),
        expression: expression.to_owned(),
    }
}

fn whole_pattern(pos: DataFinePos, lexical_form: &str) -> QueryMorphPattern {
    QueryMorphPattern::new(pos, lexical_form)
}

fn component_pattern(pos: DataFinePos, lexical_form: &str) -> QueryMorphPattern {
    QueryMorphPattern::new(pos, lexical_form).with_candidate_contract(
        CandidateTokenRelation::Whole,
        MorphContinuation::Exact,
        ComponentCapability::SourceAndRuntime,
    )
}

fn predicate_pattern(pos: DataFinePos, lexical_form: &str) -> QueryMorphPattern {
    QueryMorphPattern::new(pos, lexical_form).with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::Predicate {
            state: crate::ContinuationState::Terminal,
            nominal_particles: false,
        },
        ComponentCapability::SourceAndRuntime,
    )
}

fn nominal_pattern(pos: DataFinePos, lexical_form: &str) -> QueryMorphPattern {
    QueryMorphPattern::new(pos, lexical_form).with_candidate_contract(
        CandidateTokenRelation::PrefixWithContinuation,
        MorphContinuation::NominalParticles,
        ComponentCapability::SourceAndRuntime,
    )
}

fn spans(core: Range<usize>, consumed: Range<usize>) -> CandidateSpans {
    let token_end = consumed.end;
    CandidateSpans {
        anchor: core.clone(),
        core,
        consumed,
        token: 0..token_end,
    }
}
