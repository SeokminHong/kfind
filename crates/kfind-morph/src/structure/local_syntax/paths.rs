use std::cell::OnceCell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{LazyLock, OnceLock};

use kfind_data::ComponentPos as Pos;

use crate::hangul::{JONG_MIEUM, decompose_syllable};
use crate::structure::graph::{Edge, EdgeGraph};
use crate::structure::lexical::{
    PARTICLE_VERIFIER, separate_terminal_ending_allowed, terminal_ending_position,
};
use crate::structure::{ConstraintResolver, ConstraintUnavailable};
use crate::{ParticleKind, ParticleMatch, ParticleRole, PredicatePos};

use super::{LocalSyntaxPath, LocalSyntaxRole, LocalVowelConnective};

const VARIANT_ENDINGS: &[(&str, &str, &str)] =
    &include!("../../../../../data/rules/syntax-variant-endings.rs");

impl LocalSyntaxPath<'_> {
    #[must_use]
    pub fn lexical_nominal_head_at(&self, target: &Range<usize>) -> bool {
        self.token.start == target.start
            && self.records.first().is_some_and(|(span, record)| {
                span.start == target.start
                    && target.end <= span.end
                    && record.positions() == [Pos::NNG]
            })
    }

    #[must_use]
    pub fn predicate_nominalization_at(&self, target: &Range<usize>) -> bool {
        self.token.start == target.start
            && target.end <= self.token.end
            && self
                .records
                .iter()
                .any(|(_, record)| record.positions().contains(&Pos::ETN))
    }

    /// Regular stems whose fused adnominal ending can generate this source path.
    pub fn fused_adnominal_stems(
        &self,
        text: &str,
    ) -> impl Iterator<Item = (String, PredicatePos)> {
        use crate::hangul::{JONG_NIEUN, JONG_NONE, JONG_RIEUL, replace_last_final};

        let source = (|| {
            let [(span, record)] = self.records.as_slice() else {
                return None;
            };
            if self.role != LocalSyntaxRole::Adnominal
                || *span != self.token
                || record.components().len() != 0
            {
                return None;
            }
            let pos = match record.positions() {
                [Pos::VV, Pos::ETM] => PredicatePos::Verb,
                [Pos::VA, Pos::ETM] => PredicatePos::Adjective,
                _ => return None,
            };
            let surface = text.get(span.clone())?;
            let last = surface.chars().next_back().and_then(decompose_syllable)?;
            matches!(last.jongseong, JONG_NIEUN | JONG_RIEUL).then_some((surface, pos))
        })();
        source.into_iter().flat_map(|(surface, pos)| {
            [JONG_NONE, JONG_RIEUL]
                .into_iter()
                .filter_map(move |final_consonant| {
                    let stem = replace_last_final(surface, final_consonant)?;
                    crate::predicate::regular_adnominal_matches(&stem, pos, surface)
                        .then_some((stem, pos))
                })
        })
    }

    #[must_use]
    pub fn is_nominal_modifier(&self) -> bool {
        self.role == LocalSyntaxRole::Adnominal
            && self
                .records
                .last()
                .is_some_and(|(_, record)| record.positions() == [Pos::XSN])
    }

    pub(super) fn modifier_role(&self, word: &str) -> LocalSyntaxRole {
        if self.role == LocalSyntaxRole::Auxiliary
            && self
                .records
                .last()
                .is_some_and(|(_, record)| record.positions().last() == Some(&Pos::ETM))
            && crate::structure::relations::has_adnominal_final(word)
        {
            LocalSyntaxRole::Adnominal
        } else {
            self.role
        }
    }

    pub(super) fn has_nominal_head(&self) -> bool {
        use LocalSyntaxRole as Role;
        match self.role {
            Role::Nominal | Role::Subject | Role::Object | Role::Genitive => true,
            Role::Adverbial => self
                .records
                .first()
                .and_then(|(_, record)| record.positions().first())
                .is_some_and(|pos| pos.is_nominal_tag()),
            Role::Final | Role::Adnominal | Role::Connective => self.nominal_predicate,
            _ => false,
        }
    }

    /// Whether ruling out an adnominal head would require resolving this path.
    #[must_use]
    pub fn may_supply_adnominal_head(&self) -> bool {
        self.has_nominal_head()
            || self.records.first().is_some_and(|(_, record)| {
                record
                    .positions()
                    .first()
                    .is_some_and(|pos| pos.is_nominal_tag())
            }) && self.records.iter().any(|(_, record)| {
                record
                    .positions()
                    .iter()
                    .any(|&pos| matches!(pos, Pos::XSV | Pos::XSA))
            })
    }

    /// A lexical adverb occupying the whole token.
    #[must_use]
    pub fn is_lexical_adverb(&self) -> bool {
        matches!(self.records.as_slice(), [(span, record)]
            if *span == self.token && matches!(record.positions(), [Pos::MAG | Pos::MAJ]))
    }

    pub(super) fn has_marked_nominal_head(&self) -> bool {
        use LocalSyntaxRole as Role;
        match self.role {
            Role::Subject | Role::Object | Role::Genitive => true,
            Role::Nominal | Role::Adverbial => {
                self.records.first().is_some_and(|(_, record)| {
                    record
                        .positions()
                        .first()
                        .is_some_and(|pos| pos.is_nominal_tag())
                }) && self.records.last().is_some_and(|(_, record)| {
                    matches!(record.positions().last().copied(), Some(Pos::JKB | Pos::JX))
                })
            }
            _ => false,
        }
    }

    pub(super) fn predicate_pos(&self) -> Option<PredicatePos> {
        if let Some(connective) = self.generated_connective {
            return Some(connective.pos);
        }
        self.records.iter().find_map(|(_, record)| {
            record.positions().iter().find_map(|pos| match *pos {
                Pos::VV | Pos::XSV => Some(PredicatePos::Verb),
                Pos::VA | Pos::XSA => Some(PredicatePos::Adjective),
                _ => None,
            })
        })
    }

    /// Returns the connective marker when its final source range is known.
    #[must_use]
    pub fn connective_ending<'t>(&self, text: &'t str) -> Option<&'t str> {
        let (span, record) = self
            .records
            .iter()
            .rev()
            .find(|(_, record)| record.positions() != [Pos::JX])?;
        if record.positions() == [Pos::EC] {
            return text.get(span.clone());
        }
        let component = record.components().last()?;
        (component.pos == "EC" && component.span.end == span.len())
            .then(|| &text[span.start + component.span.start..span.end])
    }

    /// Returns a positional stem hypothesis from a predicate component with a source boundary.
    /// Fused components that have lost this boundary require independent lexical evidence.
    #[must_use]
    pub fn aligned_predicate_stem<'t>(&self, text: &'t str) -> Option<(&'t str, PredicatePos)> {
        use LocalSyntaxRole as Role;
        if !matches!(self.role, Role::Final | Role::Adnominal | Role::Connective) {
            return None;
        }
        let (_, record) = self.records.first()?;
        let pos = match *record.positions().first()? {
            Pos::VV => PredicatePos::Verb,
            Pos::VA => PredicatePos::Adjective,
            _ => return None,
        };
        Some((
            self.aligned_initial_stem(text, |tag| matches!(tag, "VV" | "VA"))?,
            pos,
        ))
    }

    /// An auxiliary stem with its own source boundary on a VX path.
    pub fn aligned_auxiliary_stem<'t>(&self, text: &'t str) -> Option<&'t str> {
        if self.role != LocalSyntaxRole::Auxiliary
            || self.records.first()?.1.positions().first() != Some(&Pos::VX)
        {
            return None;
        }
        self.aligned_initial_stem(text, |tag| tag == "VX")
    }

    fn aligned_initial_stem<'t>(
        &self,
        text: &'t str,
        accepts: impl Fn(&str) -> bool,
    ) -> Option<&'t str> {
        let (span, record) = self.records.first()?;
        let stem = if record.positions().len() == 1 {
            span.clone()
        } else {
            let component = record.components().next()?;
            if component.span.start != 0 || !accepts(component.pos) {
                return None;
            }
            span.start..span.start + component.span.end
        };
        if stem.start != self.token.start || stem.end >= self.token.end {
            return None;
        }
        text.get(stem)
    }

    /// Lexical vowel forms that generate this path's overt past realization.
    pub fn past_vowel_origins(
        &self,
        text: &str,
    ) -> impl Iterator<Item = &'static LocalVowelConnective> {
        self.past_vowel_analysis(text)
            .into_iter()
            .flat_map(|(_, pos, origins)| origins.iter().filter(move |origin| origin.pos == pos))
    }

    /// A verified past analysis with the unaligned vowel surface, when present,
    /// and the lexicon entries that can generate the realization.
    pub fn past_vowel_analysis(
        &self,
        text: &str,
    ) -> Option<(
        Option<String>,
        PredicatePos,
        &'static [LocalVowelConnective],
    )> {
        use crate::hangul::JONG_SSANGSIOT;
        use crate::{ContinuationState, decompose_syllable, drop_last_final};

        if !matches!(
            self.role,
            LocalSyntaxRole::Final | LocalSyntaxRole::Connective | LocalSyntaxRole::Adnominal
        ) {
            return None;
        }
        let ((stem, record), following) = self.records.split_first()?;
        let pos = match *record.positions().first()? {
            Pos::VV => PredicatePos::Verb,
            Pos::VA => PredicatePos::Adjective,
            _ => return None,
        };
        let marker = match record.positions() {
            [_, Pos::EP] => text[stem.clone()].chars().next_back()?,
            [_] => {
                let (prefinal, record) = following.first()?;
                if record.positions().first() != Some(&Pos::EP) || stem.end != prefinal.start {
                    return None;
                }
                text[prefinal.clone()].chars().next()?
            }
            _ => return None,
        };
        if decompose_syllable(marker)?.jongseong != JONG_SSANGSIOT {
            return None;
        }
        let past_end = if record.positions().len() == 2 {
            stem.end
        } else {
            stem.end + marker.len_utf8()
        };
        let past = text.get(self.token.start..past_end)?;
        let tail = text.get(past_end..self.token.end)?;
        let surface = drop_last_final(past)?;
        crate::verify_predicate_continuation(ContinuationState::Past, pos, past, tail)
            .filter(|ending| ending.consumed_bytes == tail.len())?;
        let origins = known_vowel_connectives()
            .get(surface.as_str())
            .map_or(&[][..], Vec::as_slice);
        let unaligned =
            record.positions().len() == 2 && self.aligned_predicate_stem(text).is_none();
        Some((unaligned.then_some(surface), pos, origins))
    }

    /// A recognized `-하다` realization on an independently segmented root.
    #[must_use]
    pub fn ha_derivation_root<'t>(&self, text: &'t str) -> Option<(&'t str, PredicatePos)> {
        let [(root, noun), (suffix, affix), ..] = self.records.as_slice() else {
            return None;
        };
        if !matches!(noun.positions(), [Pos::NNG | Pos::XR])
            || root.start != self.token.start
            || root.end != suffix.start
        {
            return None;
        }
        fn forms(pos: PredicatePos) -> Vec<crate::SurfaceBranchSpec> {
            let entry = crate::PredicateEntry::new("하다", pos, crate::LexicalAlternation::Ha);
            crate::generate_predicate_branches(&entry).expect("productive -하다")
        }
        static VERB: LazyLock<Vec<crate::SurfaceBranchSpec>> =
            LazyLock::new(|| forms(PredicatePos::Verb));
        static ADJECTIVE: LazyLock<Vec<crate::SurfaceBranchSpec>> =
            LazyLock::new(|| forms(PredicatePos::Adjective));
        let (pos, branches) = match *affix.positions().first()? {
            Pos::XSV => (PredicatePos::Verb, &*VERB),
            Pos::XSA => (PredicatePos::Adjective, &*ADJECTIVE),
            _ => return None,
        };
        let observed_suffix = text.get(suffix.start..self.token.end)?;
        super::super::probes::matches_predicate_inflection(observed_suffix, branches)
            .then_some((text.get(root.clone())?, pos))
    }

    /// Returns a regular stem candidate from an aligned component path.
    ///
    /// The POS is the component dictionary's claim and still needs lexical
    /// corroboration before it can support a sense-specific frame.
    pub fn aligned_regular_stem<'t>(&self, text: &'t str) -> Option<(&'t str, PredicatePos)> {
        let [(stem, record), (ending, ending_record)] = self.records.as_slice() else {
            return None;
        };
        let pos = match record.positions() {
            [Pos::VV] => PredicatePos::Verb,
            [Pos::VA] => PredicatePos::Adjective,
            _ => return None,
        };
        if self.role != LocalSyntaxRole::Connective
            || ending_record.positions() != [Pos::EC]
            || !matches!(text.get(ending.clone()), Some("아" | "어" | "여"))
        {
            return None;
        }
        let stem = text.get(stem.clone())?;
        let entry = crate::PredicateEntry::new(
            format!("{stem}다"),
            pos,
            crate::LexicalAlternation::Regular,
        );
        crate::predicate::has_vowel_connective_surface(&entry, text.get(self.token.clone())?)
            .then_some((stem, pos))
    }
}

