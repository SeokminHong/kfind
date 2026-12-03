use crate::hangul::{JUNG_I, JUNG_YEO, decompose_syllable, replace_last_vowel};
use crate::structure::graph::EdgeGraph;
use crate::structure::lexical::{
    complete_connective_path, complete_dependent_noun_particle_suffix, complete_ha_predicate_path,
    complete_inflected_ending, complete_nominal_host, complete_nominal_particle_host,
    complete_nominal_particle_host_with, complete_suffix, derived_inflected_path,
    ends_in_vowel_connective_surface, exact_analysis_starts_with_pos, has_complete_object_phrase,
    has_exact_fine_pos, has_exact_sequence, has_grammatical_particle_chain,
    is_unfusible_connective_syllable, numeric_unit_path, numeric_unit_path_at,
    predicate_inflected_path, predicate_pos_matches, structural_predicate_pos_matches,
};
use crate::structure::paths::predicate::{
    compound_predicate_components, compound_predicate_pos, has_complete_attached_auxiliary_path,
    is_attached_auxiliary_whole_path, supports_compound_predicate_component,
};
use crate::structure::paths::{CommonPathFacts, forward_positions};
use crate::structure::roman_numeral::{is_roman_digit, is_roman_numeral};
use crate::structure::{ConstraintResolver, ConstraintUnavailable};
use crate::{
    LexicalAlternation, PredicatePos, PredicatePosSet, verify_copula_surface_after_nominal,
};
use kfind_data::{ComponentPos as StructuralPos, DataFinePos};
use std::ops::Range;

const PRODUCTIVE_NOMINAL_HEADS: &[&str] =
    include!("../../../../data/rules/nikl-productive-nominal-heads.rs");
const BOUND_NOMINAL_PREFIX_USAGES: &[(&str, &[&str])] =
    include!("../../../../data/rules/nikl-bound-nominal-prefix-usages.rs");
const STDICT_BOUND_DAE_PREFIX_USAGES: &[&str] =
    include!("../../../../data/rules/stdict-bound-dae-prefix-usages.rs");
static PREFIX_HA_DERIVATION_HOSTS: &[&str] =
    include!("../../../../data/rules/nikl-prefix-ha-derivation-hosts.rs");
static DOEDA_HOSTS: &[&str] = include!("../../../../data/rules/nikl-doeda-hosts.rs");
const NOMINAL_PREDICATE_COMPONENTS: &[(&str, &str, PredicatePos)] =
    include!("../../../../data/rules/nikl-nominal-predicate-components.rs");

include!("../../../../data/rules/krdict-nominal-frames.rs");
include!("../../../../data/rules/krdict-auxiliary-frames.rs");
include!("../../../../data/rules/si-unit-names.rs");

const NEGATIVE_CONNECTIVE_ENDINGS: [char; 2] = ['지', '치'];

fn contracted_negative_connective(ending: char) -> Option<(char, &'static str)> {
    match ending {
        '진' => Some(('지', "는")),
        '질' => Some(('지', "를")),
        '친' => Some(('치', "는")),
        '칠' => Some(('치', "를")),
        _ => None,
    }
}

#[must_use]
pub fn requires_negative_connective(lemma: &str, pos: PredicatePos) -> bool {
    NEGATIVE_AUXILIARIES.contains(&(lemma, pos))
}

/// Whether this auxiliary also accepts a preceding predicate in `-다(가)`.
#[must_use]
pub fn allows_daga_auxiliary_host(lemma: &str, pos: PredicatePos) -> bool {
    DAGA_AUXILIARIES.contains(&(lemma, pos))
}

/// Whether this auxiliary also accepts a preceding predicate in `-고(야)`.
#[must_use]
pub fn allows_go_auxiliary_host(lemma: &str, pos: PredicatePos) -> bool {
    GO_AUXILIARIES.contains(&(lemma, pos))
}

#[must_use]
pub fn requires_matching_negative_host_class(lemma: &str, pos: PredicatePos) -> bool {
    NEGATIVE_SAME_CLASS_HOSTS.contains(&lemma) && requires_negative_connective(lemma, pos)
}

/// An overt negative connective can carry a following particle or a contracted coda.
#[must_use]
pub fn is_negative_connective_marker(character: char) -> bool {
    NEGATIVE_CONNECTIVE_ENDINGS.contains(&character)
        || contracted_negative_connective(character).is_some()
}

/// Tests whether a token could end in a negative connective and optional particles.
/// The stem need not be in the dictionary.
#[must_use]
pub fn has_possible_negative_connective_tail(
    token: &str,
    particles: &crate::ParticleVerifier,
) -> bool {
    token.char_indices().skip(1).any(|(start, ending)| {
        let (host, tail) = token.split_at(start + ending.len_utf8());
        if NEGATIVE_CONNECTIVE_ENDINGS.contains(&ending) {
            accepts_negative_connective_particles(particles, host, tail)
        } else {
            contracted_negative_connective(ending).is_some()
                && (tail.is_empty() || particles.verify_auxiliary_exact(host, tail).is_some())
        }
    })
}

struct AuxiliaryInflections {
    future: Vec<crate::SurfaceBranchSpec>,
    present_or_past: Vec<crate::SurfaceBranchSpec>,
    interrogative: Vec<crate::SurfaceBranchSpec>,
}

#[derive(Clone, Copy)]
enum VowelAuxiliaryHost {
    Verb,
    Adjective,
    VerbOrAdjective,
}

impl VowelAuxiliaryHost {
    fn accepts(self, pos: PredicatePos) -> bool {
        match self {
            Self::Verb => pos.is_action(),
            Self::Adjective => pos.execution() == PredicatePos::Adjective,
            Self::VerbOrAdjective => pos != PredicatePos::Copula,
        }
    }
}

struct VowelAuxiliaryInflection {
    lemma: &'static str,
    host: VowelAuxiliaryHost,
    form: crate::SurfaceBranchSpec,
}

fn vowel_auxiliary_inflections() -> &'static [VowelAuxiliaryInflection] {
    static FORMS: std::sync::OnceLock<Vec<VowelAuxiliaryInflection>> = std::sync::OnceLock::new();
    FORMS.get_or_init(|| {
        let mut forms: Vec<_> = VOWEL_AUXILIARIES
            .iter()
            .flat_map(|&(lemma, alternation, host)| {
                let entry =
                    crate::PredicateEntry::new(lemma, PredicatePos::AuxiliaryVerb, alternation);
                crate::generate_predicate_branches(&entry)
                    .expect("valid dictionary auxiliary")
                    .into_iter()
                    .map(move |form| VowelAuxiliaryInflection { lemma, host, form })
            })
            .collect();
        forms.sort_unstable_by(|left, right| left.form.anchor.cmp(&right.form.anchor));
        forms
    })
}

fn auxiliary_inflections() -> &'static AuxiliaryInflections {
    static INFLECTIONS: std::sync::OnceLock<AuxiliaryInflections> = std::sync::OnceLock::new();
    INFLECTIONS.get_or_init(|| {
        let branches = |lemma: &str, pos, alternation| {
            let entry = crate::PredicateEntry::new(lemma, pos, alternation);
            crate::generate_predicate_branches(&entry).expect("valid dictionary auxiliary")
        };
        let mut future = Vec::new();
        let mut present_or_past = Vec::new();
        for &(lemma, pos, alternation, takes_future, takes_present_or_past) in ADNOMINAL_AUXILIARIES
        {
            let forms = branches(lemma, pos, alternation);
            if takes_future {
                future.extend(forms.iter().cloned());
            }
            if takes_present_or_past {
                present_or_past.extend(forms);
            }
        }
        AuxiliaryInflections {
            future,
            present_or_past,
            interrogative: INTERROGATIVE_AUXILIARIES
                .iter()
                .flat_map(|&(lemma, pos, alternation)| branches(lemma, pos, alternation))
                .collect(),
        }
    })
}

pub(crate) fn matches_interrogative_auxiliary_inflection(text: &str) -> bool {
    matches_predicate_inflection(text, &auxiliary_inflections().interrogative)
}

pub(super) fn matches_predicate_inflection(text: &str, forms: &[crate::SurfaceBranchSpec]) -> bool {
    forms
        .iter()
        .any(|form| matches_predicate_branch(text, form))
}

impl ConstraintResolver {
    /// Checks whether a documented nominal component starts a complete predicate inflection.
    #[must_use]
    pub fn has_attested_nominal_predicate_component<S: AsRef<str>>(
        noun: &str,
        normalized_surface: impl FnOnce() -> Option<S>,
    ) -> bool {
        static FORMS: std::sync::OnceLock<Vec<Vec<crate::SurfaceBranchSpec>>> =
            std::sync::OnceLock::new();
        let start = NOMINAL_PREDICATE_COMPONENTS.partition_point(|&(head, _, _)| head < noun);
        if NOMINAL_PREDICATE_COMPONENTS
            .get(start)
            .is_none_or(|&(head, _, _)| head != noun)
        {
            return false;
        }
        let Some(surface) = normalized_surface() else {
            return false;
        };
        let surface = surface.as_ref();
        NOMINAL_PREDICATE_COMPONENTS[start..]
            .iter()
            .take_while(|&&(head, _, _)| head == noun)
            .enumerate()
            .any(|(offset, _)| {
                let forms = FORMS.get_or_init(|| {
                    NOMINAL_PREDICATE_COMPONENTS
                        .iter()
                        .map(|&(_, lemma, pos)| {
                            let entry =
                                crate::PredicateEntry::new(lemma, pos, LexicalAlternation::Regular);
                            crate::generate_predicate_branches(&entry)
                                .expect("valid dictionary compound predicate")
                        })
                        .collect()
                });
                matches_predicate_inflection(surface, &forms[start + offset])
            })
    }
}

fn curated_irregular_branches() -> &'static [(LexicalAlternation, crate::SurfaceBranchSpec)] {
    static FORMS: std::sync::OnceLock<Vec<(LexicalAlternation, crate::SurfaceBranchSpec)>> =
        std::sync::OnceLock::new();
    FORMS.get_or_init(|| {
        let (records, _) = kfind_data::parse_predicates_tsv(
            "data/lexicon/predicates.tsv",
            include_str!("../../../../data/lexicon/predicates.tsv"),
        )
        .expect("valid embedded predicate lexicon");
        records
            .iter()
            .filter_map(crate::PredicateEntry::from_lexicon_record)
            .filter(|entry| {
                matches!(
                    entry.alternation,
                    LexicalAlternation::DToL | LexicalAlternation::DropS | LexicalAlternation::Reo
                )
            })
            .flat_map(|entry| {
                crate::generate_predicate_branches(&entry)
                    .expect("valid dictionary alternation")
                    .into_iter()
                    .map(move |form| (entry.alternation, form))
            })
            .collect()
    })
}

pub(super) fn has_longer_reo_predicate(text: &str, prefix_end: usize) -> bool {
    (text.contains("르러") || text.contains("르렀"))
        && curated_irregular_branches()
            .iter()
            .any(|(alternation, form)| {
                *alternation == LexicalAlternation::Reo
                    && form.core_len > prefix_end
                    && form
                        .rule_path
                        .iter()
                        .any(|rule| rule.as_str() == "lexical.reo")
                    && matches_predicate_branch(text, form)
            })
}

pub(super) fn has_longer_attached_progressive_verb(text: &str, prefix_end: usize) -> bool {
    text[prefix_end..]
        .chars()
        .any(|ch| ch == '가' || crate::drop_final(ch) == Some('가'))
        && curated_irregular_branches()
            .iter()
            .any(|(alternation, form)| {
                *alternation == LexicalAlternation::DropS
                    && form.pos == PredicatePos::Verb
                    && form.anchor.len() > prefix_end
                    && form.continuation == crate::ContinuationState::AOrEo
                    && form
                        .rule_path
                        .iter()
                        .any(|rule| rule.as_str() == "lexical.drop-s")
                    && text.strip_prefix(form.anchor.as_ref()).is_some_and(|tail| {
                        crate::verify_predicate_continuation(
                            form.continuation,
                            form.pos,
                            &form.anchor,
                            tail,
                        )
                        .is_some_and(|matched| {
                            matched.token_end == text.len()
                                && matched
                                    .rule_path
                                    .iter()
                                    .any(|rule| rule.as_str() == "ending.auxiliary-gada")
                        })
                    })
            })
}

fn go_auxiliary_inflections() -> &'static [crate::SurfaceBranchSpec] {
    static FORMS: std::sync::OnceLock<Vec<crate::SurfaceBranchSpec>> = std::sync::OnceLock::new();
    FORMS.get_or_init(|| {
        PROGRESSIVE_OR_DESIDERATIVE_AUXILIARIES
            .iter()
            .flat_map(|&(lemma, pos)| {
                let entry = crate::PredicateEntry::new(lemma, pos, LexicalAlternation::Regular);
                crate::generate_predicate_branches(&entry).expect("valid dictionary auxiliary")
            })
            .collect()
    })
}

pub fn matches_negative_auxiliary_inflection(text: &str, pos: PredicatePos) -> bool {
    static FORMS: std::sync::OnceLock<Vec<crate::SurfaceBranchSpec>> = std::sync::OnceLock::new();
    let Some(initial) = text.chars().next() else {
        return false;
    };
    if NEGATIVE_AUXILIARIES.iter().any(|&(lemma, auxiliary_pos)| {
        auxiliary_pos == pos && lemma.strip_suffix('다') == Some(text)
    }) {
        return false;
    }
    let forms = FORMS.get_or_init(|| {
        let (records, _) = kfind_data::parse_predicates_tsv(
            "data/lexicon/predicates.tsv",
            include_str!("../../../../data/lexicon/predicates.tsv"),
        )
        .expect("valid embedded predicate lexicon");
        let mut forms: Vec<_> = NEGATIVE_AUXILIARIES
            .iter()
            .flat_map(|&(lemma, pos)| {
                let entry = records
                    .iter()
                    .filter(|record| record.lemma == lemma)
                    .filter_map(crate::PredicateEntry::from_lexicon_record)
                    .find(|entry| entry.pos == pos)
                    .expect("negative auxiliary has a predicate lexicon entry");
                crate::generate_predicate_branches(&entry).expect("valid dictionary auxiliary")
            })
            .collect();
        forms.sort_unstable_by(|left, right| left.anchor.cmp(&right.anchor));
        forms
    });
    let start = forms.partition_point(|form| form.anchor.chars().next() < Some(initial));
    forms[start..]
        .iter()
        .take_while(|form| form.anchor.starts_with(initial))
        .any(|form| {
            form.pos == pos
                && matches_predicate_branch_with_ending(text, form, |ending| {
                    ending.is_none_or(|rule| {
                        !matches!(
                            rule.as_str(),
                            "ending.honorific" | "ending.past" | "ending.future"
                        )
                    })
                })
        })
}

fn matches_predicate_branch(text: &str, form: &crate::SurfaceBranchSpec) -> bool {
    matches_predicate_branch_with_ending(text, form, |_| true)
}

fn has_required_terminal_ending(
    endings: &[StructuralPos],
    required: Option<StructuralPos>,
) -> bool {
    endings.last().is_some_and(|ending| {
        *ending != StructuralPos::EP && required.is_none_or(|tag| *ending == tag)
    })
}

fn can_append_ending(endings: &[StructuralPos]) -> bool {
    endings.iter().all(|pos| {
        pos.is_ending()
            && !matches!(
                *pos,
                StructuralPos::EC | StructuralPos::EF | StructuralPos::ETM | StructuralPos::ETN
            )
    })
}

fn matches_predicate_branch_with_ending(
    text: &str,
    form: &crate::SurfaceBranchSpec,
    accepts: impl FnOnce(Option<&crate::RuleId>) -> bool,
) -> bool {
    text.strip_prefix(form.anchor.as_ref()).is_some_and(|tail| {
        if tail.is_empty() {
            return (!form.rule_path.is_empty() || form.anchor.ends_with('다'))
                && accepts(form.rule_path.last());
        }
        crate::verify_predicate_continuation(form.continuation, form.pos, &form.anchor, tail)
            .is_some_and(|matched| {
                matched.token_end == text.len()
                    && accepts(matched.rule_path.last().or_else(|| form.rule_path.last()))
            })
    })
}