fn known_vowel_connectives() -> &'static HashMap<Box<str>, Vec<LocalVowelConnective>> {
    static FORMS: OnceLock<HashMap<Box<str>, Vec<LocalVowelConnective>>> = OnceLock::new();
    FORMS.get_or_init(|| {
        let sources = [
            (
                "data/lexicon/predicates.tsv",
                include_str!("../../../../../data/lexicon/predicates.tsv"),
            ),
            (
                "data/enriched/predicates.tsv",
                include_str!("../../../../../data/enriched/predicates.tsv"),
            ),
        ];
        let mut forms = HashMap::<Box<str>, Vec<LocalVowelConnective>>::new();
        for (name, source) in sources {
            let (records, _) = kfind_data::parse_predicates_tsv(name, source)
                .expect("validated predicate lexicon");
            for entry in records
                .iter()
                .filter_map(crate::PredicateEntry::from_lexicon_record)
            {
                for surface in crate::predicate::vowel_connective_surfaces(&entry) {
                    let origins = forms.entry(surface.into_boxed_str()).or_default();
                    let origin = LocalVowelConnective {
                        lemma: entry.lemma.clone(),
                        pos: entry.pos,
                        alternation: entry.alternation,
                    };
                    if !origins.contains(&origin) {
                        origins.push(origin);
                    }
                }
            }
        }
        forms
    })
}

impl ConstraintResolver {
    pub(super) fn syntax_paths<'a>(
        &'a self,
        text: &str,
        span: Range<usize>,
        paths: &mut Vec<LocalSyntaxPath<'a>>,
        limit: usize,
    ) -> Result<(), ConstraintUnavailable> {
        let word = &text[span.clone()];
        use LocalSyntaxRole as Role;
        let initial = paths.len();
        let mut observed = 0;
        let mut add = |role, records, generated_auxiliary, nominal_predicate| {
            observed += 1;
            if paths.len() < limit {
                paths.push(LocalSyntaxPath {
                    token: span.clone(),
                    role,
                    records,
                    generated_auxiliary,
                    generated_connective: None,
                    nominal_predicate,
                    nominal_hypothesis: false,
                });
            }
        };
        let subject = OnceCell::new();
        let object = OnceCell::new();
        let adnominal = crate::structure::relations::has_adnominal_final(word);
        let predicate_role = |first: Pos, last: Pos| match (first, last) {
            (Pos::VX, Pos::EF | Pos::EC | Pos::ETM) => Some(Role::Auxiliary),
            (_, Pos::ETN)
                if word.ends_with('기')
                    || word
                        .chars()
                        .next_back()
                        .and_then(decompose_syllable)
                        .is_some_and(|syllable| syllable.jongseong == JONG_MIEUM) =>
            {
                Some(Role::Nominal)
            }
            (_, Pos::ETM) if adnominal => Some(Role::Adnominal),
            (_, Pos::EC) => Some(Role::Connective),
            (_, Pos::EF) => Some(Role::Final),
            _ => None,
        };
        let role = |positions: &[Pos], split: usize| {
            let first = *positions.first()?;
            let last = *positions.last()?;
            if let [
                Pos::NNG | Pos::XR,
                derivation @ (Pos::XSV | Pos::XSA),
                endings @ ..,
            ] = positions
                && let Some(last) = terminal_ending_position(endings)
            {
                return predicate_role(*derivation, last);
            }
            if first.is_nominal_tag() {
                return match last {
                    Pos::JKS if *subject.get_or_init(|| self.has_subject_marked_nominal(word)) => {
                        Some(Role::Subject)
                    }
                    Pos::JKO if *object.get_or_init(|| self.has_object_marked_nominal(word)) => {
                        Some(Role::Object)
                    }
                    Pos::JKS | Pos::JKO => None,
                    Pos::JKG => Some(Role::Genitive),
                    Pos::JKB => Some(Role::Adverbial),
                    _ if last.is_nominal_tag() || last.is_particle() => Some(Role::Nominal),
                    _ => None,
                };
            }
            if first.is_predicate() {
                return predicate_role(first, terminal_ending_position(&positions[1..])?);
            }
            match (first, last, split == word.len()) {
                (Pos::MM, Pos::MM, true) => Some(Role::Determiner),
                (Pos::MAG, Pos::MAG, true) | (Pos::MAJ, Pos::MAJ, true) => Some(Role::Adverbial),
                _ => None,
            }
        };
        let separated_role = |first: Pos, last: Pos, split: usize| {
            if matches!(last, Pos::EF | Pos::EC)
                && VARIANT_ENDINGS
                    .iter()
                    .any(|(surface, _, _)| *surface == &word[split..])
            {
                return Some(Role::UnresolvedPredicate);
            }
            predicate_role(first, last)
        };
        let graph = EdgeGraph::collect(&self.resource, word, limit)?;
        let original_record = |edge: &Edge<'a>| {
            let record = edge
                .analysis
                .expect("edges collected from the component resource");
            (
                span.start + edge.span.start..span.start + edge.span.end,
                record,
            )
        };
        let terminal_role = |first: Pos, edge: &Edge<'_>| {
            let last = terminal_ending_position(edge.positions)?;
            (edge.span.end == word.len()
                && separate_terminal_ending_allowed(
                    &self.resource,
                    &word[..edge.span.start],
                    &word[edge.span.clone()],
                    edge.positions,
                ))
            .then(|| separated_role(first, last, edge.span.start))
            .flatten()
        };
        let particle_role = |first: Pos, last: Pos, split: usize, verified: &ParticleMatch| match (
            last,
            verified.rule_path.as_slice(),
        ) {
            (Pos::JKS, [rule]) if rule.as_str() == "particle.subject.honorific" => {
                Some(Role::Subject)
            }
            (Pos::JKG, [rule]) if rule.as_str() == "particle.genitive" => Some(Role::Genitive),
            (Pos::JKG, _) => None,
            (Pos::JKB, [rule])
                if matches!(rule.as_str(), "particle.subject" | "particle.genitive") =>
            {
                Some(Role::UnresolvedParticle)
            }
            _ => role(&[first, last], split),
        };

        let particle_suffixes = OnceCell::new();
        let mut previous_verification = (0, OnceCell::new(), OnceCell::new());
        let mut previous_copula = (0, false);
        for head in graph.starting_at(0) {
            let end = head.span.end;
            if end == word.len() {
                if let Some(found) = role(head.positions, end) {
                    add(found, vec![original_record(head)], false, false);
                }
                continue;
            }
            let Some((&first, rest)) = head.positions.split_first() else {
                continue;
            };
            let suffixes = graph.starting_at(end);
            if first.is_nominal_tag() && rest.iter().all(|tag| tag.is_nominal_tag()) {
                if previous_verification.0 != end {
                    previous_verification = (end, OnceCell::new(), OnceCell::new());
                }
                let verified = || {
                    previous_verification
                        .1
                        .get_or_init(|| PARTICLE_VERIFIER.verify_exact(&word[..end], &word[end..]))
                        .as_ref()
                };
                for suffix in suffixes.iter().filter(|edge| edge.span.end == word.len()) {
                    let [last] = suffix.positions else {
                        continue;
                    };
                    if matches!(first, Pos::NNG | Pos::NNP)
                        && *last == Pos::XSN
                        && &word[end..] == "적"
                    {
                        add(
                            Role::Adnominal,
                            vec![original_record(head), original_record(suffix)],
                            false,
                            false,
                        );
                    }
                    if !last.is_particle() {
                        continue;
                    }
                    if let Some(found) =
                        verified().and_then(|matched| particle_role(first, *last, end, matched))
                    {
                        add(
                            found,
                            vec![original_record(head), original_record(suffix)],
                            false,
                            false,
                        );
                    }
                }
                let chain_role = previous_verification.2.get_or_init(|| {
                    suffixes
                        .iter()
                        .any(|edge| {
                            (edge.span.end < word.len()
                                || edge.positions.len() > 1
                                || edge.positions == [Pos::XSN])
                                && is_particle_edge(word, edge)
                        })
                        .then(|| verified().and_then(verified_particle_chain_role))
                        .flatten()
                });
                if let Some(found) = *chain_role {
                    let suffixes =
                        particle_suffixes.get_or_init(|| particle_suffix_edges(word, &graph));
                    if suffixes[end].is_some() {
                        let mut records = vec![original_record(head)];
                        let mut at = end;
                        while let Some(edge) = suffixes[at] {
                            records.push(original_record(edge));
                            at = edge.span.end;
                        }
                        add(found, records, false, false);
                    }
                }
            }

            let mut add_predicate = |pos,
                                     root: Option<&Edge<'a>>,
                                     stem: &Edge<'a>,
                                     endings: &[Pos]| {
                let mut add_path = |role, rest: &[&Edge<'a>]| {
                    let records = root
                        .into_iter()
                        .chain([stem])
                        .chain(rest.iter().copied())
                        .map(original_record)
                        .collect();
                    add(role, records, false, pos == Pos::VCP && root.is_some());
                };
                if stem.span.end == word.len() {
                    if let Some(found) =
                        terminal_ending_position(endings).and_then(|last| predicate_role(pos, last))
                    {
                        add_path(found, &[]);
                    }
                    return;
                }
                if endings.iter().any(|tag| *tag != Pos::EP) {
                    return;
                }
                for suffix in graph.starting_at(stem.span.end) {
                    if let Some(found) = terminal_role(pos, suffix) {
                        add_path(found, &[suffix]);
                    } else if suffix.span.end < word.len()
                        && terminal_ending_position(suffix.positions) == Some(Pos::EC)
                        && let Some((offset, '지' | '치')) =
                            word[suffix.span.clone()].char_indices().next_back()
                        && self.has_open_negative_connective_at(
                            word,
                            suffix.span.start + offset..suffix.span.end,
                            &PARTICLE_VERIFIER,
                        )
                    {
                        for particle in graph.starting_at(suffix.span.end) {
                            if particle.span.end == word.len() && particle.positions == [Pos::JX] {
                                add_path(Role::Connective, &[suffix, particle]);
                            }
                        }
                    } else if !suffix.positions.is_empty()
                        && suffix.positions.iter().all(|tag| *tag == Pos::EP)
                    {
                        for ending in graph.starting_at(suffix.span.end) {
                            if let Some(found) = terminal_role(pos, ending) {
                                add_path(found, &[suffix, ending]);
                            }
                        }
                    }
                }
            };
            if first.is_predicate() {
                add_predicate(first, None, head, rest);
            } else if first.is_nominal_tag()
                && rest.iter().all(|tag| tag.is_nominal_tag())
                && let Some(last) = word[..end].chars().next_back()
            {
                if previous_copula.0 != end {
                    let copula_surface = &word[end..];
                    previous_copula = (
                        end,
                        suffixes
                            .iter()
                            .any(|stem| stem.positions.first() == Some(&Pos::VCP))
                            && crate::verify_copula_surface_after_nominal(last, copula_surface),
                    );
                }
                if previous_copula.1 {
                    for stem in suffixes {
                        if let [Pos::VCP, endings @ ..] = stem.positions {
                            add_predicate(Pos::VCP, Some(head), stem, endings);
                        }
                    }
                }
            }
            if matches!(first, Pos::NNG | Pos::XR) && rest.is_empty() {
                for stem in suffixes {
                    if let [derivation @ (Pos::XSV | Pos::XSA), endings @ ..] = stem.positions {
                        add_predicate(*derivation, Some(head), stem, endings);
                    }
                }
            }
        }
        let mut nominal_prefixes = None;
        for suffix in graph.edges() {
            let split = suffix.span.start;
            if split == 0 || suffix.span.end != word.len() {
                continue;
            }
            let [last @ (Pos::JKS | Pos::JKO | Pos::JKG | Pos::JKB)] = suffix.positions else {
                continue;
            };
            if graph.starting_at(0).iter().any(|head| {
                head.span.end == split && head.positions.iter().all(|tag| tag.is_nominal_tag())
            }) {
                continue;
            }
            let prefixes =
                nominal_prefixes.get_or_insert_with(|| nominal_prefix_edges(word, &graph));
            if prefixes[split].is_none() {
                continue;
            }
            let Some(found) = PARTICLE_VERIFIER
                .verify_exact(&word[..split], &word[split..])
                .and_then(|matched| particle_role(Pos::NNG, *last, split, &matched))
            else {
                continue;
            };
            let mut records = vec![original_record(suffix)];
            let mut end = split;
            while let Some(edge) = prefixes[end] {
                records.push(original_record(edge));
                end = edge.span.start;
            }
            records.reverse();
            let competing_whole = graph.starting_at(0).iter().any(|edge| {
                edge.span.end == word.len()
                    && role(edge.positions, word.len()).is_some_and(|whole| whole != found)
            });
            let found = if competing_whole
                || (found == Role::Object && has_competing_subject_boundary(self, &word[..split]))
            {
                Role::UnresolvedParticle
            } else {
                found
            };
            add(found, records, false, false);
        }
        if self.has_go_auxiliary_form(word)
            || self.has_vowel_auxiliary_inflection(word, PredicatePos::Verb)
            || self.has_vowel_auxiliary_inflection(word, PredicatePos::Adjective)
        {
            add(Role::Auxiliary, Vec::new(), true, false);
        }
        if initial + observed > limit {
            return Err(ConstraintUnavailable::NodeLimit {
                actual: initial + observed,
                limit,
            });
        }
        if word.ends_with('게')
            && !paths[initial..]
                .iter()
                .any(|path| path.role == Role::Adverbial)
            && let Some(source) = paths[initial..].iter().find(|path| {
                path.role == Role::Connective
                    && path.predicate_pos() == Some(PredicatePos::Adjective)
                    && path.connective_ending(text) == Some("게")
            })
            && self.has_adjective_ge_adverbial(word)
        {
            if paths.len() == limit {
                return Err(ConstraintUnavailable::NodeLimit {
                    actual: limit.saturating_add(1),
                    limit,
                });
            }
            paths.push(LocalSyntaxPath {
                role: Role::Adverbial,
                ..source.clone()
            });
        }
        if super::ends_in_vowel_connective_surface(word)
            && paths[initial..]
                .iter()
                .any(|path| path.role == Role::Connective)
            && let Some(origins) = known_vowel_connectives().get(word)
        {
            for origin in origins {
                if paths.len() == limit {
                    return Err(ConstraintUnavailable::NodeLimit {
                        actual: limit.saturating_add(1),
                        limit,
                    });
                }
                paths.push(LocalSyntaxPath {
                    token: span.clone(),
                    role: Role::Connective,
                    records: Vec::new(),
                    generated_auxiliary: false,
                    generated_connective: Some(origin),
                    nominal_predicate: false,
                    nominal_hypothesis: false,
                });
            }
        }
        if paths[initial..].iter().all(|path| {
            path.is_nominal_modifier()
                || (path.nominal_predicate
                    && path.records.get(1).is_some_and(|(suffix, _)| {
                        crate::is_omitted_copula_ending(&text[suffix.start..path.token.end])
                    }))
        }) && graph.edges().iter().any(|edge| {
            edge.span.start > 0
                && edge.span.end == word.len()
                && edge
                    .positions
                    .iter()
                    .all(|tag| matches!(*tag, Pos::NNG | Pos::NNP))
        }) {
            let prefixes =
                nominal_prefixes.get_or_insert_with(|| nominal_prefix_edges(word, &graph));
            if prefixes[word.len()].is_some_and(|last| last.span.start > 0) {
                if paths.len() == limit {
                    return Err(ConstraintUnavailable::NodeLimit {
                        actual: limit.saturating_add(1),
                        limit,
                    });
                }
                let mut records = Vec::new();
                let mut end = word.len();
                while let Some(edge) = prefixes[end] {
                    records.push(original_record(edge));
                    end = edge.span.start;
                }
                records.reverse();
                paths.push(LocalSyntaxPath {
                    token: span,
                    role: Role::Nominal,
                    records,
                    generated_auxiliary: false,
                    generated_connective: None,
                    nominal_predicate: false,
                    nominal_hypothesis: true,
                });
            }
        }
        Ok(())
    }
}