const DURATION_NOUNS: &[&str] = &[
    "하루",
    "이틀",
    "사흘",
    "나흘",
    "닷새",
    "엿새",
    "이레",
    "여드레",
    "아흐레",
    "열흘",
    "보름",
    "반달",
    "반년",
];

const DURATION_UNITS: &[&str] = &[
    "밀리초",
    "주일",
    "개월",
    "시간",
    "세기",
    "년",
    "해",
    "달",
    "주",
    "일",
    "날",
    "분",
    "초",
];

// Numeric senses attested by the pinned Korean Basic Dictionary and licensed
// in digit-led unit constructions.
const DICTIONARY_NUMERIC_UNITS: &[&str] = &[
    "가닥",
    "가래",
    "게임",
    "계단",
    "곡조",
    "굽이",
    "기가",
    "까풀",
    "꺼풀",
    "꼬치",
    "꿰미",
    "끼니",
    "날",
    "낱",
    "년대",
    "년도",
    "대접",
    "도막",
    "돌림",
    "동강",
    "드럼",
    "떨기",
    "뙈기",
    "메가",
    "박스",
    "발자국",
    "보시기",
    "봉",
    "분기",
    "사단",
    "사리",
    "삼태기",
    "섬지기",
    "세기",
    "스푼",
    "쌈지",
    "알갱이",
    "연대",
    "음절",
    "인분",
    "자락",
    "젓갈",
    "제곱킬로미터",
    "종",
    "종지",
    "죽",
    "차시",
    "책",
    "컵",
    "타래",
    "탄",
    "패",
    "페이지",
    "평방미터",
    "평방킬로미터",
    "표",
    "학점",
    "항",
    "행",
    "호봉",
];

const SHORT_NOMINAL_DERIVATIONS: &str =
    include_str!("../../../../data/rules/stdict-short-nominal-derivations.tsv");
include!("../../../../data/rules/stdict-attested-nominal-suffix-usages.rs");
include!("../../../../data/rules/stdict-bound-si-hosts.rs");

impl ConstraintResolver {
    #[must_use]
    pub fn has_complete_connective_path(&self, text: &str) -> bool {
        complete_connective_path(&self.resource, text)
    }

    #[must_use]
    pub fn has_bound_si_suffix(&self, host: &str, following: &str, nominal_end: bool) -> bool {
        STDICT_BOUND_SI_HOSTS
            .binary_search_by_key(&host, |&(word, _, _)| word)
            .is_ok_and(|index| {
                let (_, unambiguous, hada) = STDICT_BOUND_SI_HOSTS[index];
                (unambiguous
                    && (nominal_end || verify_copula_surface_after_nominal('시', following)))
                    || (hada && complete_ha_predicate_path(&self.resource, following))
            })
    }
    #[must_use]
    pub fn has_attested_nominal_suffix(suffix: &str) -> bool {
        STDICT_ATTACHED_NOMINAL_USAGES
            .binary_search_by_key(&suffix, |&(registered, _)| registered)
            .is_ok()
    }

    #[must_use]
    pub fn has_attested_nominal_suffix_usage(word: &str, suffix: &str) -> bool {
        STDICT_ATTACHED_NOMINAL_USAGES
            .binary_search(&(suffix, word))
            .is_ok()
    }

    #[must_use]
    pub fn has_attested_nominal_prefix(prefix: &str) -> bool {
        BOUND_NOMINAL_PREFIX_USAGES
            .binary_search_by_key(&prefix, |&(form, _)| form)
            .is_ok()
    }

    #[must_use]
    pub fn has_bound_nominal_prefix(&self, prefix: &str, text: &str) -> bool {
        let Ok(index) =
            BOUND_NOMINAL_PREFIX_USAGES.binary_search_by_key(&prefix, |&(form, _)| form)
        else {
            return false;
        };
        let accepts_tail = |noun: &str, tail: &str| {
            tail.is_empty()
                || super::lexical::has_grammatical_particle_chain(noun, tail)
                || noun
                    .chars()
                    .next_back()
                    .is_some_and(|last| verify_copula_surface_after_nominal(last, tail))
        };
        if BOUND_NOMINAL_PREFIX_USAGES[index].1.iter().any(|&noun| {
            text.strip_prefix(noun)
                .is_some_and(|tail| accepts_tail(noun, tail))
        }) {
            return true;
        }
        if prefix != "대" {
            return false;
        }
        let mut attested = STDICT_BOUND_DAE_PREFIX_USAGES;
        for (start, character) in text.char_indices().skip(1) {
            let (noun, tail) = text.split_at(start + character.len_utf8());
            attested = &attested[attested.partition_point(|&word| word < noun)..];
            let Some(first) = attested.first() else {
                return false;
            };
            if !first.starts_with(noun) {
                return false;
            }
            if *first == noun && accepts_tail(noun, tail) {
                return true;
            }
        }
        false
    }

    #[must_use]
    pub fn has_source_nominal_prefix(&self, text: &str) -> bool {
        has_exact_sequence(&self.resource, text, &[StructuralPos::XPN])
    }

    #[must_use]
    pub fn has_source_nominal_suffix(&self, text: &str) -> bool {
        has_exact_sequence(&self.resource, text, &[StructuralPos::XSN])
    }

    #[must_use]
    pub fn has_declared_nominal_component_at(&self, span: Range<usize>, text: &str) -> bool {
        self.has_declared_nominal_component_matching(span, text, DataFinePos::is_nominal)
    }

    #[must_use]
    pub fn has_declared_nominal_determiner_at(&self, span: Range<usize>, text: &str) -> bool {
        self.has_declared_nominal_component_matching(span, text, |pos| pos == DataFinePos::Mm)
    }

    fn has_declared_nominal_component_matching(
        &self,
        span: Range<usize>,
        text: &str,
        accepts_pos: impl Fn(DataFinePos) -> bool,
    ) -> bool {
        let mut declared = false;
        self.resource
            .common_prefix_analysis_refs(text.as_bytes(), |end, analysis| {
                if declared
                    || end < span.end
                    || !matches!(analysis.positions(), [pos] if pos.is_nominal_tag())
                    || !analysis.components().any(|component| {
                        component.span == span
                            && DataFinePos::parse(component.pos).is_some_and(&accepts_pos)
                    })
                {
                    return;
                }
                let (nominal, tail) = text.split_at(end);
                declared = tail.is_empty()
                    || super::lexical::has_grammatical_particle_chain(nominal, tail)
                    || nominal
                        .chars()
                        .next_back()
                        .is_some_and(|last| verify_copula_surface_after_nominal(last, tail));
            });
        declared
    }

    #[must_use]
    pub fn has_aligned_nominal_suffix(&self, suffix: Range<usize>, text: &str) -> bool {
        let mut aligned_suffix = false;
        let mut aligned_nominal = false;
        self.resource
            .common_prefix_analysis_refs(text.as_bytes(), |end, analysis| {
                if aligned_nominal
                    || end < suffix.end
                    || !matches!(analysis.positions(), [pos] if pos.is_nominal_tag())
                {
                    return;
                }
                let Some(component) = analysis.components().find(|part| part.span == suffix) else {
                    return;
                };
                let derives_noun = component.pos == "XSN"
                    && matches!(
                        analysis.positions(),
                        [StructuralPos::NNG | StructuralPos::NNP]
                    );
                let is_nominal = component.pos == "NNBC"
                    || DataFinePos::parse(component.pos).is_some_and(DataFinePos::is_nominal);
                if !derives_noun && !is_nominal {
                    return;
                }
                let (host, tail) = text.split_at(end);
                if tail.is_empty()
                    || super::lexical::has_grammatical_particle_chain(host, tail)
                    || host
                        .chars()
                        .next_back()
                        .is_some_and(|last| verify_copula_surface_after_nominal(last, tail))
                {
                    aligned_suffix |= derives_noun;
                    aligned_nominal |= is_nominal;
                }
            });
        aligned_suffix && !aligned_nominal
    }

    /// Checks explicit non-nominal alignment in the matching Hanja annotation.
    #[must_use]
    pub fn has_annotated_nominal_without_component(
        &self,
        component: Range<usize>,
        host: &str,
        annotation: &str,
    ) -> bool {
        let text = format!("{host}({annotation})");
        let mut non_nominal = false;
        let mut compatible_or_unknown = false;
        self.resource
            .common_prefix_analysis_refs(text.as_bytes(), |end, analysis| {
                if end != text.len()
                    || !matches!(analysis.positions(), [pos] if pos.is_nominal_tag())
                {
                    return;
                }
                let aligned_non_nominal = analysis
                    .components()
                    .find(|part| part.span == component)
                    .is_some_and(|part| {
                        matches!(part.pos, "XR" | "XPN" | "XSN" | "XSV" | "XSA")
                            || DataFinePos::parse(part.pos).is_some_and(|pos| !pos.is_nominal())
                    });
                non_nominal |= aligned_non_nominal;
                compatible_or_unknown |= !aligned_non_nominal;
            });
        non_nominal && !compatible_or_unknown
    }

    #[must_use]
    pub fn has_aligned_nominal_prefix(&self, prefix: &str, text: &str) -> bool {
        if prefix.is_empty() || !text.starts_with(prefix) {
            return false;
        }
        let mut matched = false;
        self.resource
            .common_prefix_analysis_refs(text.as_bytes(), |end, analysis| {
                if matched
                    || !matches!(
                        analysis.positions(),
                        [StructuralPos::XPN, StructuralPos::XR]
                            | [StructuralPos::XPN, StructuralPos::XR, StructuralPos::NNG]
                    )
                    || !analysis
                        .components()
                        .next()
                        .is_some_and(|first| first.span == (0..prefix.len()) && first.pos == "XPN")
                {
                    return;
                }
                let (nominal, tail) = text.split_at(end);
                matched = tail.is_empty()
                    || super::lexical::has_grammatical_particle_chain(nominal, tail)
                    || nominal
                        .chars()
                        .next_back()
                        .is_some_and(|last| verify_copula_surface_after_nominal(last, tail))
                    || (PREFIX_HA_DERIVATION_HOSTS.binary_search(&nominal).is_ok()
                        && (self.has_inflected_derivational_suffix(tail, ['하', '해'])
                            || (tail.starts_with('해')
                                && self.has_adjective_change_of_state(text))))
                    || (self.has_inflected_derivational_suffix(tail, ['되', '돼'])
                        && DOEDA_HOSTS.binary_search(&nominal).is_ok())
                    || tail.strip_prefix('간').is_some_and(|particles| {
                        let unit = &nominal[prefix.len()..];
                        let duration_host = self.has_duration_suffix_host(nominal, None, false)
                            || self.has_duration_suffix_host(unit, Some(prefix), true);
                        duration_host
                            && (particles.is_empty()
                                || super::lexical::has_grammatical_particle_chain("간", particles))
                    });
            });
        matched
    }

    #[must_use]
    pub fn is_productive_nominal_head(head: &str) -> bool {
        PRODUCTIVE_NOMINAL_HEADS.contains(&head)
    }

    #[must_use]
    pub fn has_productive_nominal_head_prefix(&self, prefix: &str) -> bool {
        let independent_noun =
            |word| has_exact_fine_pos(&self.resource, word, |pos| pos == DataFinePos::Nng);
        if independent_noun(prefix) {
            return true;
        }
        let Some((offset, last)) = prefix.char_indices().next_back() else {
            return false;
        };
        if !crate::hangul::decompose_syllable(last)
            .is_some_and(|syllable| syllable.jongseong == crate::hangul::JONG_SIOT)
        {
            return false;
        }
        let mut original = String::with_capacity(prefix.len());
        original.push_str(&prefix[..offset]);
        original.extend(crate::drop_final(last));
        independent_noun(&original)
    }

    #[must_use]
    pub fn has_unambiguous_final_nominal_component(&self, word: &str, suffix: &str) -> bool {
        let Some(prefix) = word
            .strip_suffix(suffix)
            .filter(|prefix| !prefix.is_empty())
        else {
            return false;
        };
        let mut atomic = false;
        let mut aligned = false;
        self.resource
            .common_prefix_analysis_refs(word.as_bytes(), |length, analysis| {
                if length != word.len() {
                    return;
                }
                if !matches!(analysis.positions(), [pos] if pos.is_nominal()) {
                    return;
                }
                let last = analysis.components().last();
                atomic |= last.is_none();
                aligned |= last.is_some_and(|component| {
                    component.pos == "NNG" && component.span == (prefix.len()..length)
                });
            });
        aligned && !atomic
    }

    #[must_use]
    pub fn has_attested_short_nominal_derivation(
        &self,
        root: &str,
        suffix: &str,
        particle: Option<&str>,
    ) -> bool {
        SHORT_NOMINAL_DERIVATIONS.lines().skip(1).any(|line| {
            let mut fields = line.split('\t');
            fields.next() == Some(root)
                && fields.next() == Some(suffix)
                && particle.is_none_or(|particle| {
                    fields
                        .next_back()
                        .is_some_and(|prefix| prefix == "*" || particle.starts_with(prefix))
                })
        }) && has_exact_sequence(&self.resource, root, &[StructuralPos::NNG])
            && has_exact_sequence(&self.resource, suffix, &[StructuralPos::XSN])
    }