fn verified_particle_chain_role(matched: &ParticleMatch) -> Option<LocalSyntaxRole> {
    use LocalSyntaxRole as Role;
    let plural = matched
        .rule_path
        .first()
        .is_some_and(|rule| rule.as_str() == "particle.plural");
    if matched.rule_path.len() < 2 && !plural {
        return None;
    }
    let model = PARTICLE_VERIFIER.model();
    let case = matched.rule_path.iter().rev().find_map(|rule| {
        let kind = model
            .allomorphs
            .iter()
            .find(|form| form.rule_id == *rule && form.role == ParticleRole::Case)?
            .kind;
        match kind {
            ParticleKind::Subject | ParticleKind::HonorificSubject => Some(Role::Subject),
            ParticleKind::Object => Some(Role::Object),
            ParticleKind::Possessive => Some(Role::Genitive),
            ParticleKind::Dative
            | ParticleKind::Locative
            | ParticleKind::Source
            | ParticleKind::Instrumental => Some(Role::Adverbial),
            _ => None,
        }
    });
    case.or(plural.then_some(Role::Nominal))
}

fn is_particle_edge(word: &str, edge: &Edge<'_>) -> bool {
    let Some((&first, rest)) = edge.positions.split_first() else {
        return false;
    };
    // The particle verifier licenses the plural slot that the source marks XSN.
    (first.is_particle() || (first == Pos::XSN && word[edge.span.clone()].starts_with('들')))
        && rest.iter().all(|pos| pos.is_particle())
}

fn particle_suffix_edges<'g, 'a>(
    word: &str,
    graph: &'g EdgeGraph<'a>,
) -> Vec<Option<&'g Edge<'a>>> {
    let end = word.len();
    let mut suffixes = vec![None; end + 1];
    for edge in graph.edges().iter().rev() {
        if (edge.span.end == end || suffixes[edge.span.end].is_some())
            && is_particle_edge(word, edge)
        {
            suffixes[edge.span.start].get_or_insert(edge);
        }
    }
    suffixes
}

fn nominal_prefix_edges<'g, 'a>(word: &str, graph: &'g EdgeGraph<'a>) -> Vec<Option<&'g Edge<'a>>> {
    let mut prefixes = vec![None; word.len() + 1];
    for edge in graph.edges() {
        if (edge.span.start == 0 || prefixes[edge.span.start].is_some())
            && !edge.positions.is_empty()
            && edge
                .positions
                .iter()
                .all(|pos| matches!(*pos, Pos::NNG | Pos::NNP))
        {
            prefixes[edge.span.end].get_or_insert(edge);
        }
    }
    prefixes
}

fn has_competing_subject_boundary(resolver: &ConstraintResolver, stem: &str) -> bool {
    stem.char_indices().skip(1).any(|(start, marker)| {
        let end = start + marker.len_utf8();
        if end == stem.len() || !matches!(marker, '이' | '가') {
            return false;
        }
        // Either spelling can independently explain the case-looking syllable as part of a noun.
        resolver.has_exact_independent_nominal_surface(&stem[..start])
            && resolver.has_exact_common_noun_surface(&stem[end..])
            && !resolver.has_exact_common_noun_surface(&stem[..end])
            && !resolver.has_exact_common_noun_surface(&stem[start..])
            && resolver.has_subject_marked_nominal(&stem[..end])
    })
}