    #[must_use]
    pub fn has_nominal_derivation_tail(&self, text: &str) -> bool {
        let mut derived = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |end, positions| {
                if positions == [StructuralPos::XSN] {
                    derived |=
                        complete_suffix(&self.resource, &text[end..], StructuralPos::is_particle);
                }
            });
        derived
    }

    #[must_use]
    pub fn is_dictionary_numeric_unit(unit: &str) -> bool {
        DICTIONARY_NUMERIC_UNITS.binary_search(&unit).is_ok()
    }

    #[must_use]
    pub fn has_exact_numeric_unit(&self, unit: &str) -> bool {
        if Self::is_dictionary_numeric_unit(unit) {
            return true;
        }
        let mut matched = false;
        self.resource
            .common_prefix_positions(unit.as_bytes(), |length, positions| {
                matched |= length == unit.len()
                    && matches!(positions, [StructuralPos::NNB | StructuralPos::NNBC]);
            });
        matched
    }

    #[must_use]
    pub fn has_nominative_numeric_unit(&self, unit: &str, particle: &str) -> bool {
        let name = if unit == "%"
            || unit.ends_with(|character: char| character.is_ascii_alphabetic() || character == 'Ω')
        {
            symbolic_numeric_unit_name(unit)
        } else {
            self.has_exact_numeric_unit(unit).then_some(unit)
        };
        name.and_then(|name| name.chars().next_back())
            .and_then(crate::decompose_syllable)
            .is_some_and(|last| particle == if last.jongseong == 0 { "가" } else { "이" })
    }

    #[must_use]
    pub fn has_prefixed_nominal_derivation_copula(
        &self,
        prefix: &str,
        noun: &str,
        suffix: &str,
    ) -> bool {
        if !has_exact_sequence(&self.resource, prefix, &[StructuralPos::XPN])
            || !has_exact_sequence(&self.resource, noun, &[StructuralPos::NNG])
            || !suffix.char_indices().skip(1).any(|(split, _)| {
                let (derivation, copula) = suffix.split_at(split);
                derivation
                    .chars()
                    .next_back()
                    .is_some_and(|preceding| verify_copula_surface_after_nominal(preceding, copula))
                    && complete_suffix(&self.resource, derivation, |pos| pos == StructuralPos::XSN)
            })
        {
            return false;
        }
        let mut host = String::with_capacity(prefix.len() + noun.len() + suffix.len());
        host.push_str(prefix);
        host.push_str(noun);
        if self.has_exact_nominal_surface(&host) {
            return false;
        }
        host.push_str(suffix);
        !self.has_exact_nominal_surface(&host) && !self.has_whole_modifier(&host)
    }

    #[must_use]
    pub fn has_dependent_noun_subject_path(&self, previous: &str, text: &str) -> bool {
        super::lexical::has_exact_sequence(
            &self.resource,
            text,
            &[StructuralPos::NNB, StructuralPos::JKS],
        ) && (super::lexical::complete_predicate_adnominal_path(&self.resource, previous)
            || super::lexical::complete_derived_adnominal_path(&self.resource, previous)
            || previous
                .strip_suffix('인')
                .is_some_and(|host| self.has_complete_nominal_surface(host)))
    }

    #[must_use]
    pub fn has_numeric_unit_before_dependent_noun(&self, text: &str, unit: &str) -> bool {
        numeric_unit_path_at(&self.resource, text, 0)
            .is_some_and(|path| path.dependent_tail.is_some() && &text[path.unit] == unit)
    }

    #[must_use]
    pub fn has_complete_attached_counted_unit(&self, text: &str) -> bool {
        numeric_unit_path(&self.resource, text).is_some_and(|path| {
            path.dependent_tail.is_none() && self.has_exact_numeric_unit(&text[path.unit])
        })
    }

    #[must_use]
    pub fn calendar_chain_last_unit(text: &str, unit: Range<usize>) -> Option<Range<usize>> {
        super::lexical::calendar_chain_last_unit(text, Some(unit))
    }

    #[must_use]
    pub fn has_numeric_unit_surface(&self, text: &str) -> bool {
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        let prefix_len = if digits == 0 {
            let roman_end = text
                .char_indices()
                .find_map(|(offset, ch)| (!is_roman_digit(ch)).then_some(offset))
                .unwrap_or(text.len());
            if !is_roman_numeral(&text[..roman_end]) {
                return false;
            }
            roman_end
        } else {
            digits
        };
        if prefix_len == text.len() {
            return false;
        }
        Self::is_dictionary_numeric_unit(&text[prefix_len..])
            || (digits != 0
                && text
                    .as_bytes()
                    .get(prefix_len + 3)
                    .is_some_and(u8::is_ascii_digit)
                && super::lexical::calendar_chain_last_unit(text, None)
                    .is_some_and(|unit| unit.end == text.len()))
            || numeric_unit_path_at(&self.resource, text, prefix_len).is_some_and(|path| {
                path.dependent_tail.as_ref().unwrap_or(&path.unit).end == text.len()
                    && exact_analysis_starts_with_pos(&self.resource, &text[path.unit], |pos| {
                        matches!(pos, StructuralPos::NNB | StructuralPos::NNBC)
                    })
            })
    }

    #[must_use]
    pub fn is_roman_unit_prefix(text: &str) -> bool {
        is_roman_numeral(text)
    }

    #[must_use]
    pub fn has_object_marked_nominal(&self, text: &str) -> bool {
        has_complete_object_phrase(&self.resource, text)
    }

    #[must_use]
    pub fn has_subject_marked_nominal(&self, text: &str) -> bool {
        has_exact_sequence(
            &self.resource,
            text,
            &[StructuralPos::NP, StructuralPos::JKS],
        ) || text.strip_suffix(['이', '가']).is_some_and(|host| {
            let marker = &text[host.len()..];
            !super::lexical::PARTICLE_VERIFIER.violates_single_allomorph(host, marker)
                && self.has_complete_nominal_surface(host)
                && has_exact_sequence(&self.resource, marker, &[StructuralPos::JKS])
        })
    }

    #[must_use]
    pub fn has_subject_or_topic_marked_proper_name(&self, text: &str) -> bool {
        let Some((host, position)) = text
            .strip_suffix(['이', '가'])
            .map(|host| (host, StructuralPos::JKS))
            .or_else(|| {
                text.strip_suffix(['은', '는'])
                    .map(|host| (host, StructuralPos::JX))
            })
        else {
            return false;
        };
        let marker = &text[host.len()..];
        !super::lexical::PARTICLE_VERIFIER.violates_single_allomorph(host, marker)
            && has_exact_sequence(&self.resource, host, &[StructuralPos::NNP])
            && has_exact_sequence(&self.resource, marker, &[position])
    }

    #[must_use]
    pub fn has_exact_conjunctive_adverb(&self, text: &str) -> bool {
        let mut matched = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                matched |= length == text.len() && positions == [StructuralPos::MAJ];
            });
        matched
    }

    #[must_use]
    pub fn has_whole_modifier(&self, text: &str) -> bool {
        let mut matched = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                if length == text.len() {
                    matched |= positions.first().is_some_and(|pos| {
                        matches!(
                            *pos,
                            StructuralPos::MM | StructuralPos::MAG | StructuralPos::MAJ
                        )
                    });
                }
            });
        matched
    }

    #[must_use]
    pub fn has_whole_determiner(&self, text: &str) -> bool {
        has_exact_sequence(&self.resource, text, &[StructuralPos::MM])
    }

    #[must_use]
    pub fn has_exact_adverb_surface(&self, text: &str) -> bool {
        has_exact_fine_pos(&self.resource, text, |pos| pos == DataFinePos::Mag)
    }

    #[must_use]
    pub fn has_adverb_topic_contraction(&self, adverb: &str, contracted: &str) -> bool {
        (has_exact_sequence(&self.resource, adverb, &[StructuralPos::MAG])
            || has_exact_sequence(&self.resource, adverb, &[StructuralPos::MAJ]))
            && has_exact_sequence(
                &self.resource,
                contracted,
                &[StructuralPos::MAG, StructuralPos::JX],
            )
    }

    #[must_use]
    pub fn has_pronoun_topic_contraction(&self, text: &str) -> bool {
        has_exact_sequence(
            &self.resource,
            text,
            &[StructuralPos::NP, StructuralPos::JX],
        )
    }

    #[must_use]
    pub fn has_pronoun_object_contraction(&self, text: &str) -> bool {
        has_exact_sequence(
            &self.resource,
            text,
            &[StructuralPos::NP, StructuralPos::JKO],
        )
    }

    /// Verifies the vowel connective before an attached request auxiliary.
    /// Returns `None` when the host is unresolved or has an aligned compound analysis.
    #[must_use]
    pub fn request_auxiliary_host(&self, token: &str, core: Range<usize>) -> Option<bool> {
        let text = token.get(..core.start)?;
        let vowel_surface = ends_in_vowel_connective_surface(text);
        let mut connective = false;
        let mut incompatible = false;
        self.resource
            .common_prefix_analysis_refs(text.as_bytes(), |end, analysis| {
                if connective {
                    return;
                }
                if end < text.len() {
                    if analysis.positions() == [StructuralPos::VV] {
                        let suffix = &text[end..];
                        let is_vowel_ending = matches!(suffix, "아" | "어" | "여");
                        let is_connective =
                            has_exact_sequence(&self.resource, suffix, &[StructuralPos::EC]);
                        connective = is_vowel_ending && is_connective;
                        incompatible |= !is_vowel_ending
                            && (is_connective
                                || has_exact_sequence(
                                    &self.resource,
                                    suffix,
                                    &[StructuralPos::EF],
                                ));
                    }
                    return;
                }
                let [
                    StructuralPos::VV,
                    ending @ (StructuralPos::EC | StructuralPos::EF),
                ] = analysis.positions()
                else {
                    return;
                };
                let is_connective = *ending == StructuralPos::EC;
                let ending_pos = if is_connective { "EC" } else { "EF" };
                let aligned = analysis.components().find(|part| part.pos == ending_pos);
                if is_connective && vowel_surface {
                    connective = aligned.is_none_or(|part| {
                        part.span.end == end && matches!(&text[part.span], "아" | "어" | "여")
                    });
                    incompatible |= !connective;
                } else {
                    incompatible |= !vowel_surface || aligned.is_some();
                }
            });
        if connective
            || text.strip_suffix('해').is_some_and(|root| {
                !root.is_empty()
                    && self.has_complete_nominal_surface(root)
                    && has_exact_sequence(
                        &self.resource,
                        "해",
                        &[StructuralPos::XSV, StructuralPos::EC],
                    )
            })
        {
            Some(true)
        } else if incompatible
            && !self.has_declared_compound_predicate_component(
                token,
                core,
                PredicatePosSet::one(PredicatePos::Verb),
            )
        {
            Some(false)
        } else {
            None
        }
    }

    #[must_use]
    pub fn has_vowel_connective_host(&self, text: &str) -> bool {
        has_exact_sequence(
            &self.resource,
            text,
            &[StructuralPos::VV, StructuralPos::EC],
        ) && !has_exact_sequence(&self.resource, text, &[StructuralPos::VV])
    }

    #[must_use]
    pub fn supports_predicate_ending_path(
        &self,
        text: &str,
        anchor_len: usize,
        pos: PredicatePos,
        node_limit: usize,
    ) -> bool {
        self.supports_predicate_ending_path_with_terminal(
            text, anchor_len, pos, node_limit, None, false,
        )
    }

    #[must_use]
    pub fn has_exact_predicate_ending_path(&self, text: &str, pos: PredicatePos) -> bool {
        self.has_exact_predicate_ending_path_matching(
            text,
            |actual| structural_predicate_pos_matches(actual, pos),
            |ending| ending != StructuralPos::EP,
        )
    }

    /// Verifies attested predicate stems followed by a complete ending sequence.
    #[must_use]
    pub fn has_attested_predicate_ending_path(&self, text: &str) -> bool {
        let terminal = |ending| ending != StructuralPos::EP;
        predicate_inflected_path(&self.resource, text, StructuralPos::is_predicate, terminal)
            || derived_inflected_path(&self.resource, text, |_| true, terminal)
    }

    #[must_use]
    pub fn has_negative_copula_after_focus(&self, text: &str) -> bool {
        has_exact_sequence(&self.resource, "가", &[StructuralPos::JX])
            && (self.has_exact_predicate_ending_path_matching(
                text,
                |pos| pos == StructuralPos::VCN,
                |_| true,
            ) || text
                .strip_prefix("아니")
                .filter(|suffix| !suffix.is_empty())
                .is_some_and(|suffix| {
                    has_exact_sequence(&self.resource, "아니", &[StructuralPos::VCN])
                        && complete_suffix(&self.resource, suffix, StructuralPos::is_ending)
                }))
    }

    #[must_use]
    pub fn has_exact_predicate_connective_path(
        &self,
        text: &str,
        source_positions: PredicatePosSet,
    ) -> bool {
        self.has_exact_predicate_ending_path_matching(
            text,
            |actual| {
                source_positions
                    .iter()
                    .any(|pos| structural_predicate_pos_matches(actual, pos))
            },
            |last| last == StructuralPos::EC,
        )
    }

    #[must_use]
    pub fn has_negative_connective_host(&self, text: &str) -> bool {
        if let Some(base) = text.strip_suffix('치') {
            return crate::predicate::ha_aspirates_after(base)
                && self.has_negative_connective_host(&format!("{base}하지"));
        }
        let Some(stem) = text.strip_suffix('지') else {
            return false;
        };
        let positions = PredicatePosSet::one(PredicatePos::Verb)
            | PredicatePosSet::one(PredicatePos::Adjective)
            | PredicatePosSet::one(PredicatePos::AuxiliaryVerb)
            | PredicatePosSet::one(PredicatePos::AuxiliaryAdjective);
        self.has_exact_predicate_connective_path(text, positions)
            || (!stem.is_empty()
                && (self.has_exact_non_copula_predicate_surface(stem)
                    || stem
                        .strip_suffix('하')
                        .is_some_and(|host| self.has_complete_nominal_surface(host))))
            || derived_inflected_path(
                &self.resource,
                text,
                |_| true,
                |pos| pos == StructuralPos::EC,
            )
    }

    #[must_use]
    pub fn has_open_negative_connective_at(
        &self,
        text: &str,
        marker: Range<usize>,
        verifier: &crate::ParticleVerifier,
    ) -> bool {
        matches!(text.get(marker.clone()), Some("지" | "치"))
            && text
                .split_at_checked(marker.end)
                .is_some_and(|(host, tail)| {
                    accepts_negative_connective_particles(verifier, host, tail)
                        && self.has_negative_connective_host(host)
                })
    }

    /// Verifies a negative connective with an optional post-ending particle.
    #[must_use]
    pub fn has_negative_connective_host_with_particles(
        &self,
        text: &str,
        verifier: &crate::ParticleVerifier,
    ) -> bool {
        if text
            .rmatch_indices(NEGATIVE_CONNECTIVE_ENDINGS)
            .any(|(start, ending)| {
                self.has_open_negative_connective_at(text, start..start + ending.len(), verifier)
            })
        {
            return true;
        }
        let Some((split, ending)) = text.char_indices().next_back() else {
            return false;
        };
        let Some((restored, particle)) = contracted_negative_connective(ending) else {
            return false;
        };
        let host = format!("{}{restored}", &text[..split]);
        accepts_negative_connective_particles(verifier, &host, particle)
            && self.has_negative_connective_host(&host)
    }

    #[must_use]
    pub fn has_negative_resultative_host(&self, text: &str) -> bool {
        let Some(host) = text.strip_suffix("지지") else {
            return false;
        };
        !self.has_exact_nominal_surface(text)
            && [PredicatePos::Verb, PredicatePos::Adjective]
                .into_iter()
                .any(|pos| {
                    self.has_exact_predicate_connective_path(host, PredicatePosSet::one(pos))
                        && self.has_attached_resultative_inflection("지지", pos)
                })
    }

    fn has_exact_predicate_ending_path_matching(
        &self,
        text: &str,
        accepts_predicate: impl Fn(StructuralPos) -> bool,
        accepts_last_ending: impl Fn(StructuralPos) -> bool,
    ) -> bool {
        let mut matched = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                if length != text.len() {
                    return;
                }
                let Some((first, endings)) = positions.split_first() else {
                    return;
                };
                matched |= accepts_predicate(*first)
                    && endings.last().copied().is_some_and(&accepts_last_ending)
                    && endings.iter().all(|position| position.is_ending());
            });
        matched
    }

    #[must_use]
    pub fn has_exact_pronoun_copula_ending_path(&self, text: &str) -> bool {
        let mut matched = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                if length != text.len() {
                    return;
                }
                matched |= positions.len() >= 3
                    && positions[0] == StructuralPos::NP
                    && positions[1] == StructuralPos::VCP
                    && positions[2..].iter().all(|pos| pos.is_ending())
                    && positions
                        .last()
                        .is_some_and(|pos| matches!(*pos, StructuralPos::EC | StructuralPos::EF));
            });
        matched
    }

    #[must_use]
    pub fn has_exact_dependent_copula_ending_path(&self, text: &str) -> bool {
        has_exact_sequence(
            &self.resource,
            text,
            &[StructuralPos::NNB, StructuralPos::VCP, StructuralPos::EF],
        )
    }

    #[must_use]
    pub fn has_exact_lost_span_copula_ending_path(&self, text: &str) -> bool {
        let mut matched = false;
        self.resource
            .common_prefix_analysis_refs(text.as_bytes(), |length, analysis| {
                if length != text.len() {
                    return;
                }
                let positions = analysis.positions();
                let Some(copula_index) =
                    positions.iter().position(|pos| *pos == StructuralPos::VCP)
                else {
                    return;
                };
                matched |= copula_index > 0
                    && positions[..copula_index].iter().all(|pos| pos.is_nominal())
                    && positions[copula_index + 1..]
                        .iter()
                        .all(|pos| pos.is_ending())
                    && matches!(
                        positions.last().copied(),
                        Some(StructuralPos::EC | StructuralPos::EF)
                    )
                    && !analysis
                        .components()
                        .any(|component| component.pos == "VCP");
            });
        matched
    }

    fn supports_predicate_ending_path_with_terminal(
        &self,
        text: &str,
        anchor_len: usize,
        pos: PredicatePos,
        node_limit: usize,
        required_terminal: Option<StructuralPos>,
        allow_complete_anchor: bool,
    ) -> bool {
        if anchor_len == 0
            || if allow_complete_anchor {
                anchor_len > text.len()
            } else {
                anchor_len >= text.len()
            }
            || !text.is_char_boundary(anchor_len)
        {
            return false;
        }
        let mut has_anchor = false;
        let mut complete_anchor = false;
        let mut nodes = 0;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                if length != anchor_len {
                    return;
                }
                nodes += 1;
                let Some((first, endings)) = positions.split_first() else {
                    return;
                };
                if structural_predicate_pos_matches(*first, pos)
                    && endings.iter().all(|ending| ending.is_ending())
                {
                    has_anchor = true;
                    complete_anchor |= length == text.len()
                        && has_required_terminal_ending(endings, required_terminal);
                }
            });
        if !has_anchor || nodes > node_limit {
            return false;
        }
        complete_anchor
            || self.supports_ending_suffix_with_terminal(
                text,
                anchor_len,
                node_limit - nodes,
                required_terminal,
            )
    }

    #[must_use]
    pub fn supports_adnominal_dependent_noun_particle_path(
        &self,
        text: &str,
        anchor_len: usize,
        adnominal_len: usize,
        pos: PredicatePos,
        node_limit: usize,
    ) -> bool {
        if anchor_len == 0
            || anchor_len > adnominal_len
            || adnominal_len >= text.len()
            || !text.is_char_boundary(anchor_len)
            || !text.is_char_boundary(adnominal_len)
        {
            return false;
        }
        self.supports_predicate_ending_path_with_terminal(
            &text[..adnominal_len],
            anchor_len,
            pos,
            node_limit,
            Some(StructuralPos::ETM),
            true,
        ) && complete_dependent_noun_particle_suffix(
            &self.resource,
            &text[adnominal_len..],
            node_limit,
        )
    }

    #[must_use]
    pub fn supports_predicate_ending_particle_path(
        &self,
        text: &str,
        anchor_len: usize,
        ending_len: usize,
        pos: PredicatePos,
        node_limit: usize,
    ) -> bool {
        if anchor_len == 0
            || anchor_len >= ending_len
            || ending_len >= text.len()
            || !text.is_char_boundary(anchor_len)
            || !text.is_char_boundary(ending_len)
        {
            return false;
        }
        self.supports_predicate_ending_path(&text[..ending_len], anchor_len, pos, node_limit)
            && complete_suffix(
                &self.resource,
                &text[ending_len..],
                StructuralPos::is_particle,
            )
    }

    #[must_use]
    pub fn supports_ending_suffix_path(&self, text: &str, start: usize, node_limit: usize) -> bool {
        self.supports_ending_suffix_with_terminal(text, start, node_limit, None)
    }

    fn supports_ending_suffix_with_terminal(
        &self,
        text: &str,
        start: usize,
        node_limit: usize,
        required_terminal: Option<StructuralPos>,
    ) -> bool {
        if start >= text.len() || !text.is_char_boundary(start) {
            return false;
        }
        let mut visited = vec![false; text.len() + 1];
        let mut pending = vec![start];
        let mut nodes = 0;
        while let Some(position) = pending.pop() {
            if nodes > node_limit {
                return false;
            }
            if position == text.len() {
                return true;
            }
            self.resource.common_prefix_positions(
                &text.as_bytes()[position..],
                |length, endings| {
                    if length == 0 || position + length > text.len() {
                        return;
                    }
                    nodes += 1;
                    let end = position + length;
                    if !visited[end]
                        && !endings.is_empty()
                        && if end == text.len() {
                            endings.iter().all(|pos| pos.is_ending())
                                && has_required_terminal_ending(endings, required_terminal)
                        } else {
                            can_append_ending(endings)
                        }
                    {
                        visited[end] = true;
                        pending.push(end);
                    }
                },
            );
        }
        false
    }

    #[must_use]
    pub fn has_exact_ending_surface(&self, text: &str) -> bool {
        let mut supported = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                if length == text.len()
                    && !positions.is_empty()
                    && positions.iter().all(|pos| pos.is_ending())
                {
                    supported = true;
                }
            });
        supported
    }

    #[must_use]
    pub fn has_exact_nominalizing_ending_surface(&self, text: &str) -> bool {
        let mut supported = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                if length == text.len()
                    && !positions.is_empty()
                    && positions.iter().all(|pos| pos.is_ending())
                    && positions.last() == Some(&StructuralPos::ETN)
                {
                    supported = true;
                }
            });
        supported
    }

    /// Returns a bare auxiliary boundary before a suffix, or a complete inflected path.
    #[must_use]
    pub fn auxiliary_splits(&self, text: &str) -> Vec<usize> {
        let mut splits = Vec::new();
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                let Some((first, endings)) = positions.split_first() else {
                    return;
                };
                if *first != StructuralPos::VX || !endings.iter().all(|pos| pos.is_ending()) {
                    return;
                }
                let complete = has_required_terminal_ending(endings, None);
                if (length == text.len() && complete) || (length < text.len() && endings.is_empty())
                {
                    splits.push(length);
                }
            });
        splits.sort_unstable();
        splits.dedup();
        splits
    }

    #[must_use]
    pub fn supports_auxiliary_sequence(&self, text: &str, node_limit: usize) -> bool {
        self.supports_auxiliary_sequence_matching(text, node_limit, |_| true, |_| true)
    }

    #[must_use]
    pub fn has_vowel_auxiliary_inflection(&self, text: &str, host_pos: PredicatePos) -> bool {
        self.has_matching_vowel_auxiliary_inflection(text, host_pos, |_| true, |_| true)
    }

    /// Verifies an auxiliary restricted to a fixed connective surface and optional focus particles.
    #[must_use]
    pub fn has_fixed_vowel_auxiliary_connective(
        &self,
        text: &str,
        particles: &crate::ParticleVerifier,
    ) -> bool {
        FIXED_VOWEL_AUXILIARY_CONNECTIVES.iter().any(|&connective| {
            text.strip_prefix(connective).is_some_and(|tail| {
                tail.is_empty()
                    || (self.has_nominal_focus_particle_tail(tail)
                        && particles
                            .verify_non_nominal_prefix(connective, tail)
                            .consumed_bytes
                            == tail.len())
            })
        })
    }

    #[must_use]
    pub fn has_attached_derived_vowel_auxiliary(
        &self,
        host: &str,
        auxiliary: &str,
        auxiliary_stem: &str,
    ) -> bool {
        host.chars().count() == 2
            && ends_in_vowel_connective_surface(host)
            && [PredicatePos::Verb, PredicatePos::Adjective]
                .into_iter()
                .any(|host_pos| {
                    self.has_derived_predicate_connective_surface(
                        host,
                        PredicatePosSet::one(host_pos),
                    ) && self.has_matching_vowel_auxiliary_inflection(
                        auxiliary,
                        host_pos,
                        |lemma| lemma.strip_suffix('다') == Some(auxiliary_stem),
                        |_| true,
                    )
                })
    }

    #[must_use]
    pub fn has_vowel_connective_compound_head(text: &str) -> bool {
        static FORMS: std::sync::LazyLock<Vec<crate::SurfaceBranchSpec>> =
            std::sync::LazyLock::new(|| {
                VOWEL_CONNECTIVE_COMPOUND_HEADS
                    .iter()
                    .flat_map(|&(lemma, alternation)| {
                        let entry =
                            crate::PredicateEntry::new(lemma, PredicatePos::Verb, alternation);
                        crate::generate_predicate_branches(&entry)
                            .expect("valid dictionary compound head")
                    })
                    .collect()
            });
        matches_predicate_inflection(text, &FORMS)
    }

    /// Verifies the attached result-state auxiliary 있다 (KRDict 62595).
    #[must_use]
    pub fn has_result_state_auxiliary_frame(&self, host: &str, auxiliary: &str) -> bool {
        let connective = |pos| pos == StructuralPos::EC;
        ends_in_vowel_connective_surface(host)
            && self.has_result_state_auxiliary_inflection(auxiliary)
            && (self.has_exact_predicate_connective_path(
                host,
                PredicatePosSet::one(PredicatePos::Verb),
            ) || (host
                .chars()
                .next_back()
                .and_then(decompose_syllable)
                .is_some_and(|last| last.jungseong == JUNG_YEO)
                // With a bare stem entry, we cannot establish whether a longer
                // host is derived and therefore requires a space before 있다.
                && host.chars().count() <= 2
                && replace_last_vowel(host, JUNG_I).is_some_and(|stem| {
                    has_exact_sequence(&self.resource, &stem, &[StructuralPos::VV])
                }))
                || (host.ends_with(['아', '어', '여'])
                    && predicate_inflected_path(
                        &self.resource,
                        host,
                        |pos| pos == StructuralPos::VV,
                        connective,
                    ))
                || (host.chars().count() <= 2
                    && derived_inflected_path(
                        &self.resource,
                        host,
                        |pos| pos == StructuralPos::XSV,
                        connective,
                    )))
    }

    /// Checks the attached auxiliary only when the same range has no adjective component.
    #[must_use]
    pub fn attached_result_state_conflicts_with_adjective(
        &self,
        text: &str,
        anchor: Range<usize>,
    ) -> bool {
        let Some((host, auxiliary)) = text.split_at_checked(anchor.start) else {
            return false;
        };
        !host.is_empty()
            && self.has_result_state_auxiliary_frame(host, auxiliary)
            && !self.has_declared_compound_predicate_component(
                text,
                anchor,
                PredicatePosSet::one(PredicatePos::Adjective),
            )
    }

    fn has_result_state_auxiliary_inflection(&self, text: &str) -> bool {
        let is_result_state = |lemma: &str| lemma == "있다";
        self.has_matching_vowel_auxiliary_inflection(
            text,
            PredicatePos::Verb,
            is_result_state,
            |_| true,
        ) || text.char_indices().skip(1).any(|(split, _)| {
            let (inflection, particle) = text.split_at(split);
            self.has_matching_vowel_auxiliary_inflection(
                inflection,
                PredicatePos::Verb,
                is_result_state,
                |ending| {
                    ending.is_some_and(|rule| {
                        matches!(
                            rule.as_str(),
                            "ending.nominalizer" | "ending.nominalizer-gi"
                        )
                    })
                },
            ) && complete_suffix(&self.resource, particle, StructuralPos::is_particle)
        })
    }

    #[must_use]
    pub fn has_attached_resultative_inflection(&self, text: &str, host_pos: PredicatePos) -> bool {
        self.has_matching_vowel_auxiliary_inflection(
            text,
            host_pos,
            |lemma| lemma == ATTACHED_RESULTATIVE_LEMMA,
            |_| true,
        )
    }

    /// Finds the adjective and attached change-of-state auxiliary (KRDict 77247).
    #[must_use]
    pub fn has_adjective_change_of_state(&self, text: &str) -> bool {
        let connective = |pos| pos == StructuralPos::EC;
        text.char_indices().skip(1).any(|(split, _)| {
            let (host, auxiliary) = text.split_at(split);
            ends_in_vowel_connective_surface(host)
                && crate::predicate::has_complete_resultative_inflection(auxiliary)
                && (predicate_inflected_path(
                    &self.resource,
                    host,
                    |pos| pos == StructuralPos::VA,
                    connective,
                ) || derived_inflected_path(
                    &self.resource,
                    host,
                    |pos| pos == StructuralPos::XSA,
                    connective,
                ))
        })
    }

    #[must_use]
    pub fn has_progressive_or_desiderative_ending(
        &self,
        connective: &str,
        auxiliary: &str,
    ) -> bool {
        if !self.has_matching_vowel_auxiliary_inflection(
            connective,
            PredicatePos::Verb,
            |_| true,
            |ending| ending.is_some_and(|rule| rule.as_str() == "ending.connective-go"),
        ) {
            return false;
        }
        matches_predicate_inflection(auxiliary, go_auxiliary_inflections())
            && self.supports_auxiliary_sequence_matching(
                auxiliary,
                crate::DEFAULT_LATTICE_NODE_LIMIT,
                |_| true,
                |positions| positions.last() == Some(&StructuralPos::EF),
            )
    }

    #[cfg(any(test, feature = "syntax-diagnostics"))]
    #[must_use]
    pub(super) fn has_go_auxiliary_form(&self, text: &str) -> bool {
        matches_predicate_inflection(text, go_auxiliary_inflections())
    }

    #[must_use]
    pub fn has_progressive_auxiliary_inflection(&self, text: &str) -> bool {
        let forms = || {
            go_auxiliary_inflections()
                .iter()
                .filter(|form| form.pos == PredicatePos::AuxiliaryVerb)
        };
        forms().any(|form| matches_predicate_branch(text, form))
            || (PROGRESSIVE_OR_DESIDERATIVE_AUXILIARIES
                .iter()
                .any(|(lemma, pos)| {
                    *pos == PredicatePos::AuxiliaryVerb
                        && text.chars().next() == lemma.chars().next()
                })
                && text.char_indices().skip(2).any(|(split, _)| {
                    let (inflection, particle) = text.split_at(split);
                    super::lexical::has_grammatical_particle_chain(inflection, particle)
                        && forms().any(|form| {
                            matches_predicate_branch_with_ending(inflection, form, |ending| {
                                ending.is_some_and(|rule| {
                                    matches!(
                                        rule.as_str(),
                                        "ending.nominalizer" | "ending.nominalizer-gi"
                                    )
                                })
                            })
                        })
                }))
    }

    fn has_matching_vowel_auxiliary_inflection(
        &self,
        text: &str,
        host_pos: PredicatePos,
        accepts_lemma: impl Fn(&str) -> bool,
        accepts_ending: impl Fn(Option<&crate::RuleId>) -> bool,
    ) -> bool {
        let Some(initial) = text.chars().next() else {
            return false;
        };
        let forms = vowel_auxiliary_inflections();
        let start = forms.partition_point(|entry| entry.form.anchor.chars().next() < Some(initial));
        forms[start..]
            .iter()
            .take_while(|entry| entry.form.anchor.starts_with(initial))
            .any(|VowelAuxiliaryInflection { lemma, host, form }| {
                accepts_lemma(lemma)
                    && host.accepts(host_pos)
                    && (form.anchor.as_ref() != text
                        || !matches!(
                            form.continuation,
                            crate::ContinuationState::Past | crate::ContinuationState::Future
                        ))
                    && matches_predicate_branch_with_ending(text, form, &accepts_ending)
            })
    }

    #[must_use]
    pub fn has_adnominal_auxiliary_tail(
        &self,
        text: &str,
        future: bool,
        present_or_past: bool,
    ) -> bool {
        if !ADNOMINAL_AUXILIARIES
            .iter()
            .any(|(lemma, _, _, _, _)| text.chars().next() == lemma.chars().next())
        {
            return false;
        }
        let forms = auxiliary_inflections();
        (future && matches_predicate_inflection(text, &forms.future))
            || (present_or_past && matches_predicate_inflection(text, &forms.present_or_past))
    }

    #[must_use]
    pub fn supports_auxiliary_with_fused_prefinal(&self, text: &str, node_limit: usize) -> bool {
        self.supports_auxiliary_sequence_matching(
            text,
            node_limit,
            |endings| endings.first() == Some(&StructuralPos::EP),
            |_| true,
        )
    }

    fn supports_auxiliary_sequence_matching(
        &self,
        text: &str,
        node_limit: usize,
        accepts_auxiliary_endings: impl Fn(&[StructuralPos]) -> bool,
        accepts_last_segment: impl Fn(&[StructuralPos]) -> bool,
    ) -> bool {
        if text.is_empty() {
            return false;
        }
        let mut visited = vec![false; text.len() + 1];
        let mut pending = vec![0];
        let mut nodes = 0;
        while let Some(start) = pending.pop() {
            if nodes > node_limit {
                return false;
            }
            if start == text.len() && start > 0 {
                return true;
            }
            self.resource.common_prefix_positions(
                &text.as_bytes()[start..],
                |length, positions| {
                    if length == 0 || start + length > text.len() {
                        return;
                    }
                    nodes += 1;
                    let allowed = if start == 0 {
                        positions.first() == Some(&StructuralPos::VX)
                            && positions[1..].iter().all(|pos| pos.is_ending())
                            && accepts_auxiliary_endings(&positions[1..])
                    } else {
                        positions.iter().all(|pos| pos.is_ending())
                    };
                    if allowed {
                        let end = start + length;
                        if !visited[end] && (end != text.len() || accepts_last_segment(positions)) {
                            visited[end] = true;
                            pending.push(end);
                        }
                    }
                },
            );
        }
        false
    }

    #[must_use]
    pub fn whole_predicate_conflicts(
        &self,
        text: &str,
        anchor_len: usize,
        pos: PredicatePos,
    ) -> bool {
        self.whole_predicate_conflicts_at(text, 0..anchor_len, pos)
    }

    #[must_use]
    pub fn whole_predicate_conflicts_at(
        &self,
        text: &str,
        anchor: Range<usize>,
        pos: PredicatePos,
    ) -> bool {
        self.whole_predicate_conflicts_matching(text, anchor, pos, |_| true)
    }

    #[must_use]
    pub fn whole_predicate_conflicts_without_auxiliary(
        &self,
        text: &str,
        anchor_len: usize,
        pos: PredicatePos,
    ) -> bool {
        self.whole_predicate_conflicts_matching(text, 0..anchor_len, pos, |positions| {
            !is_attached_auxiliary_whole_path(positions)
        })
    }

    fn whole_predicate_conflicts_matching(
        &self,
        text: &str,
        anchor: Range<usize>,
        pos: PredicatePos,
        competes: impl Fn(&[StructuralPos]) -> bool,
    ) -> bool {
        if anchor.is_empty()
            || anchor.end > text.len()
            || !text.is_char_boundary(anchor.start)
            || !text.is_char_boundary(anchor.end)
        {
            return false;
        }
        let mut whole_predicate = false;
        let mut aligned_query_stem = false;
        self.resource
            .common_prefix_analysis_refs(text.as_bytes(), |length, analysis| {
                if length != text.len() {
                    return;
                }
                let Some(first) = analysis.positions().first() else {
                    return;
                };
                if !first.is_predicate() {
                    return;
                }
                whole_predicate |= competes(analysis.positions());
                aligned_query_stem |= analysis.components().any(|component| {
                    component.span == anchor && predicate_pos_matches(component.pos, pos)
                });
            });
        whole_predicate && !aligned_query_stem
    }

    #[must_use]
    pub fn has_declared_compound_predicate_component(
        &self,
        text: &str,
        anchor: Range<usize>,
        source_positions: PredicatePosSet,
    ) -> bool {
        let mut aligned = false;
        self.resource
            .common_prefix_analysis_refs(text.as_bytes(), |length, analysis| {
                if aligned
                    || length < anchor.end
                    || compound_predicate_pos(analysis.positions()).is_none()
                {
                    return;
                }
                aligned = analysis.components().any(|component| {
                    component.span == anchor
                        && source_positions
                            .iter()
                            .any(|pos| predicate_pos_matches(component.pos, pos))
                });
            });
        aligned
    }

    #[must_use]
    pub fn has_source_aligned_compound_predicate_component(
        &self,
        text: &str,
        anchor: Range<usize>,
        source_positions: PredicatePosSet,
        node_limit: usize,
    ) -> bool {
        self.source_aligned_compound_predicate_component(text, anchor, source_positions, node_limit)
            .unwrap_or(false)
    }

    fn source_aligned_compound_predicate_component(
        &self,
        text: &str,
        anchor: Range<usize>,
        source_positions: PredicatePosSet,
        node_limit: usize,
    ) -> Result<bool, ConstraintUnavailable> {
        if anchor.is_empty()
            || anchor.start == 0
            || anchor.end > text.len()
            || !text.is_char_boundary(anchor.start)
            || !text.is_char_boundary(anchor.end)
        {
            return Err(ConstraintUnavailable::InvalidSpans);
        }
        let graph = EdgeGraph::collect(&self.resource, text, node_limit)?;
        let facts = CommonPathFacts::collect(text, &graph);
        let components = compound_predicate_components(
            text.len(),
            &graph,
            &facts.predicate_boundaries,
            &facts.terminal_ending_positions,
        );
        Ok(supports_compound_predicate_component(
            &components,
            &anchor,
            |component_pos| {
                source_positions
                    .iter()
                    .any(|pos| predicate_pos_matches(component_pos.as_str(), pos))
            },
            || {
                // A whole edge itself completes the path from the first byte to the last.
                graph.starting_at(0).iter().any(|edge| {
                    if edge.span.end != text.len() {
                        return false;
                    }
                    let mut positions = graph
                        .positions(edge)
                        .iter()
                        .filter_map(|pos| pos.fine_pos());
                    matches!(
                        positions.next(),
                        Some(DataFinePos::Mm | DataFinePos::Mag | DataFinePos::Maj)
                    ) && positions.next().is_none()
                })
            },
        ))
    }

    /// Checks a predicate start strictly inside the first verified case particle.
    #[must_use]
    pub fn predicate_starts_inside_case_particle(
        &self,
        text: &str,
        anchor: Range<usize>,
        source_positions: PredicatePosSet,
        particles: &crate::ParticleVerifier,
    ) -> bool {
        let Some(prefix) = text.get(..anchor.start) else {
            return false;
        };
        let Some(stem) = text.get(..anchor.end) else {
            return false;
        };
        if anchor.is_empty() || source_positions == PredicatePosSet::EMPTY {
            return false;
        }
        let overlaps_particle = prefix.char_indices().skip(1).any(|(start, _)| {
            let (host, following) = text.split_at(start);
            particles.has_initial_case_crossing(host, following, anchor.start - start)
                && complete_nominal_host(&self.resource, host)
        });
        overlaps_particle
            && !complete_connective_path(&self.resource, prefix)
            && !self.has_exact_non_copula_predicate_surface(stem)
            && !self.has_declared_compound_predicate_component(text, anchor, source_positions)
    }

    /// Checks an attached predicate after a source-attested present declarative.
    #[must_use]
    pub fn predicate_follows_present_declarative(
        &self,
        text: &str,
        anchor: Range<usize>,
        source_positions: PredicatePosSet,
    ) -> bool {
        let (Some(prefix), Some(stem)) = (text.get(..anchor.start), text.get(..anchor.end)) else {
            return false;
        };
        if !prefix
            .strip_suffix('다')
            .and_then(|host| host.chars().next_back())
            .and_then(decompose_syllable)
            .is_some_and(|host| host.jongseong == crate::hangul::JONG_NIEUN)
        {
            return false;
        }
        let mut terminal = false;
        let mut open = false;
        self.resource
            .common_prefix_positions(prefix.as_bytes(), |end, positions| {
                if end != prefix.len() {
                    return;
                }
                let [first, endings @ ..] = positions else {
                    return;
                };
                if !matches!(
                    *first,
                    StructuralPos::VV | StructuralPos::VA | StructuralPos::VX | StructuralPos::XSV
                ) || !endings.iter().all(|pos| pos.is_ending())
                {
                    return;
                }
                terminal |= endings.last() == Some(&StructuralPos::EF);
                open |= endings.is_empty() || endings.last() == Some(&StructuralPos::EC);
            });
        terminal
            && !open
            && !self.has_exact_non_copula_predicate_surface(stem)
            && !self.has_declared_compound_predicate_component(text, anchor, source_positions)
    }

    /// Checks for a complete predicate crossing an unlicensed fused boundary.
    #[must_use]
    pub fn predicate_crosses_unfusible_connective(
        &self,
        text: &str,
        anchor: Range<usize>,
        source_positions: PredicatePosSet,
        node_limit: usize,
    ) -> bool {
        if !text
            .get(..anchor.start)
            .is_some_and(is_unfusible_connective_syllable)
            || anchor.is_empty()
            || !text.is_char_boundary(anchor.end)
            || source_positions == PredicatePosSet::EMPTY
        {
            return false;
        }
        let mut unaligned_connective = false;
        let mut aligned_connective = false;
        let mut aligned_predicate = false;
        let mut crossing = false;
        self.resource
            .common_prefix_analysis_refs(text.as_bytes(), |length, analysis| {
                let positions = analysis.positions();
                if length == anchor.start
                    && matches!(
                        positions,
                        [StructuralPos::VV | StructuralPos::VA, StructuralPos::EC]
                    )
                {
                    if analysis.components().any(|component| component.pos == "EC") {
                        aligned_connective = true;
                    } else {
                        unaligned_connective = true;
                    }
                }
                if length < anchor.end {
                    return;
                }
                let Some((head, endings)) = positions.split_first() else {
                    return;
                };
                if head.is_predicate()
                    && complete_inflected_ending(&self.resource, text, length, endings, |last| {
                        matches!(last, StructuralPos::EC | StructuralPos::EF)
                    })
                {
                    crossing = true;
                    aligned_predicate |= analysis.components().any(|component| {
                        component.span == anchor
                            && source_positions
                                .iter()
                                .any(|pos| predicate_pos_matches(component.pos, pos))
                    });
                }
            });
        crossing
            && unaligned_connective
            && !aligned_connective
            && !aligned_predicate
            && self.source_aligned_compound_predicate_component(
                text,
                anchor,
                source_positions,
                node_limit,
            ) == Ok(false)
    }

    /// Checks the POS of an aligned predicate tail in a nominal-led lexical compound.
    #[must_use]
    pub fn conflicts_with_declared_nominal_predicate_tail(
        &self,
        text: &str,
        anchor: Range<usize>,
        source_positions: PredicatePosSet,
        node_limit: usize,
    ) -> bool {
        let Some((stem, ending)) = text.split_at_checked(anchor.end) else {
            return false;
        };
        if anchor.start == 0
            || anchor.is_empty()
            || ending.is_empty()
            || source_positions == PredicatePosSet::EMPTY
        {
            return false;
        }
        let mut incompatible = false;
        let mut compatible = false;
        self.resource
            .common_prefix_analysis_refs(stem.as_bytes(), |length, analysis| {
                if length != stem.len()
                    || !analysis.positions().iter().any(|pos| pos.is_predicate())
                {
                    return;
                }
                compatible |= analysis.positions().iter().any(|pos| {
                    source_positions
                        .iter()
                        .any(|source| structural_predicate_pos_matches(*pos, source))
                });
                let mut components = analysis.components();
                let Some(first) = components.next() else {
                    return;
                };
                let Some(last) = components.last() else {
                    return;
                };
                if first.span.start == 0
                    && DataFinePos::parse(first.pos).is_some_and(DataFinePos::is_nominal)
                    && last.span == anchor
                    && DataFinePos::parse(last.pos).is_some_and(DataFinePos::is_predicate)
                {
                    let matches = source_positions
                        .iter()
                        .any(|pos| predicate_pos_matches(last.pos, pos));
                    compatible |= matches;
                    incompatible |= !matches;
                }
            });
        incompatible
            && !compatible
            && complete_suffix(&self.resource, ending, StructuralPos::is_ending)
            && self.source_aligned_compound_predicate_component(
                text,
                anchor,
                source_positions,
                node_limit,
            ) == Ok(false)
    }

    #[must_use]
    pub fn has_attached_auxiliary_whole_path(&self, text: &str) -> bool {
        let mut supported = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                if length == text.len() {
                    supported |= is_attached_auxiliary_whole_path(positions);
                }
            });
        supported
    }

    /// Checks whether an attested host crosses an internal predicate stem before a vowel auxiliary.
    #[must_use]
    pub fn has_crossing_vowel_auxiliary_host(
        &self,
        text: &str,
        anchor: Range<usize>,
        source_positions: PredicatePosSet,
        node_limit: usize,
    ) -> bool {
        let Some(prefix) = text.get(..anchor.start) else {
            return false;
        };
        if self.has_complete_connective_path(prefix)
            || self.has_complete_nominal_surface(prefix)
            || self.has_whole_modifier(prefix)
            || self.has_source_nominal_prefix(prefix)
        {
            return false;
        }
        let Some(following) = text.get(anchor.end..) else {
            return false;
        };
        following.char_indices().any(|(offset, _)| {
            let (host, auxiliary) = text.split_at(anchor.end + offset);
            ends_in_vowel_connective_surface(host)
                && [PredicatePos::Verb, PredicatePos::Adjective]
                    .into_iter()
                    .any(|pos| {
                        predicate_inflected_path(
                            &self.resource,
                            host,
                            |head| structural_predicate_pos_matches(head, pos),
                            |ending| ending == StructuralPos::EC,
                        ) && self.has_vowel_auxiliary_inflection(auxiliary, pos)
                    })
        }) && self.source_aligned_compound_predicate_component(
            text,
            anchor,
            source_positions,
            node_limit,
        ) == Ok(false)
    }

    #[must_use]
    pub fn has_unambiguous_predicate_surface(
        &self,
        text: &str,
        source_positions: PredicatePosSet,
    ) -> bool {
        let mut found = false;
        let mut conflicting = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                if length != text.len() {
                    return;
                }
                let compatible = positions.split_first().is_some_and(|(first, endings)| {
                    source_positions
                        .iter()
                        .any(|pos| structural_predicate_pos_matches(*first, pos))
                        && endings.iter().all(|pos| pos.is_ending())
                });
                let predicate_only = positions.split_first().is_some_and(|(first, endings)| {
                    first.is_predicate() && endings.iter().all(|pos| pos.is_ending())
                });
                found |= compatible;
                conflicting |= !predicate_only;
            });
        found && !conflicting
    }

    #[must_use]
    pub fn has_derived_predicate_connective_surface(
        &self,
        text: &str,
        source_positions: PredicatePosSet,
    ) -> bool {
        let mut found = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, root| {
                if length >= text.len() || !matches!(root, [StructuralPos::NNG | StructuralPos::XR])
                {
                    return;
                }
                let tail = &text[length..];
                found |= (source_positions.contains(PredicatePos::Verb)
                    && has_exact_sequence(
                        &self.resource,
                        tail,
                        &[StructuralPos::XSV, StructuralPos::EC],
                    ))
                    || (source_positions.contains(PredicatePos::Adjective)
                        && has_exact_sequence(
                            &self.resource,
                            tail,
                            &[StructuralPos::XSA, StructuralPos::EC],
                        ));
            });
        found
    }

    /// Verifies a nominal-led derivation across the end of a partial connective or nominalization.
    #[must_use]
    pub fn has_derivational_ha_after_connective(
        &self,
        text: &str,
        core_end: usize,
        ending_end: usize,
        source_positions: PredicatePosSet,
    ) -> bool {
        let Some((host, tail)) = text.split_at_checked(ending_end) else {
            return false;
        };
        if core_end >= ending_end
            || !has_exact_sequence(&self.resource, host, &[StructuralPos::NNG])
                && !has_exact_sequence(&self.resource, host, &[StructuralPos::XR])
            || !self.has_inflected_derivational_suffix(tail, ['하', '해'])
        {
            return false;
        }
        let mut compound = false;
        self.resource
            .common_prefix_analysis_refs(text.as_bytes(), |length, analysis| {
                if length <= ending_end || compound_predicate_pos(analysis.positions()).is_none() {
                    return;
                }
                compound |= analysis.components().any(|part| {
                    part.span == (0..core_end)
                        && source_positions
                            .iter()
                            .any(|pos| predicate_pos_matches(part.pos, pos))
                });
            });
        !compound
    }

    #[must_use]
    pub fn has_conflicting_derived_ha_suffix(
        &self,
        text: &str,
        anchor: Range<usize>,
        source_positions: PredicatePosSet,
    ) -> bool {
        let Some((host, suffix)) = text.split_at_checked(anchor.start) else {
            return false;
        };
        if !self.has_inflected_derivational_suffix(suffix, ['하', '해']) {
            return false;
        }
        let mut derived_root = false;
        let mut aligned_compound_predicate = false;
        self.resource
            .common_prefix_analysis_refs(text.as_bytes(), |length, analysis| {
                if length == anchor.start {
                    derived_root |= matches!(
                        analysis.positions(),
                        [StructuralPos::NNG | StructuralPos::XR]
                    );
                }
                if length != text.len() {
                    return;
                }
                aligned_compound_predicate |= compound_predicate_pos(analysis.positions())
                    .is_some_and(|pos| {
                        source_positions
                            .iter()
                            .any(|source| predicate_pos_matches(pos.as_str(), source))
                            && analysis.components().any(|component| {
                                component.span == anchor && component.pos == pos.as_str()
                            })
                    });
            });
        derived_root
            && !aligned_compound_predicate
            && !(host.ends_with("하여") && complete_connective_path(&self.resource, host))
    }

    /// Validates the derivational suffix -되- after a nominal or a root (KRDict 74902).
    #[must_use]
    pub fn has_conflicting_doeda_suffix(&self, text: &str, anchor: Range<usize>) -> bool {
        let Some((host, suffix)) = text.split_at_checked(anchor.start) else {
            return false;
        };
        let licenses_independent_verb = host.ends_with(['게', '면'])
            || host
                .strip_suffix(['도', '야'])
                .is_some_and(ends_in_vowel_connective_surface);
        if DOEDA_HOSTS.binary_search(&host).is_err()
            || !self.has_inflected_derivational_suffix(suffix, ['되', '돼'])
            || (licenses_independent_verb
                && host
                    .char_indices()
                    .any(|(start, _)| complete_connective_path(&self.resource, &host[start..])))
        {
            return false;
        }
        !self.has_declared_compound_predicate_component(
            text,
            anchor,
            PredicatePosSet::one(PredicatePos::Verb),
        )
    }

    /// Checks whether an internal -되 ending would split an attested -되- derivation.
    #[must_use]
    pub fn connective_splits_doeda_suffix(
        &self,
        text: &str,
        core: Range<usize>,
        connective_end: usize,
        source_positions: PredicatePosSet,
    ) -> bool {
        let Some((through_ending, following)) = text.split_at_checked(connective_end) else {
            return false;
        };
        let Some(host) = through_ending.strip_suffix('되') else {
            return false;
        };
        let stem = host.len()..connective_end;
        if core.start == 0
            || core.end > stem.start
            || DOEDA_HOSTS.binary_search(&host).is_err()
            || self.has_declared_compound_predicate_component(text, core, source_positions)
        {
            return false;
        }
        following
            .char_indices()
            .skip(1)
            .map(|(end, _)| end)
            .chain(std::iter::once(following.len()))
            .any(|end| {
                end != 0
                    && self.has_inflected_derivational_suffix(
                        &text[stem.start..connective_end + end],
                        ['되', '돼'],
                    )
            })
    }

    fn has_inflected_derivational_suffix(&self, tail: &str, stem_forms: [char; 2]) -> bool {
        if !tail.chars().next().is_some_and(|initial| {
            crate::hangul::replace_final(initial, crate::hangul::JONG_NONE)
                .is_some_and(|base| stem_forms.contains(&base))
        }) {
            return false;
        }
        let mut found = false;
        self.resource
            .common_prefix_positions(tail.as_bytes(), |end, positions| {
                let [
                    derivation @ (StructuralPos::XSV | StructuralPos::XSA),
                    endings @ ..,
                ] = positions
                else {
                    return;
                };
                if endings.is_empty()
                    && !stem_forms
                        .iter()
                        .any(|stem| end == stem.len_utf8() && tail.starts_with(*stem))
                {
                    return;
                }
                if found {
                    return;
                }
                let remaining = &tail[end..];
                found = complete_inflected_ending(&self.resource, tail, end, endings, |pos| {
                    matches!(
                        pos,
                        StructuralPos::EF
                            | StructuralPos::EC
                            | StructuralPos::ETM
                            | StructuralPos::ETN
                    )
                }) || remaining.char_indices().any(|(split, _)| {
                    let particles = &remaining[split..];
                    complete_inflected_ending(
                        &self.resource,
                        &tail[..end + split],
                        end,
                        endings,
                        |pos| pos == StructuralPos::ETN,
                    ) && complete_suffix(&self.resource, particles, StructuralPos::is_particle)
                }) || (*derivation == StructuralPos::XSV
                    && remaining.char_indices().any(|(split, _)| {
                        let auxiliary = &remaining[split..];
                        tail[..end + split].ends_with('고')
                            && complete_inflected_ending(
                                &self.resource,
                                &tail[..end + split],
                                end,
                                endings,
                                |pos| pos == StructuralPos::EC,
                            )
                            && self.has_progressive_auxiliary_inflection(auxiliary)
                    }));
            });
        found
    }

    #[must_use]
    pub fn has_extended_predicate_prefix_path(
        &self,
        text: &str,
        core_len: usize,
        source_positions: PredicatePosSet,
        node_limit: usize,
    ) -> bool {
        if core_len >= text.len() || !text.is_char_boundary(core_len) {
            return false;
        }
        let mut prefix_ends = Vec::new();
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                if length > core_len
                    && length < text.len()
                    && positions.first().is_some_and(|actual| {
                        positions.len() == 1
                            && source_positions
                                .iter()
                                .any(|pos| structural_predicate_pos_matches(*actual, pos))
                    })
                {
                    prefix_ends.push(length);
                }
            });
        prefix_ends
            .into_iter()
            .any(|end| self.supports_ending_suffix_path(text, end, node_limit))
    }

    #[must_use]
    pub fn has_unambiguous_attached_auxiliary_whole_path(&self, text: &str) -> bool {
        let mut found = false;
        let mut conflicting = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                if length != text.len() {
                    return;
                }
                let compatible = is_attached_auxiliary_whole_path(positions);
                found |= compatible;
                conflicting |= !compatible;
            });
        found && !conflicting
    }

    #[must_use]
    pub fn has_complete_attached_auxiliary_path(&self, text: &str, node_limit: usize) -> bool {
        EdgeGraph::collect(&self.resource, text, node_limit)
            .is_ok_and(|graph| has_complete_attached_auxiliary_path(text.len(), &graph))
    }

    #[must_use]
    pub fn has_nominalized_attached_auxiliary_path(&self, text: &str, node_limit: usize) -> bool {
        EdgeGraph::collect(&self.resource, text, node_limit).is_ok_and(|graph| {
            crate::structure::paths::predicate::has_attached_auxiliary_path_ending_in(
                text.len(),
                &graph,
                |pos| pos == StructuralPos::ETN,
            )
        })
    }

    #[must_use]
    pub fn has_complete_nominal_surface(&self, text: &str) -> bool {
        !text.is_empty() && complete_nominal_host(&self.resource, text)
    }

    #[must_use]
    pub fn has_exact_nominal_surface(&self, text: &str) -> bool {
        has_exact_fine_pos(&self.resource, text, DataFinePos::is_nominal)
    }

    #[must_use]
    pub fn has_exact_common_noun_surface(&self, text: &str) -> bool {
        has_exact_fine_pos(&self.resource, text, |pos| pos == DataFinePos::Nng)
    }

    #[must_use]
    pub fn has_exact_independent_nominal_surface(&self, text: &str) -> bool {
        has_exact_fine_pos(&self.resource, text, |pos| {
            matches!(
                pos,
                DataFinePos::Nng | DataFinePos::Nnp | DataFinePos::Np | DataFinePos::Nr
            )
        })
    }

    #[must_use]
    pub fn has_exact_dependent_noun_surface(&self, text: &str) -> bool {
        has_exact_sequence(&self.resource, text, &[StructuralPos::NNB])
    }

    #[must_use]
    pub fn has_polite_nominal_reply(&self, previous: &str, host: &str, pos: DataFinePos) -> bool {
        pos.is_nominal()
            && self.has_whole_determiner(previous)
            && !has_exact_fine_pos(&self.resource, previous, |pos| {
                matches!(pos, DataFinePos::Mag | DataFinePos::Maj)
            })
            && has_exact_fine_pos(&self.resource, host, |candidate| candidate == pos)
            && has_exact_sequence(&self.resource, "요", &[StructuralPos::JX])
    }

    #[must_use]
    pub fn has_adnominal_dependent_noun(&self, previous: &str, text: &str) -> bool {
        has_exact_sequence(&self.resource, text, &[StructuralPos::NNB])
            && (super::lexical::complete_predicate_adnominal_path(&self.resource, previous)
                || super::lexical::complete_derived_adnominal_path(&self.resource, previous))
    }

    #[must_use]
    pub fn has_dependent_noun_particle_contraction(
        &self,
        previous: &str,
        text: &str,
        object: bool,
        node_limit: usize,
    ) -> bool {
        let particle = if object {
            StructuralPos::JKO
        } else {
            StructuralPos::JX
        };
        has_exact_sequence(&self.resource, text, &[StructuralPos::NNB, particle])
            && (super::lexical::complete_predicate_adnominal_path(&self.resource, previous)
                || super::lexical::complete_derived_adnominal_path(&self.resource, previous)
                || EdgeGraph::collect(&self.resource, previous, node_limit).is_ok_and(|graph| {
                    crate::structure::paths::predicate::has_attached_auxiliary_path_ending_in(
                        previous.len(),
                        &graph,
                        |pos| pos == StructuralPos::ETM,
                    )
                }))
    }

    #[must_use]
    pub fn has_compound_noun_surface(&self, text: &str) -> bool {
        if text.chars().take(4).count() < 4 {
            return false;
        }
        let mut reachable = vec![false; text.len() + 1];
        reachable[0] = true;
        for (start, _) in text.char_indices() {
            if !reachable[start] {
                continue;
            }
            self.resource.common_prefix_positions(
                &text.as_bytes()[start..],
                |length, positions| {
                    let end = start + length;
                    if length == text.len()
                        || !matches!(positions, [StructuralPos::NNG | StructuralPos::NNP])
                    {
                        return;
                    }
                    if let Some(noun) = text.get(start..end)
                        && noun.chars().nth(1).is_some()
                        && !self.has_exact_action_predicate_surface(noun)
                    {
                        reachable[end] = true;
                    }
                },
            );
        }
        reachable[text.len()]
    }

    #[must_use]
    pub fn has_final_copula_after_nominal(&self, text: &str) -> bool {
        self.has_final_copula_after(text, |host| self.has_complete_nominal_surface(host))
    }

    fn has_final_copula_after(&self, text: &str, accepts_host: impl Fn(&str) -> bool) -> bool {
        text.char_indices().skip(1).any(|(split, initial)| {
            (initial == '이' || crate::drop_final(initial) == Some('이'))
                && (&text[split..] == "이다"
                    || self.has_exact_predicate_ending_path_matching(
                        &text[split..],
                        |pos| pos == StructuralPos::VCP,
                        |ending| ending == StructuralPos::EF,
                    ))
                && accepts_host(&text[..split])
        })
    }

    #[must_use]
    pub fn has_nominal_oblique(&self, text: &str) -> bool {
        text.char_indices().skip(1).any(|(split, _)| {
            has_exact_sequence(&self.resource, &text[split..], &[StructuralPos::JKB])
                && self.has_complete_nominal_surface(&text[..split])
        })
    }

    #[must_use]
    pub fn has_derived_ha_past(&self, host: &str, ending: &str) -> bool {
        let Some(noun) = host.strip_suffix('하') else {
            return false;
        };
        let Some(tail) = ending.strip_prefix('였').filter(|tail| !tail.is_empty()) else {
            return false;
        };
        !self.has_exact_nominal_surface(host)
            && self.has_complete_nominal_surface(noun)
            && has_exact_sequence(&self.resource, "하", &[StructuralPos::XSV])
            && has_exact_sequence(&self.resource, "였", &[StructuralPos::EP])
            && complete_suffix(&self.resource, tail, StructuralPos::is_ending)
    }

    #[must_use]
    pub fn has_nominal_genitive_surface(&self, text: &str) -> bool {
        text.strip_suffix('의').is_some_and(|host| {
            !self.has_exact_nominal_surface(text) && self.has_complete_nominal_surface(host)
        })
    }

    #[must_use]
    pub fn has_pronominal_genitive_surface(&self, text: &str) -> bool {
        has_exact_sequence(
            &self.resource,
            text,
            &[StructuralPos::NP, StructuralPos::JKG],
        )
    }

    #[must_use]
    pub fn has_joined_nominal_modifier(&self, modifier: &str, head: &str, whole: &str) -> bool {
        (self.has_nominal_genitive_surface(modifier)
            || super::lexical::complete_predicate_adnominal_path(&self.resource, modifier)
            || super::lexical::complete_derived_adnominal_path(&self.resource, modifier))
            && self.has_independent_nominal_head(head)
            && !self.has_exact_nominal_surface(whole)
            && !self.has_whole_modifier(whole)
    }

    #[must_use]
    pub fn has_derived_predicate_adnominal_surface(&self, text: &str) -> bool {
        super::lexical::complete_derived_adnominal_path(&self.resource, text)
    }

    #[must_use]
    pub fn has_nominal_with_optional_particles(&self, text: &str) -> bool {
        self.has_complete_nominal_surface(text)
            || complete_nominal_particle_host(&self.resource, text).is_some()
    }

    #[must_use]
    pub fn has_attested_nominal_with_verified_particles(&self, text: &str) -> bool {
        self.has_exact_nominal_surface(text)
            || text.char_indices().skip(1).any(|(split, _)| {
                let (host, particles) = text.split_at(split);
                self.has_exact_nominal_surface(host)
                    && has_grammatical_particle_chain(host, particles)
            })
    }

    #[must_use]
    pub fn has_exact_noun_with_optional_particles(&self, text: &str) -> bool {
        let mut matched = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |len, positions| {
                if matches!(
                    positions,
                    [StructuralPos::NNG | StructuralPos::NNP | StructuralPos::NNBC]
                ) && (len == text.len()
                    || complete_suffix(&self.resource, &text[len..], StructuralPos::is_particle))
                {
                    matched = true;
                }
            });
        matched
    }

    #[must_use]
    pub fn has_explicit_copula_after_nominal(&self, text: &str) -> bool {
        text.char_indices().skip(1).any(|(split, initial)| {
            crate::drop_final(initial).unwrap_or(initial) == '이'
                && text[..split]
                    .chars()
                    .next_back()
                    .is_some_and(|last| verify_copula_surface_after_nominal(last, &text[split..]))
                && self.has_complete_nominal_surface(&text[..split])
        })
    }

    #[must_use]
    pub fn has_reduced_copula_after_nominal(&self, text: &str) -> bool {
        !self.has_exact_nominal_surface(text)
            && !self.has_independent_final_predicate(text)
            && text.char_indices().skip(1).any(|(split, _)| {
                let (host, ending) = text.split_at(split);
                host.chars().next_back().is_some_and(|last| {
                    if ending == "다" {
                        crate::decompose_syllable(last)
                            .is_some_and(|syllable| syllable.jongseong == 0)
                    } else {
                        crate::is_omitted_copula_ending(ending)
                            && verify_copula_surface_after_nominal(last, ending)
                    }
                }) && self.has_exact_nominal_surface(host)
            })
    }

    #[must_use]
    pub fn has_scope_nominal_host(&self, text: &str) -> bool {
        if self.has_exact_nominal_surface(text) {
            return true;
        }
        self.has_complete_nominal_surface(text)
            && !self.has_whole_modifier(text)
            && !self.has_derived_predicate_connective_surface(
                text,
                PredicatePosSet::one(PredicatePos::Verb)
                    | PredicatePosSet::one(PredicatePos::Adjective),
            )
            && !complete_ha_predicate_path(&self.resource, text)
            && !self.has_scope_competing_connective(text)
            && !self.has_object_marked_nominal(text)
            && !self.has_subject_marked_nominal(text)
            && !text.strip_suffix(['은', '는']).is_some_and(|host| {
                self.has_complete_nominal_surface(host)
                    && host.chars().next_back().is_some_and(|last| {
                        crate::drop_final(last).is_some() == text.ends_with('은')
                    })
            })
            && (self.has_unambiguous_proper_name_surface(text) || !self.has_nominal_oblique(text))
    }

    #[must_use]
    pub fn has_scope_dependent_noun(&self, text: &str) -> bool {
        SCOPE_DEPENDENT_NOUNS.contains(&text)
            && has_exact_sequence(&self.resource, text, &[StructuralPos::NNB])
    }

    pub fn has_scope_competing_connective(&self, text: &str) -> bool {
        text.char_indices().any(|(start, _)| {
                let mut complete = false;
                self.resource.common_prefix_positions(&text.as_bytes()[start..], |length, positions| {
                    if start + length != text.len() {
                        return;
                    }
                    complete |= if start == 0 {
                        matches!(positions, [predicate, middle @ .., StructuralPos::EC]
                            if predicate.is_predicate_tag() && middle.iter().all(|pos| pos.is_ending()))
                    } else {
                        matches!(positions, [middle @ .., StructuralPos::EC] if middle.iter().all(|pos| pos.is_ending()))
                            && exact_analysis_starts_with_pos(&self.resource, &text[..start], StructuralPos::is_predicate_tag)
                            || matches!(positions, [StructuralPos::VCP, middle @ .., StructuralPos::EC]
                                if middle.iter().all(|pos| pos.is_ending()))
                                && self.has_nominal_with_optional_particles(&text[..start])
                    };
                });
                complete
        })
    }

    #[must_use]
    pub fn has_competing_nominal_after_connective(
        &self,
        text: &str,
        connective_end: usize,
    ) -> bool {
        text.char_indices().any(|(split, _)| {
            split > connective_end
                && self.has_exact_nominal_surface(&text[..split])
                && self.has_nominal_with_optional_particles(&text[split..])
        }) || self.has_exact_nominal_surface(text)
    }

    #[must_use]
    pub fn has_independent_nominal_head(&self, text: &str) -> bool {
        if self.has_complete_nominal_surface(text) {
            return !has_exact_sequence(&self.resource, text, &[StructuralPos::NNB]);
        }
        complete_nominal_particle_host(&self.resource, text).is_some_and(|span| {
            !has_exact_sequence(&self.resource, &text[span], &[StructuralPos::NNB])
        })
    }

    #[must_use]
    pub fn has_inflected_counted_unit(&self, previous: &str, text: &str) -> bool {
        text.strip_suffix("째")
            .is_some_and(|unit| self.has_counted_unit_frame(previous, unit))
            || complete_nominal_particle_host(&self.resource, text)
                .is_some_and(|host| self.has_counted_unit_frame(previous, &text[host]))
            || self.has_counted_unit_frame(previous, text)
    }

    #[must_use]
    pub fn has_standalone_counted_unit(&self, count: &str, unit: &str) -> bool {
        self.is_counter_quantity(count) && self.has_exact_counter(unit)
    }

    #[must_use]
    pub fn has_counted_unit_with_copula(&self, count: &str, text: &str) -> bool {
        self.is_counter_quantity(count)
            && text.char_indices().skip(1).any(|(split, _)| {
                let (unit, ending) = text.split_at(split);
                self.has_exact_counter(unit)
                    && unit
                        .chars()
                        .next_back()
                        .is_some_and(|last| verify_copula_surface_after_nominal(last, ending))
            })
    }

    fn is_counter_quantity(&self, count: &str) -> bool {
        UNSPECIFIED_COUNTER_QUANTITIES.contains(&count)
            || INDEFINITE_COUNTER_QUANTITIES.contains(&count)
            || self.has_measure_count(count)
            || count
                .strip_suffix(APPROXIMATE_CARDINAL_SUFFIX)
                .is_some_and(|cardinal| {
                    (!cardinal.is_empty() && cardinal.bytes().all(|byte| byte.is_ascii_digit()))
                        || Self::is_mixed_cardinal(cardinal)
                        || has_exact_fine_pos(&self.resource, cardinal, |pos| {
                            pos == DataFinePos::Nr
                        })
                })
    }

    #[must_use]
    pub fn starts_with_quantity_approximation_suffix(text: &str) -> bool {
        quantity_approximation_prefix(text).is_some()
    }

    #[must_use]
    pub fn is_quantity_approximation_suffix(text: &str) -> bool {
        QUANTITY_APPROXIMATION_SUFFIXES.contains(&text)
    }

    #[must_use]
    pub fn has_complete_quantity_approximation(tail: &str) -> bool {
        quantity_approximation_prefix(tail).is_some_and(|suffix| {
            let particles = &tail[suffix.len()..];
            particles.is_empty() || has_grammatical_particle_chain(suffix, particles)
        })
    }

    #[must_use]
    pub fn has_counted_unit_approximation(&self, unit: &str, tail: &str, count: &str) -> bool {
        self.is_counted_approximation_unit(unit, count)
            && Self::has_complete_quantity_approximation(tail)
    }

    #[must_use]
    pub fn has_counted_quantity_approximation(
        &self,
        host: &str,
        tail: &str,
        previous: Option<&str>,
    ) -> bool {
        Self::has_complete_quantity_approximation(tail)
            && ((!host.is_empty() && host.bytes().all(|byte| byte.is_ascii_digit()))
                || Self::is_mixed_cardinal(host)
                || has_exact_fine_pos(&self.resource, host, |pos| pos == DataFinePos::Nr)
                || previous.is_some_and(|count| self.is_counted_approximation_unit(host, count))
                || host.char_indices().skip(1).any(|(split, _)| {
                    self.is_counted_approximation_unit(&host[split..], &host[..split])
                }))
    }

    fn is_counted_approximation_unit(&self, unit: &str, count: &str) -> bool {
        self.has_exact_counter(unit)
            && (self.is_counter_quantity(count) || Self::is_mixed_cardinal(count))
    }

    #[must_use]
    pub fn currency_counter_suffix(&self, text: &str) -> Option<&'static str> {
        // 파운드 also counts weight, so it can take part in a currency conversion
        // without being excluded from object counters.
        PRICE_COUNTER_UNITS
            .iter()
            .copied()
            .chain(["파운드"])
            .find(|&unit| text.ends_with(unit) && self.has_exact_counter(unit))
    }

    #[must_use]
    pub fn has_exact_counter(&self, unit: &str) -> bool {
        has_exact_sequence(&self.resource, unit, &[StructuralPos::NNBC])
    }

    #[must_use]
    pub fn has_counted_unit_frame(&self, previous: &str, unit: &str) -> bool {
        exact_analysis_starts_with_pos(&self.resource, unit, |pos| pos == StructuralPos::NNBC)
            && ((!previous.is_empty() && previous.bytes().all(|byte| byte.is_ascii_digit()))
                || has_exact_fine_pos(&self.resource, previous, |pos| pos == DataFinePos::Nr)
                || Self::is_mixed_cardinal(previous)
                || (has_exact_fine_pos(&self.resource, previous, |pos| pos == DataFinePos::Mm)
                    && !(has_exact_fine_pos(&self.resource, unit, |pos| pos == DataFinePos::Vx)
                        && self.has_exact_predicate_connective_path(
                            previous,
                            PredicatePosSet::one(PredicatePos::Verb),
                        ))))
    }

    #[must_use]
    pub fn is_mixed_cardinal(text: &str) -> bool {
        let mut small_rank = 4;
        let mut large_rank = 6;
        let mut digit_run = false;
        let mut has_digits = false;
        let mut has_rank = false;
        for character in text.chars() {
            if character.is_ascii_digit() {
                digit_run = true;
                has_digits = true;
                continue;
            }
            let (rank, large) = match character {
                '십' => (1, false),
                '백' => (2, false),
                '천' => (3, false),
                '만' => (1, true),
                '억' => (2, true),
                '조' => (3, true),
                '경' => (4, true),
                '해' => (5, true),
                _ => return false,
            };
            if !digit_run && (!large || small_rank == 4) {
                return false;
            }
            let ceiling = if large {
                &mut large_rank
            } else {
                &mut small_rank
            };
            if rank >= *ceiling {
                return false;
            }
            *ceiling = rank;
            if large {
                small_rank = 4;
            }
            digit_run = false;
            has_rank = true;
        }
        has_digits && has_rank
    }

    #[must_use]
    pub fn has_duration_suffix_host(
        &self,
        unit: &str,
        count: Option<&str>,
        attached: bool,
    ) -> bool {
        (!attached && DURATION_NOUNS.contains(&unit))
            || (DURATION_UNITS.contains(&unit)
                && count.is_some_and(|count| {
                    self.has_measure_count(count)
                        || Self::is_mixed_cardinal(count)
                        || self.has_standalone_counted_unit(count, unit)
                }))
    }

    fn has_measure_count(&self, text: &str) -> bool {
        // A native counting modifier can combine a tens word with a shortened ones form.
        const NATIVE_TENS: &[&str] = &[
            "열", "스물", "서른", "마흔", "쉰", "예순", "일흔", "여든", "아흔",
        ];
        const NATIVE_ONES: &[&str] = &[
            "한", "두", "세", "석", "서", "네", "넉", "너", "다섯", "여섯", "일곱", "여덟", "아홉",
        ];
        !text.is_empty()
            && (text.bytes().all(|byte| byte.is_ascii_digit())
                || text == "몇"
                || text == "스무"
                || NATIVE_ONES.contains(&text)
                || NATIVE_TENS.iter().any(|tens| {
                    text.strip_prefix(tens)
                        .is_some_and(|ones| ones.is_empty() || NATIVE_ONES.contains(&ones))
                })
                || has_exact_fine_pos(&self.resource, text, |pos| pos == DataFinePos::Nr))
    }

    #[must_use]
    pub fn has_attached_unspecified_count(&self, count: &str, token: &str) -> bool {
        if !UNSPECIFIED_COUNTER_QUANTITIES.contains(&count) {
            return false;
        }
        let Some(following) = token.strip_prefix(count) else {
            return false;
        };
        let mut matched = false;
        self.resource
            .common_prefix_positions(following.as_bytes(), |len, positions| {
                matched |= positions == [StructuralPos::NNBC]
                    && complete_suffix(
                        &self.resource,
                        &following[len..],
                        StructuralPos::is_particle,
                    );
            });
        if !matched || self.has_exact_adverb_surface(token) {
            return false;
        }
        let mut competing_nominal = false;
        self.resource
            .common_prefix_positions(token.as_bytes(), |len, positions| {
                competing_nominal |= len > count.len()
                    && matches!(positions, [pos, particles @ ..] if pos.is_nominal()
                        && particles.iter().all(|pos| pos.is_particle()))
                    && complete_suffix(&self.resource, &token[len..], StructuralPos::is_particle);
            });
        !competing_nominal
    }

    #[must_use]
    pub fn has_copula_conditional_adverbial_host(&self, text: &str) -> bool {
        has_exact_fine_pos(&self.resource, text, |pos| pos == DataFinePos::Mag)
            || complete_nominal_particle_host_with(&self.resource, text, |host, particle| {
                complete_suffix(&self.resource, particle, |pos| {
                    matches!(pos, StructuralPos::JKB | StructuralPos::JX)
                }) && super::lexical::PARTICLE_VERIFIER
                    .verify_exact(host, particle)
                    .is_some_and(|matched| {
                        !matched.rule_path.iter().any(|rule| {
                            matches!(
                                rule.as_str(),
                                "particle.subject"
                                    | "particle.subject.honorific"
                                    | "particle.object"
                                    | "particle.genitive"
                            )
                        })
                    })
            })
            .is_some()
    }

    #[must_use]
    pub fn has_adjective_adnominal_surface(&self, text: &str) -> bool {
        super::lexical::adjective_adnominal_path(&self.resource, text)
    }

    #[must_use]
    pub fn has_attached_adjective_adnominal(&self, text: &str, split: usize) -> bool {
        let Some((left, right)) = text.split_at_checked(split) else {
            return false;
        };
        !left.is_empty()
            && self.has_adjective_adnominal_surface(right)
            && super::lexical::complete_modifier_prefix(&self.resource, left)
    }

    #[must_use]
    pub fn has_predicate_adnominal_analysis(&self, text: &str) -> bool {
        super::lexical::complete_predicate_adnominal_path(&self.resource, text)
            || super::lexical::complete_derived_adnominal_path(&self.resource, text)
    }

    #[must_use]
    pub fn has_verb_adnominal_analysis(&self, text: &str) -> bool {
        self.has_verb_ending_analysis(text, StructuralPos::ETM)
    }

    /// Checks a separate `-을` after a predicate stem with no competing stem segmentation.
    #[must_use]
    #[inline(never)]
    pub fn has_required_separate_adnominal_ending(&self, text: &str, node_limit: usize) -> bool {
        let Some(stem) = text.strip_suffix('을').filter(|stem| !stem.is_empty()) else {
            return false;
        };
        self.has_predicate_adnominal_analysis(text)
            && self.visit_separate_predicate_stems(
                text,
                stem.len(),
                StructuralPos::ETM,
                node_limit,
                |_| true,
            )
    }

    /// Returns a single host class only when every available split agrees on that class.
    #[must_use]
    pub fn separate_negative_host_pos(
        &self,
        text: &str,
        particles: &crate::ParticleVerifier,
        node_limit: usize,
    ) -> Option<crate::CoarsePos> {
        let (at, host, valid) = if let Some((at, '진' | '질')) = text.char_indices().next_back() {
            // Prove the contraction and examine source alternatives on the original surface.
            (
                at,
                text,
                self.has_negative_connective_host_with_particles(text, particles),
            )
        } else {
            let (at, ending) = text.rmatch_indices(NEGATIVE_CONNECTIVE_ENDINGS).next()?;
            let (host, tail) = text.split_at(at + ending.len());
            if ending == "치" {
                if at == 0
                    || text[..at].contains(NEGATIVE_CONNECTIVE_ENDINGS)
                    || !crate::predicate::ha_aspirates_after(&text[..at])
                    || !accepts_negative_connective_particles(particles, host, tail)
                {
                    return None;
                }
                return self
                    .attested_contracted_negative_host_pos(&text[..at], host)
                    .filter(|_| !self.has_attested_nominal_with_verified_particles(text));
            }
            let valid = accepts_negative_connective_particles(particles, host, tail)
                && self.has_negative_connective_host(host)
                && (tail.is_empty() || !self.has_nominal_with_optional_particles(text));
            (at, host, valid)
        };
        if at == 0 || !valid || text[..at].contains('지') {
            return None;
        }
        let mut result = None;
        self.visit_separate_predicate_stems(host, at, StructuralPos::EC, node_limit, |pos| {
            let pos = match pos {
                StructuralPos::VV => crate::CoarsePos::Verb,
                StructuralPos::VA => crate::CoarsePos::Adjective,
                _ => return false,
            };
            let matches = result.is_none_or(|earlier| earlier == pos);
            result = Some(pos);
            matches
        })
        .then_some(result)
        .flatten()
    }

    fn attested_contracted_negative_host_pos(
        &self,
        base: &str,
        host: &str,
    ) -> Option<crate::CoarsePos> {
        let mut result = None;
        let mut unresolved = false;
        self.resource
            .common_prefix_positions(host.as_bytes(), |length, positions| {
                if length != host.len() {
                    return;
                }
                let pos = match positions {
                    [StructuralPos::VV, StructuralPos::EC] => crate::CoarsePos::Verb,
                    [StructuralPos::VA, StructuralPos::EC] => crate::CoarsePos::Adjective,
                    _ => {
                        unresolved = true;
                        return;
                    }
                };
                unresolved |= result.is_some_and(|earlier| earlier != pos);
                result = Some(pos);
            });
        if unresolved {
            return None;
        }
        let result = result?;
        // An EC tag alone does not identify -지. Confirm the recoverable
        // -하- stem, including the dictionary's ㅎ spelling of aspirated stems.
        let stems = [format!("{base}하"), format!("{base}ㅎ")];
        let has_stem = |pos| {
            stems
                .iter()
                .any(|stem| has_exact_sequence(&self.resource, stem, &[pos]))
        };
        let canonical = match (has_stem(StructuralPos::VV), has_stem(StructuralPos::VA)) {
            (true, false) => crate::CoarsePos::Verb,
            (false, true) => crate::CoarsePos::Adjective,
            _ => return None,
        };
        (canonical == result).then_some(result)
    }

    fn visit_separate_predicate_stems(
        &self,
        text: &str,
        split: usize,
        connective: StructuralPos,
        node_limit: usize,
        mut visit: impl FnMut(StructuralPos) -> bool,
    ) -> bool {
        let Ok(graph) = EdgeGraph::collect(&self.resource, text, node_limit) else {
            return false;
        };
        let forward = forward_positions(text.len(), &graph);
        forward[split]
            && graph.edges().iter().all(|edge| {
                if !forward[edge.span.start] || edge.span.end < split {
                    return true;
                }
                match edge.positions {
                    [predicate, prefinals @ .., ending]
                        if edge.span.start == 0
                            && edge.span.end == text.len()
                            && *ending == connective =>
                    {
                        predicate.is_predicate_tag()
                            && prefinals.iter().all(|pos| *pos == StructuralPos::EP)
                            && visit(*predicate)
                    }
                    [predicate, prefinals @ ..]
                        if edge.span.start == 0 && edge.span.end == split =>
                    {
                        predicate.is_predicate_tag()
                            && prefinals.iter().all(|pos| *pos == StructuralPos::EP)
                            && visit(*predicate)
                    }
                    _ => edge.span.start == split,
                }
            })
    }

    /// Observes a whole-token adverb and checks for paths that can end its scope.
    #[must_use]
    pub fn is_adverb_without_nominal_or_clause_path(&self, text: &str) -> bool {
        self.has_exact_adverb_surface(text)
            && !self.has_exact_conjunctive_adverb(text)
            && !self.has_nominal_with_optional_particles(text)
            && !self.has_explicit_copula_after_nominal(text)
            && !self.has_predicate_adnominal_analysis(text)
            && self.final_predicate_paths(text) == (false, false)
            && !super::lexical::complete_connective_path(&self.resource, text)
    }

    /// Verifies a finite predicate and preserves alternative nominal hosts and copula splits.
    #[must_use]
    #[inline(never)]
    pub fn has_final_predicate_without_nominal_head(&self, text: &str) -> bool {
        let (final_predicate, final_auxiliary) = self.final_predicate_paths(text);
        (final_predicate || final_auxiliary)
            && !self.has_nominal_with_optional_particles(text)
            && !self.has_explicit_copula_after_nominal(text)
            && !text.char_indices().skip(1).any(|(split, _)| {
                let (host, ending) = text.split_at(split);
                host.chars().next_back().is_some_and(|last| {
                    crate::decompose_syllable(last).is_some_and(|syllable| {
                        syllable.jongseong == 0
                            && (ending == "다" || crate::is_omitted_copula_ending(ending))
                    })
                }) && self.has_complete_nominal_surface(host)
            })
    }

    #[must_use]
    pub fn has_verb_nominalized_subject(&self, text: &str) -> bool {
        let has_nominalization = |host: &str| {
            host.ends_with(|last| {
                last == '기'
                    || crate::decompose_syllable(last)
                        .is_some_and(|syllable| syllable.jongseong == crate::hangul::JONG_MIEUM)
            }) && self.has_verb_ending_analysis(host, StructuralPos::ETN)
        };
        has_nominalization(text)
            || text.char_indices().skip(1).any(|(split, _)| {
                let (host, tail) = text.split_at(split);
                has_nominalization(host)
                    && complete_suffix(&self.resource, tail, |pos| {
                        matches!(pos, StructuralPos::JKS | StructuralPos::JX)
                    })
            })
    }

    fn has_verb_ending_analysis(&self, text: &str, ending: StructuralPos) -> bool {
        let accepts_ending = |pos| pos == ending;
        predicate_inflected_path(
            &self.resource,
            text,
            |pos| pos == StructuralPos::VV,
            accepts_ending,
        ) || derived_inflected_path(
            &self.resource,
            text,
            |pos| pos == StructuralPos::XSV,
            accepts_ending,
        )
    }

    #[must_use]
    pub fn has_predicate_adnominal_surface(&self, text: &str) -> bool {
        let mut matched = false;
        let mut modifier = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                let Some((first, endings)) = positions.split_first() else {
                    return;
                };
                if length == text.len() {
                    modifier |= matches!(
                        *first,
                        StructuralPos::MM | StructuralPos::MAG | StructuralPos::MAJ
                    );
                }
                matched |= first.is_predicate()
                    && complete_inflected_ending(&self.resource, text, length, endings, |last| {
                        last == StructuralPos::ETM
                    });
            });
        matched && !modifier
    }

    #[must_use]
    pub fn has_interrogative_ji_ending(&self, text: &str) -> bool {
        let Some(host) = text.strip_suffix('지') else {
            return false;
        };
        let rieul = host
            .chars()
            .next_back()
            .is_some_and(crate::hangul::has_rieul_final);
        if rieul || host.ends_with(['는', '던']) {
            return super::lexical::complete_interrogative_ji_path(&self.resource, text)
                || ((rieul || host.ends_with('는')) && self.has_predicate_adnominal_surface(host));
        }
        host.chars()
            .next_back()
            .and_then(crate::hangul::decompose_syllable)
            .is_some_and(|syllable| syllable.jongseong == crate::hangul::JONG_NIEUN)
            && self.has_adjective_adnominal_surface(host)
            && !super::lexical::complete_past_verbal_adnominal_path(&self.resource, host)
    }

    #[must_use]
    pub fn has_nga_interrogative(&self, text: &str) -> bool {
        let Some(prefix) = text.strip_suffix('가').filter(|prefix| {
            prefix
                .chars()
                .next_back()
                .and_then(decompose_syllable)
                .is_some_and(|syllable| syllable.jongseong == crate::hangul::JONG_NIEUN)
        }) else {
            return false;
        };
        let adnominal = |pos| pos == StructuralPos::ETM;
        (prefix.ends_with('는') && self.has_predicate_adnominal_analysis(prefix))
            || predicate_inflected_path(
                &self.resource,
                prefix,
                |pos| {
                    matches!(
                        pos,
                        StructuralPos::VA | StructuralPos::VCP | StructuralPos::VCN
                    )
                },
                adnominal,
            )
            || derived_inflected_path(
                &self.resource,
                prefix,
                |pos| pos == StructuralPos::XSA,
                adnominal,
            )
            || predicate_inflected_path(
                &self.resource,
                text,
                StructuralPos::is_predicate_tag,
                |pos| pos == StructuralPos::EF,
            )
            || derived_inflected_path(
                &self.resource,
                text,
                |_| true,
                |pos| pos == StructuralPos::EF,
            )
    }

    #[must_use]
    pub fn has_sipda_inflection(text: &str) -> bool {
        text.starts_with('싶')
            && go_auxiliary_inflections().iter().any(|form| {
                form.pos == PredicatePos::AuxiliaryAdjective
                    && matches_predicate_branch_with_ending(text, form, |rule| rule.is_some())
            })
    }

    #[must_use]
    pub fn has_exact_proper_name_surface(&self, text: &str) -> bool {
        has_exact_fine_pos(&self.resource, text, |pos| pos == DataFinePos::Nnp)
    }

    #[must_use]
    pub fn has_exact_pronoun_surface(&self, text: &str) -> bool {
        has_exact_sequence(&self.resource, text, &[StructuralPos::NP])
    }

    #[must_use]
    pub fn has_surname_title(&self, surname: &str, title: &str) -> bool {
        title == "씨"
            && has_exact_sequence(&self.resource, title, &[StructuralPos::NNB])
            && self.has_exact_proper_name_surface(surname)
    }

    #[must_use]
    pub fn has_topic_marked_nominal(&self, text: &str) -> bool {
        text.strip_suffix(['은', '는']).is_some_and(|host| {
            host.chars()
                .next_back()
                .is_some_and(|last| crate::hangul::has_final(last) == text.ends_with('은'))
                && self.has_complete_nominal_surface(host)
                && has_exact_sequence(&self.resource, &text[host.len()..], &[StructuralPos::JX])
        }) || self.has_pronoun_topic_contraction(text)
    }

    #[must_use]
    pub fn has_nominal_focus_particle_tail(&self, tail: &str) -> bool {
        !tail.is_empty() && complete_suffix(&self.resource, tail, |pos| pos == StructuralPos::JX)
    }

    #[must_use]
    pub fn has_unambiguous_proper_name_surface(&self, text: &str) -> bool {
        self.has_exact_proper_name_surface(text)
            && !exact_analysis_starts_with_pos(&self.resource, text, |pos| {
                pos != StructuralPos::NNP
            })
    }

    #[must_use]
    pub fn has_exact_pronoun_case_surface(&self, text: &str) -> bool {
        let mut matched = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                matched |= length == text.len()
                    && matches!(
                        positions,
                        [StructuralPos::NP, StructuralPos::JKS | StructuralPos::JKC]
                    );
            });
        matched
    }

    #[must_use]
    pub fn has_exact_action_predicate_surface(&self, text: &str) -> bool {
        exact_analysis_starts_with_pos(&self.resource, text, |pos| {
            matches!(pos, StructuralPos::VV | StructuralPos::VX)
        })
    }

    /// Verifies the action stem in the volitional -ㅁ세/-음세 (KRDict 78483).
    #[must_use]
    pub fn has_volitional_verb_surface(&self, text: &str) -> bool {
        use crate::hangul::{
            JONG_MIEUM, JONG_NONE, JONG_RIEUL, JONG_RIEUL_MIEUM, decompose_syllable, replace_final,
        };
        let Some(host) = text.strip_suffix('세') else {
            return false;
        };
        if let Some(stem) = host.strip_suffix('음')
            && self.has_exact_action_predicate_surface(stem)
        {
            return true;
        }
        let Some((start, last)) = host.char_indices().next_back() else {
            return false;
        };
        let Some(syllable) = decompose_syllable(last) else {
            return false;
        };
        let final_sound = match syllable.jongseong {
            JONG_MIEUM => JONG_NONE,
            JONG_RIEUL_MIEUM => JONG_RIEUL,
            _ => return false,
        };
        replace_final(last, final_sound).is_some_and(|last| {
            self.has_exact_action_predicate_surface(&format!("{}{last}", &host[..start]))
        })
    }

    #[must_use]
    pub fn has_exact_adjective_surface(&self, text: &str) -> bool {
        exact_analysis_starts_with_pos(&self.resource, text, |pos| pos == StructuralPos::VA)
    }

    #[must_use]
    pub fn has_adjective_ge_adverbial(&self, text: &str) -> bool {
        let Some(stem) = text.strip_suffix('게') else {
            return false;
        };
        if self.has_exact_nominal_surface(text) {
            return false;
        }
        if self.has_exact_non_copula_predicate_surface(stem) {
            return self.has_exact_adjective_surface(stem);
        }
        let ending = |pos| matches!(pos, StructuralPos::EC | StructuralPos::EF);
        predicate_inflected_path(&self.resource, text, |pos| pos == StructuralPos::VA, ending)
            || derived_inflected_path(
                &self.resource,
                text,
                |pos| pos == StructuralPos::XSA,
                ending,
            )
    }

    #[must_use]
    pub fn has_exact_non_copula_predicate_surface(&self, text: &str) -> bool {
        exact_analysis_starts_with_pos(&self.resource, text, |pos| {
            pos.is_predicate() && pos != StructuralPos::VCP
        })
    }

    #[must_use]
    pub fn has_attached_auxiliary_final_predicate(&self, text: &str, node_limit: usize) -> bool {
        !self.has_exact_nominal_surface(text)
            && EdgeGraph::collect(&self.resource, text, node_limit).is_ok_and(|graph| {
                crate::structure::paths::predicate::has_attached_auxiliary_path_ending_in(
                    text.len(),
                    &graph,
                    |pos| pos == StructuralPos::EF,
                )
            })
    }

    #[must_use]
    pub fn has_final_adjective_by_ending(&self, text: &str) -> bool {
        text.char_indices().skip(1).any(|(split, _)| {
            let (stem, tail) = text.split_at(split);
            self.has_exact_adjective_surface(stem)
                && (has_exact_sequence(&self.resource, tail, &[StructuralPos::EF])
                    || tail.strip_prefix('습').is_some_and(|ending| {
                        stem.chars().next_back().is_some_and(|last| {
                            crate::hangul::has_final(last) && !crate::hangul::has_rieul_final(last)
                        }) && crate::verify_predicate_continuation(
                            crate::ContinuationState::BieupFinal,
                            PredicatePos::Adjective,
                            stem,
                            ending,
                        )
                        .is_some_and(|matched| {
                            matched.consumed_bytes == ending.len()
                                && matched.rule_path.last().is_some_and(|rule| {
                                    rule.as_str() == "ending.polite-declarative"
                                })
                        })
                    }))
        })
    }

    #[must_use]
    #[inline(never)]
    pub fn has_independent_final_predicate(&self, text: &str) -> bool {
        let (final_predicate, final_auxiliary) = self.final_predicate_paths(text);
        final_predicate && !final_auxiliary && !self.has_exact_nominal_surface(text)
    }

    #[inline(never)]
    pub(super) fn final_predicate_paths(&self, text: &str) -> (bool, bool) {
        let has_final_ending = |length: usize, endings: &[StructuralPos]| {
            complete_inflected_ending(&self.resource, text, length, endings, |pos| {
                pos == StructuralPos::EF
            })
        };
        let mut has_final_predicate = false;
        let mut has_final_auxiliary = false;
        self.resource
            .common_prefix_positions(text.as_bytes(), |length, positions| {
                let Some((&predicate, endings)) = positions.split_first() else {
                    return;
                };
                match predicate {
                    StructuralPos::VV | StructuralPos::VA => {
                        has_final_predicate |= has_final_ending(length, endings);
                    }
                    StructuralPos::VX => {
                        has_final_auxiliary |= has_final_ending(length, endings);
                    }
                    StructuralPos::NNG | StructuralPos::XR
                        if length < text.len() && endings.is_empty() =>
                    {
                        self.resource.common_prefix_positions(
                            &text.as_bytes()[length..],
                            |suffix_len, positions| {
                                if let Some((&suffix, endings)) = positions.split_first()
                                    && matches!(suffix, StructuralPos::XSV | StructuralPos::XSA)
                                    && has_final_ending(length + suffix_len, endings)
                                {
                                    has_final_predicate = true;
                                }
                            },
                        );
                    }
                    _ => {}
                }
            });
        (has_final_predicate, has_final_auxiliary)
    }
}

fn accepts_negative_connective_particles(
    verifier: &crate::ParticleVerifier,
    host: &str,
    tail: &str,
) -> bool {
    tail.is_empty()
        || verifier.verify_auxiliary_exact(host, tail).is_some()
        || verifier.verify_exact(host, tail).is_some_and(|matched| {
            matches!(matched.rule_path.as_slice(), [rule] if rule.as_str() == "particle.object")
        })
}

fn symbolic_numeric_unit_name(unit: &str) -> Option<&'static str> {
    if unit == "%" {
        return Some("퍼센트");
    }
    SI_UNIT_NAMES.iter().find_map(|&(symbol, name)| {
        unit.strip_suffix(symbol)
            .is_some_and(|prefix| SI_PREFIX_SYMBOLS.contains(&prefix))
            .then_some(name)
    })
}

fn quantity_approximation_prefix(tail: &str) -> Option<&'static str> {
    QUANTITY_APPROXIMATION_SUFFIXES
        .iter()
        .copied()
        .find(|&suffix| tail.starts_with(suffix))
}
