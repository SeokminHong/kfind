use crate::{ContinuationState, PredicatePos, RuleId, has_final, has_rieul_final};
use kfind_data::{
    COPULA_RA_SUFFIXES, COPULA_RAN, COPULA_REPORTING_AND_RO_ENDINGS, COPULA_STEM_ENDINGS,
    CopulaOmission, EndingSurface as Suffix,
};

mod auxiliary;
mod hao;
mod humble;
mod reo;
mod report;
mod trial;
pub(super) use hao::{
    HAO_ENDINGS, HAO_U, HONORIFIC_HAO_AFTER_ACTION, HONORIFIC_HAO_ENDINGS, SOSEO,
};
pub(super) use reo::is_copula_reo_ending;

pub(crate) fn has_complete_resultative_inflection(text: &str) -> bool {
    auxiliary::verify_resultative(0, text)
        .is_some_and(|matched| matched.consumed_bytes == text.len())
}

#[cfg(feature = "syntax-diagnostics")]
pub(crate) fn has_resultative_vowel_connective(text: &str) -> bool {
    auxiliary::verify_resultative(0, text).is_some_and(|matched| {
        matched.consumed_bytes == text.len()
            && matched
                .rule_path
                .last()
                .is_some_and(|rule| rule.as_str() == "ending.aoeo")
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredicateContinuationMatch {
    /// Byte offset of the verified token end in `anchor + following`.
    pub token_end: usize,
    /// Number of bytes consumed from `following`.
    pub consumed_bytes: usize,
    pub rule_path: Vec<RuleId>,
}

const YAJI: Suffix = suffix("야지", &["ending.necessity-yaji"]);
const YAJI_POLITE: Suffix = suffix("야지요", &["ending.necessity-yaji-polite"]);
const YAJI_CONTRACTED: Suffix = suffix("야죠", &["ending.necessity-yaji-polite"]);
pub(super) const YAJI_ENDINGS: &[Suffix] = &[YAJI, YAJI_POLITE, YAJI_CONTRACTED];
// The abbreviated adnominal also participates in omission and particle competition.

const GO_YO: Suffix = suffix("고요", &["ending.connective-go"]);
const COLLOQUIAL_GU: Suffix = suffix("구", &["ending.connective-go"]);
const DAM: Suffix = suffix("담", &["ending.self-question-dam"]);
const NAM: Suffix = suffix("남", &["ending.self-question-nam"]);
const NEUNDAM: Suffix = suffix("는담", &["ending.self-question-dam"]);
macro_rules! dap_endings {
    ($prefix:literal $(, $prior:literal)*) => {
        &[
            suffix(concat!($prefix, "답니다"), &[$($prior,)* "ending.formal-report-dap"]),
            suffix(concat!($prefix, "답니까"), &[$($prior,)* "ending.formal-report-dap"]),
            suffix(concat!($prefix, "답시고"), &[$($prior,)* "ending.connective-dapsigo"]),
        ]
    };
}

const DAP_ENDINGS: &[Suffix] = dap_endings!("");
const NEUNDAP_ENDINGS: &[Suffix] = dap_endings!("는");
const SIDAP_ENDINGS: &[Suffix] = dap_endings!("시", "ending.honorific");
const SINDAP_ENDINGS: &[Suffix] = dap_endings!("신", "ending.honorific");
const SYEOTDAP_ENDINGS: &[Suffix] = dap_endings!("셨", "ending.honorific", "ending.past");
const SIGETDAP_ENDINGS: &[Suffix] = dap_endings!("시겠", "ending.honorific", "ending.future");
pub(super) const HONORIFIC_DAM: Suffix =
    suffix("시담", &["ending.honorific", "ending.self-question-dam"]);
const HONORIFIC_NDAM: Suffix = suffix("신담", &["ending.honorific", "ending.self-question-dam"]);
const PURPOSE_REO: Suffix = suffix("러", &["ending.purpose-reo"]);
const PROMISE_MA: Suffix = suffix("마", &["ending.promise-ma"]);
const HONORIFIC_PURPOSE_REO: Suffix = suffix("시러", &["ending.honorific", "ending.purpose-reo"]);

const COPULA_COMMON_ENDINGS: [Suffix; COPULA_STEM_ENDINGS.len()] = {
    let mut suffixes = [COPULA_STEM_ENDINGS[0].suffix; COPULA_STEM_ENDINGS.len()];
    let mut index = 1;
    while index < suffixes.len() {
        suffixes[index] = COPULA_STEM_ENDINGS[index].suffix;
        index += 1;
    }
    suffixes
};

const HANGUL_FIRST: u32 = '가' as u32;
const HANGUL_COUNT: usize = ('힣' as u32 - HANGUL_FIRST + 1) as usize;
const HANGUL_BIT_WORDS: usize = HANGUL_COUNT.div_ceil(u64::BITS as usize);
const COPULA_INITIALS: [u64; HANGUL_BIT_WORDS] = copula_initials(false);
const OMITTED_COPULA_INITIALS: [u64; HANGUL_BIT_WORDS] = copula_initials(true);

const fn copula_initials(omitted: bool) -> [u64; HANGUL_BIT_WORDS] {
    let mut initials = [0; HANGUL_BIT_WORDS];
    let mut index = 0;
    while index < COPULA_STEM_ENDINGS.len() {
        let entry = COPULA_STEM_ENDINGS[index];
        if !omitted || !matches!(entry.omission, CopulaOmission::Never) {
            let bytes = entry.suffix.surface.as_bytes();
            // The table uses NFC Hangul syllables as suffix initials.
            let point = ((bytes[0] as u32 & 0x0f) << 12)
                | ((bytes[1] as u32 & 0x3f) << 6)
                | (bytes[2] as u32 & 0x3f);
            let offset = (point - HANGUL_FIRST) as usize;
            assert!(offset < HANGUL_COUNT);
            initials[offset / 64] |= 1 << (offset % 64);
        }
        index += 1;
    }
    initials
}

fn contains_initial(initials: &[u64; HANGUL_BIT_WORDS], character: char) -> bool {
    let offset = (character as u32).wrapping_sub(HANGUL_FIRST) as usize;
    offset < HANGUL_COUNT && initials[offset / 64] & (1 << (offset % 64)) != 0
}

pub(super) fn is_copula_omission_ending(surface: &str) -> bool {
    let bare = surface.strip_prefix('시').unwrap_or(surface);
    bare.strip_prefix('라').is_some_and(|tail| {
        COPULA_RA_SUFFIXES
            .iter()
            .any(|ending| ending.surface == tail)
    }) || matches!(
        bare,
        "더군" | "더군요" | "냐" | "지만" | "지마는" | "예요" | "여요"
    ) || COPULA_STEM_ENDINGS
        .iter()
        .any(|entry| match entry.omission {
            CopulaOmission::Never => false,
            CopulaOmission::Bare => entry.suffix.surface == surface,
            CopulaOmission::BareOrHonorific => entry.suffix.surface == bare,
        })
        || bare == COPULA_RAN.surface
        || COPULA_REPORTING_AND_RO_ENDINGS
            .iter()
            .any(|ending| ending.surface == bare)
}

pub(super) fn starts_common_omitted_copula_ending(character: char) -> bool {
    contains_initial(&OMITTED_COPULA_INITIALS, character)
}
const HONORIFIC_RO_ENDINGS: &[Suffix] = &[
    suffix("시로구나", &["ending.honorific", "ending.copula-ro-final"]),
    suffix("시로구려", &["ending.honorific", "ending.copula-ro-final"]),
    suffix("시로구먼", &["ending.honorific", "ending.copula-ro-final"]),
    suffix("시로군", &["ending.honorific", "ending.copula-ro-final"]),
    suffix(
        "시로군요",
        &[
            "ending.honorific",
            "ending.copula-ro-final",
            "ending.polite-yo",
        ],
    ),
    suffix(
        "시로되",
        &["ending.honorific", "ending.copula-ro-connective"],
    ),
];
const HONORIFIC_YAJI: Suffix = suffix(
    "셔야지",
    &["ending.honorific", "ending.aoeo", "ending.necessity-yaji"],
);
const HONORIFIC_YAJI_POLITE: Suffix = suffix(
    "셔야지요",
    &[
        "ending.honorific",
        "ending.aoeo",
        "ending.necessity-yaji-polite",
    ],
);
const HONORIFIC_YAJI_CONTRACTED: Suffix = suffix(
    "셔야죠",
    &[
        "ending.honorific",
        "ending.aoeo",
        "ending.necessity-yaji-polite",
    ],
);
pub(super) const HONORIFIC_YAJI_ENDINGS: &[Suffix] = &[
    HONORIFIC_YAJI,
    HONORIFIC_YAJI_POLITE,
    HONORIFIC_YAJI_CONTRACTED,
];

const A_OR_EO_SUFFIXES: &[Suffix] = &[
    YAJI,
    YAJI_POLITE,
    YAJI_CONTRACTED,
    suffix("가고", &["ending.auxiliary-gada", "ending.connective-go"]),
    suffix("가게", &["ending.auxiliary-gada", "ending.adverbial-ge"]),
    suffix("가야", &["ending.auxiliary-gada", "ending.connective-ya"]),
    suffix(
        "가면서",
        &["ending.auxiliary-gada", "ending.simultaneous-myeonseo"],
    ),
    suffix("도", &["ending.connective-do"]),
    suffix("야", &["ending.connective-ya"]),
    suffix("요", &["ending.polite-yo"]),
    suffix("라", &["ending.imperative-ra"]),
];
const EXCLAMATIVE_AOEO_RA: Suffix = suffix("라", &["ending.exclamative-aoeora"]);

const A_OR_EO_SEO_SUFFIXES: &[Suffix] = &[
    suffix("서도", &["ending.aoeo-seo", "particle.additive"]),
    suffix("서는", &["ending.aoeo-seo", "particle.topic"]),
    suffix("서", &["ending.aoeo-seo"]),
    suffix("서야", &["ending.aoeo-seoya"]),
];

pub(crate) fn a_or_eo_seo_suffix(following: &str) -> Option<&'static str> {
    A_OR_EO_SEO_SUFFIXES
        .iter()
        .map(|suffix| suffix.surface)
        .filter(|suffix| following.starts_with(suffix))
        .max_by_key(|suffix| suffix.len())
}

const GUN: Suffix = suffix("군", &["ending.final-gun"]);
const GUN_YO: Suffix = suffix("군요", &["ending.final-gun", "ending.polite-yo"]);
const NEUN_GUN: Suffix = suffix("군", &["ending.final-neun-exclamative"]);
const NEUN_GUN_YO: Suffix = suffix(
    "군요",
    &["ending.final-neun-exclamative", "ending.polite-yo"],
);
const NEUN_GUNA: Suffix = suffix("구나", &["ending.final-neun-exclamative"]);
const NEUN_GURYO: Suffix = suffix("구려", &["ending.final-neun-exclamative"]);
const NEUN_GUMEON: Suffix = suffix("구먼", &["ending.final-neun-exclamative"]);
const GUNA: Suffix = suffix("구나", &["ending.final-gu-exclamative"]);
const GURYO: Suffix = suffix("구려", &["ending.final-gu-exclamative"]);
const GUMEON: Suffix = suffix("구먼", &["ending.final-gu-exclamative"]);
const HONORIFIC_GU_EXCLAMATIVES: &[Suffix] = &[
    suffix(
        "시구나",
        &["ending.honorific", "ending.final-gu-exclamative"],
    ),
    suffix(
        "시구려",
        &["ending.honorific", "ending.final-gu-exclamative"],
    ),
    suffix(
        "시구먼",
        &["ending.honorific", "ending.final-gu-exclamative"],
    ),
];
const HONORIFIC_NEUN_GUN: Suffix = suffix(
    "시는군",
    &["ending.honorific", "ending.final-neun-exclamative"],
);
const HONORIFIC_NEUN_GUN_YO: Suffix = suffix(
    "시는군요",
    &[
        "ending.honorific",
        "ending.final-neun-exclamative",
        "ending.polite-yo",
    ],
);
const HONORIFIC_GUN_ENDINGS: &[Suffix] = &[
    suffix("시군", &["ending.honorific", "ending.final-gun"]),
    suffix(
        "셨군",
        &["ending.honorific", "ending.past", "ending.final-gun"],
    ),
    suffix(
        "시겠군",
        &["ending.honorific", "ending.future", "ending.final-gun"],
    ),
    suffix(
        "시군요",
        &["ending.honorific", "ending.final-gun", "ending.polite-yo"],
    ),
    suffix(
        "셨군요",
        &[
            "ending.honorific",
            "ending.past",
            "ending.final-gun",
            "ending.polite-yo",
        ],
    ),
    suffix(
        "시겠군요",
        &[
            "ending.honorific",
            "ending.future",
            "ending.final-gun",
            "ending.polite-yo",
        ],
    ),
];

const DAGA: Suffix = suffix("다가", &["ending.connective-daga"]);

pub(super) const STEM_FIXED_ENDINGS: &[Suffix] = &[
    suffix("고", &["ending.connective-go"]),
    suffix("되", &["ending.connective-doe"]),
    suffix("지", &["ending.connective-ji"]),
    suffix("게", &["ending.adverbial-ge"]),
    suffix("던", &["ending.retrospective-adnominal"]),
    suffix("더니", &["ending.retrospective-connective"]),
    suffix("더라도", &["ending.concessive-deorado"]),
    suffix("도록", &["ending.purpose-dorok"]),
    DAGA,
];

macro_rules! daga_particle_endings {
    ($prefix:literal $(, $prior:literal)*) => {
        &[
            suffix(concat!($prefix, "다가도"), &[$($prior,)* "ending.connective-daga", "particle.additive"]),
            suffix(concat!($prefix, "다가는"), &[$($prior,)* "ending.connective-daganeun"]),
            suffix(concat!($prefix, "다간"), &[$($prior,)* "ending.connective-daganeun"]),
            suffix(concat!($prefix, "단"), &[$($prior,)* "ending.connective-daganeun"]),
        ]
    };
}

const DAGA_PARTICLE_ENDINGS: &[Suffix] = daga_particle_endings!("");
const SI_DAGA_PARTICLE_ENDINGS: &[Suffix] = daga_particle_endings!("시", "ending.honorific");
const SYEOT_DAGA_PARTICLE_ENDINGS: &[Suffix] =
    daga_particle_endings!("셨", "ending.honorific", "ending.past");
const SIGET_DAGA_PARTICLE_ENDINGS: &[Suffix] =
    daga_particle_endings!("시겠", "ending.honorific", "ending.future");

fn starts_with_daga_particle(following: &str) -> bool {
    DAGA_PARTICLE_ENDINGS
        .iter()
        .any(|suffix| following.starts_with(suffix.surface))
}
const DEON_RECOLLECTION: &[Suffix] = &[
    suffix("던가", &["ending.retrospective-question-deon"]),
    suffix("던감", &["ending.retrospective-question-deon"]),
    suffix("던지", &["ending.retrospective-connective-deon"]),
];
const COPULA_DEON: &[Suffix] = &[
    suffix("던", &["ending.retrospective-adnominal"]),
    suffix("던가", &["ending.retrospective-question-deon"]),
    suffix("던감", &["ending.retrospective-question-deon"]),
    suffix("던지", &["ending.retrospective-connective-deon"]),
];

const SI_DEON: &[Suffix] = &[
    suffix(
        "시던",
        &["ending.honorific", "ending.retrospective-adnominal"],
    ),
    suffix(
        "시던가",
        &["ending.honorific", "ending.retrospective-question-deon"],
    ),
    suffix(
        "시던감",
        &["ending.honorific", "ending.retrospective-question-deon"],
    ),
];

macro_rules! retrospective_endings {
    ($prefix:literal $(, $prior:literal)*) => {
        &[
            suffix(concat!($prefix, "더라"), &[$($prior,)* "ending.retrospective-deora"]),
            suffix(concat!($prefix, "더라오"), &[$($prior,)* "ending.retrospective-deora", "ending.hao-reporting-dao"]),
            suffix(concat!($prefix, "더라고"), &[$($prior,)* "ending.retrospective-deora", "ending.quotative-go"]),
            suffix(concat!($prefix, "더라고요"), &[$($prior,)* "ending.retrospective-deora", "ending.quotative-go", "ending.polite-yo"]),
            suffix(concat!($prefix, "더구나"), &[$($prior,)* "ending.retrospective-exclamatory"]),
            suffix(concat!($prefix, "더구려"), &[$($prior,)* "ending.retrospective-exclamatory"]),
            suffix(concat!($prefix, "더구먼"), &[$($prior,)* "ending.retrospective-exclamatory"]),
            suffix(concat!($prefix, "더군"), &[$($prior,)* "ending.final-deogun"]),
            suffix(concat!($prefix, "더냐"), &[$($prior,)* "ending.retrospective-direct-question"]),
            suffix(concat!($prefix, "더뇨"), &[$($prior,)* "ending.retrospective-direct-question"]),
            suffix(concat!($prefix, "더니이까"), &[$($prior,)* "ending.retrospective-direct-question"]),
            suffix(concat!($prefix, "더이까"), &[$($prior,)* "ending.retrospective-direct-question"]),
            suffix(concat!($prefix, "더니라"), &[$($prior,)* "ending.retrospective-direct-final"]),
            suffix(concat!($prefix, "더니이다"), &[$($prior,)* "ending.retrospective-direct-final"]),
            suffix(concat!($prefix, "더이다"), &[$($prior,)* "ending.retrospective-direct-final"]),
            suffix(concat!($prefix, "더람"), &[$($prior,)* "ending.retrospective-direct-final"]),
            suffix(concat!($prefix, "더니"), &[$($prior,)* "ending.retrospective-connective"]),
            suffix(concat!($prefix, "더니마는"), &[$($prior,)* "ending.retrospective-contrast"]),
            suffix(concat!($prefix, "더니만"), &[$($prior,)* "ending.retrospective-contrast"]),
            suffix(concat!($prefix, "더라나"), &[$($prior,)* "ending.retrospective-deora-report"]),
            suffix(concat!($prefix, "더라니"), &[$($prior,)* "ending.retrospective-deora-report"]),
            suffix(concat!($prefix, "더라니까"), &[$($prior,)* "ending.retrospective-deora-report"]),
            suffix(concat!($prefix, "더라며"), &[$($prior,)* "ending.retrospective-deora-report"]),
            suffix(concat!($prefix, "더라면서"), &[$($prior,)* "ending.retrospective-deora-report"]),
            suffix(concat!($prefix, "더라지"), &[$($prior,)* "ending.retrospective-deora-report"]),
            suffix(concat!($prefix, "더라면"), &[$($prior,)* "ending.retrospective-deora-condition"]),
            suffix(concat!($prefix, "더라손"), &[$($prior,)* "ending.retrospective-deora-condition"]),
            suffix(concat!($prefix, "더라도"), &[$($prior,)* "ending.concessive-deorado"]),
            suffix(concat!($prefix, "더군요"), &[$($prior,)* "ending.final-deogun", "ending.polite-yo"]),
            suffix(concat!($prefix, "더라니까요"), &[$($prior,)* "ending.retrospective-deora-report", "ending.polite-yo"]),
        ]
    };
}

const RETROSPECTIVE: &[Suffix] = retrospective_endings!("");
const GET_RETROSPECTIVE: &[Suffix] = retrospective_endings!("겠", "ending.future");
const SI_RETROSPECTIVE: &[Suffix] = retrospective_endings!("시", "ending.honorific");
const SYEOT_RETROSPECTIVE: &[Suffix] =
    retrospective_endings!("셨", "ending.honorific", "ending.past");
const SIGET_RETROSPECTIVE: &[Suffix] =
    retrospective_endings!("시겠", "ending.honorific", "ending.future");
const RYEO_CONJECTURE: &[Suffix] = &[
    suffix("려나", &["ending.conjecture-ryeo"]),
    suffix("려니", &["ending.conjecture-ryeo"]),
    suffix("려니와", &["ending.concessive-ryeoniwa"]),
];

pub(super) const FAMILIAR_QUESTION: Suffix = suffix("니", &["ending.interrogative-ni"]);
pub(super) const NIRA: Suffix = suffix("니라", &["ending.archaic-nira"]);
pub(super) const NEUNIRA: Suffix = suffix("느니라", &["ending.archaic-nira"]);
pub(super) const NEUNI: Suffix = suffix("느니", &["ending.neuni"]);
pub(super) const NEUNIMAN: Suffix = suffix("느니만", &["ending.comparative-neuniman"]);
pub(super) const NEURAGO_ENDINGS: &[Suffix] = &[
    suffix("느라", &["ending.causal-neurago"]),
    suffix("느라고", &["ending.causal-neurago"]),
];
pub(super) const HONORIFIC_NIRA: &[Suffix] = &[
    suffix("시니라", &["ending.honorific", "ending.archaic-nira"]),
    suffix("시느니라", &["ending.honorific", "ending.archaic-nira"]),
];
const JIMAN: Suffix = suffix("지만", &["ending.connective-jiman"]);
const JIMANEUN: Suffix = suffix("지마는", &["ending.connective-jiman"]);
const GEONA: Suffix = suffix("거나", &["ending.connective-geona"]);
const GEONMAN_ENDINGS: &[Suffix] = &[
    suffix("건마는", &["ending.concessive-geonman"]),
    suffix("건만", &["ending.concessive-geonman"]),
];
const HONORIFIC_GEONMAN_ENDINGS: &[Suffix] = &[
    suffix(
        "시건마는",
        &["ending.honorific", "ending.concessive-geonman"],
    ),
    suffix("시건만", &["ending.honorific", "ending.concessive-geonman"]),
];
const IMMEDIATE: Suffix = suffix("자마자", &["ending.connective-jamaja"]);
const HONORIFIC_IMMEDIATE: Suffix = suffix(
    "시자마자",
    &["ending.honorific", "ending.connective-jamaja"],
);
pub(super) const NEGATIVE_TOPIC: Suffix = suffix("진", &["ending.connective-ji", "particle.topic"]);
pub(super) const NEGATIVE_OBJECT: Suffix =
    suffix("질", &["ending.connective-ji", "particle.object"]);
pub(super) const NEGATIVE_WITH_PARTICLE: &[Suffix] = &[
    suffix("지도", &["ending.connective-ji", "particle.additive"]),
    suffix("지는", &["ending.connective-ji", "particle.topic"]),
    suffix("지를", &["ending.connective-ji", "particle.object"]),
];
const HONORIFIC_NEGATIVE_WITH_PARTICLE: &[Suffix] = &[
    suffix(
        "시지도",
        &[
            "ending.honorific",
            "ending.connective-ji",
            "particle.additive",
        ],
    ),
    suffix(
        "시지는",
        &["ending.honorific", "ending.connective-ji", "particle.topic"],
    ),
    suffix(
        "시지를",
        &[
            "ending.honorific",
            "ending.connective-ji",
            "particle.object",
        ],
    ),
];
const HONORIFIC_NEGATIVE_PARTICLES: &[Suffix] = &[
    suffix(
        "시진",
        &["ending.honorific", "ending.connective-ji", "particle.topic"],
    ),
    suffix(
        "시질",
        &[
            "ending.honorific",
            "ending.connective-ji",
            "particle.object",
        ],
    ),
];
const CONCESSIVE_NA: Suffix = suffix("나", &["ending.connective-na"]);
const NAMA: Suffix = suffix("나마", &["ending.concessive-nama"]);
const EUNAMA: Suffix = suffix("으나마", &["ending.concessive-nama"]);
const HONORIFIC_NAMA: Suffix = suffix("시나마", &["ending.honorific", "ending.concessive-nama"]);
const INTERROGATIVE_NA_YO: Suffix = suffix("나요", &["ending.interrogative-na"]);
const INTERROGATIVE_NA: Suffix = suffix("나", &["ending.interrogative-na"]);
const INTERROGATIVE_NA_MANEUN: Suffix = suffix("나마는", &["ending.interrogative-na"]);
const HONORIFIC_INTERROGATIVE_NA_MANEUN: Suffix =
    suffix("시나마는", &["ending.honorific", "ending.interrogative-na"]);
const HONORIFIC_INTERROGATIVE_NA_YO: Suffix =
    suffix("시나요", &["ending.honorific", "ending.interrogative-na"]);
const CONCESSIVE_EUNA: Suffix = suffix("으나", &["ending.connective-na"]);
const HONORIFIC_COORDINATING_ENDINGS: &[Suffix] = &[
    suffix("시며", &["ending.honorific", "ending.coordinate-myeo"]),
    suffix("시지만", &["ending.honorific", "ending.connective-jiman"]),
    suffix("시지마는", &["ending.honorific", "ending.connective-jiman"]),
    suffix("시거나", &["ending.honorific", "ending.connective-geona"]),
    suffix("시나", &["ending.honorific", "ending.connective-na"]),
];
const EUDOE: Suffix = suffix("으되", &["ending.connective-eudoe"]);
const HONORIFIC_FAMILIAR_QUESTION: Suffix =
    suffix("시니", &["ending.honorific", "ending.interrogative-ni"]);

const NE: Suffix = suffix("네", &["ending.final-ne"]);
const NE_YO: Suffix = suffix("네요", &["ending.final-ne", "ending.polite-yo"]);
pub(super) const HONORIFIC_NE_ENDINGS: [Suffix; 2] = [
    suffix("시네", &["ending.honorific", "ending.final-ne"]),
    suffix(
        "시네요",
        &["ending.honorific", "ending.final-ne", "ending.polite-yo"],
    ),
];
const HONORIFIC_PREFINAL_NE_ENDINGS: &[Suffix] = &[
    suffix(
        "셨네",
        &["ending.honorific", "ending.past", "ending.final-ne"],
    ),
    suffix(
        "셨네요",
        &[
            "ending.honorific",
            "ending.past",
            "ending.final-ne",
            "ending.polite-yo",
        ],
    ),
    suffix(
        "시겠네",
        &["ending.honorific", "ending.future", "ending.final-ne"],
    ),
    suffix(
        "시겠네요",
        &[
            "ending.honorific",
            "ending.future",
            "ending.final-ne",
            "ending.polite-yo",
        ],
    ),
];

const PAST_SUFFIXES: &[Suffix] = &[
    DANEUNI,
    DADEONDE,
    DADEONDE_YO,
    PREFINAL_DAMYEON,
    PREFINAL_DAMYEONSEO,
    JI,
    PREFINAL_EUNI,
    PREFINAL_EUNIKKA,
    PREFINAL_EUNIKKANEUN,
    PREFINAL_EUNIKKAN,
    DAGA,
    suffix("자", &["ending.concessive-eotja"]),
    suffix("제", &["ending.dialect-past-je"]),
    NAM,
    NOMINALIZER_EUM,
    suffix("음에랴", &["ending.final-merya"]),
    NOMINALIZER_GI,
    NEGATIVE_TOPIC,
    NEGATIVE_OBJECT,
    GEONA,
    CONCESSIVE_EUNA,
    NE,
    NE_YO,
    PLAIN_QUOTATIVE_ADNOMINAL,
    GUN,
    GUN_YO,
    suffix("습니까", &["ending.formal-interrogative"]),
    suffix("습디까", &["ending.retrospective-interrogative"]),
    suffix("습디다", &["ending.retrospective-declarative"]),
    suffix("어야지", &["ending.necessity-yaji"]),
    suffix("어야지요", &["ending.necessity-yaji-polite"]),
    suffix("어야죠", &["ending.necessity-yaji-polite"]),
    GEON,
    GEODEUN,
    GEODEUN_POLITE,
    GEODEULLANG,
    suffix("습니다", &["ending.polite-declarative"]),
    EUDOE,
    suffix("으면", &["ending.conditional"]),
    suffix("으며", &["ending.coordinate-myeo"]),
    suffix("으면서", &["ending.simultaneous-myeonseo"]),
    JIMAN,
    JIMANEUN,
    suffix("는데", &["ending.connective-neunde"]),
    suffix("다고", &["ending.quotative-go"]),
    suffix("던", &["ending.retrospective-adnominal"]),
    suffix("던들", &["ending.counterfactual-deondeul"]),
    suffix("을", &["ending.future-adnominal"]),
    suffix("다", &["ending.final-da"]),
    suffix("고", &["ending.connective-go"]),
    suffix("어", &["ending.prefinal-eo"]),
    suffix("어도", &["ending.aoeo", "ending.connective-do"]),
    suffix("어야", &["ending.aoeo", "ending.connective-ya"]),
    suffix("어요", &["ending.past-polite-yo"]),
    suffix("게", &["ending.final-ge"]),
];

const GEOTDA: &[Suffix] = &[suffix("것다", &["ending.geotda"])];
macro_rules! goseo_endings {
    ($prefix:literal $(, $prior:literal)*) => {
        &[
            suffix(concat!($prefix, "고서"), &[$($prior,)* "ending.connective-goseo"]),
            suffix(concat!($prefix, "고서야"), &[$($prior,)* "ending.connective-goseo"]),
            suffix(concat!($prefix, "고서는"), &[$($prior,)* "ending.connective-goseo", "particle.topic"]),
        ]
    };
}

const GOSEO: &[Suffix] = goseo_endings!("");
const HONORIFIC_GOSEO: &[Suffix] = goseo_endings!("시", "ending.honorific");

const MAE: Suffix = suffix("매", &["ending.connective-mae"]);
const EUMAE: Suffix = suffix("으매", &["ending.connective-mae"]);
const HONORIFIC_MAE: Suffix = suffix("시매", &["ending.honorific", "ending.connective-mae"]);
const MEURO: &[Suffix] = &[suffix("므로", &["ending.connective-meuro"])];
const EUMEURO: &[Suffix] = &[suffix("으므로", &["ending.connective-meuro"])];
const HONORIFIC_MEURO_ENDINGS: &[Suffix] = &[
    suffix("시므로", &["ending.honorific", "ending.connective-meuro"]),
    suffix(
        "셨으므로",
        &["ending.honorific", "ending.past", "ending.connective-meuro"],
    ),
    suffix(
        "시겠으므로",
        &[
            "ending.honorific",
            "ending.future",
            "ending.connective-meuro",
        ],
    ),
];

const NOMINALIZER_EUM: Suffix = suffix("음", &["ending.nominalizer"]);
const NOMINALIZER_GI: Suffix = suffix("기", &["ending.nominalizer-gi"]);
const NOMINALIZER_GIN: Suffix = suffix("긴", &["ending.nominalizer-gi", "particle.topic"]);
const NOMINALIZER_GIL: Suffix = suffix("길", &["ending.nominalizer-gi", "particle.object"]);
const HONORIFIC_NOMINALIZER_GIN: Suffix = suffix(
    "시긴",
    &[
        "ending.honorific",
        "ending.nominalizer-gi",
        "particle.topic",
    ],
);
const HONORIFIC_NOMINALIZER_GIL: Suffix = suffix(
    "시길",
    &[
        "ending.honorific",
        "ending.nominalizer-gi",
        "particle.object",
    ],
);

const FUTURE_SUFFIXES: &[Suffix] = &[
    DANEUNI,
    DADEONDE,
    DADEONDE_YO,
    suffix("는", &["ending.present-adnominal"]),
    suffix("으며", &["ending.coordinate-myeo"]),
    suffix("으면서", &["ending.simultaneous-myeonseo"]),
    PREFINAL_DAMYEON,
    PREFINAL_DAMYEONSEO,
    PREFINAL_EUNI,
    PREFINAL_EUNIKKA,
    PREFINAL_EUNIKKANEUN,
    PREFINAL_EUNIKKAN,
    NAM,
    JI,
    NOMINALIZER_EUM,
    suffix("음에랴", &["ending.final-merya"]),
    NOMINALIZER_GI,
    NEGATIVE_TOPIC,
    NEGATIVE_OBJECT,
    GEONA,
    CONCESSIVE_EUNA,
    NE,
    NE_YO,
    PLAIN_QUOTATIVE_ADNOMINAL,
    GUN,
    GUN_YO,
    suffix("습니까", &["ending.formal-interrogative"]),
    suffix("습디까", &["ending.retrospective-interrogative"]),
    suffix("습디다", &["ending.retrospective-declarative"]),
    suffix("습니다", &["ending.polite-declarative"]),
    EUDOE,
    JIMAN,
    JIMANEUN,
    suffix("는데", &["ending.connective-neunde"]),
    suffix("다", &["ending.final-da"]),
    suffix("고", &["ending.connective-go"]),
    suffix("어", &["ending.prefinal-eo"]),
    suffix("어요", &["ending.aoeo", "ending.polite-yo"]),
];

const PREFINAL_EUNI: Suffix = suffix("으니", &["ending.connective-ni"]);
const PREFINAL_EUNIKKA: Suffix = suffix("으니까", &["ending.connective-ni"]);
const PREFINAL_EUNIKKANEUN: Suffix = suffix("으니까는", &["ending.connective-ni"]);
const PREFINAL_EUNIKKAN: Suffix = suffix("으니깐", &["ending.connective-ni"]);
pub(super) const HONORIFIC_CAUSAL_NI: &[Suffix] = &[
    suffix("시니까는", &["ending.honorific", "ending.connective-ni"]),
    suffix("시니까", &["ending.honorific", "ending.connective-ni"]),
    suffix("시니깐", &["ending.honorific", "ending.connective-ni"]),
];
const DECLARATIVE_MYEONSEO: Suffix = suffix("면서", &["ending.quotative-myeonseo"]);
const DECLARATIVE_NEUNDE: Suffix = suffix("는데", &["ending.quotative-neunde"]);
const DECLARATIVE_GO: Suffix = suffix("고", &["ending.quotative-go"]);
const DECLARATIVE_NEUNI: Suffix = suffix("느니", &["ending.quotative-daneuni"]);
const DANEUNI: Suffix = suffix("다느니", &["ending.quotative-daneuni"]);
const DECLARATIVE_ADNOMINAL: Suffix = suffix("는", &["ending.quotative-adnominal"]);
const PLAIN_QUOTATIVE_ADNOMINAL: Suffix = suffix("다는", &["ending.quotative-adnominal"]);
const DECLARATIVE_NEUN_GUN_YO: Suffix = suffix(
    "는군요",
    &[
        "ending.quotative-adnominal",
        "ending.final-neun-exclamative",
        "ending.polite-yo",
    ],
);
const DECLARATIVE_RETROSPECTIVE: Suffix = suffix("던", &["ending.quotative-retrospective"]);
const DECLARATIVE_DEONDE: Suffix = suffix("던데", &["ending.quotative-deonde"]);
const DECLARATIVE_DEONDE_YO: Suffix =
    suffix("던데요", &["ending.quotative-deonde", "ending.polite-yo"]);
const DADEONDE: Suffix = suffix("다던데", &["ending.quotative-deonde"]);
const DADEONDE_YO: Suffix = suffix("다던데요", &["ending.quotative-deonde", "ending.polite-yo"]);
const DECLARATIVE_DEORA: Suffix = suffix("더라", &["ending.quotative-deora"]);
const DECLARATIVE_DEONI: Suffix = suffix("더니", &["ending.retrospective-connective"]);
const DECLARATIVE_DEONIMAN: Suffix = suffix("더니만", &["ending.retrospective-contrast"]);
const DECLARATIVE_DEONIMANEUN: Suffix = suffix("더니마는", &["ending.retrospective-contrast"]);
const DECLARATIVE_CONDITIONAL: Suffix = suffix("면", &["ending.conditional"]);
const DAMANEUN: Suffix = suffix("다마는", &["ending.concessive-damaneun"]);
const DAMAN: Suffix = suffix("다만", &["ending.concessive-damaneun"]);
const MANEUN: Suffix = suffix("마는", &["ending.concessive-damaneun"]);
const MAN: Suffix = suffix("만", &["ending.concessive-damaneun"]);
const DECLARATIVE_SON: Suffix = suffix("손", &["ending.concessive-dason"]);
const PREFINAL_DAMYEON: Suffix = suffix("다면", &["ending.conditional"]);
const PREFINAL_DAMYEONSEO: Suffix = suffix("다면서", &["ending.quotative-myeonseo"]);
const DECLARATIVE_NI: Suffix = suffix("니", &["ending.quotative-ni"]);
const DANI: Suffix = suffix("다니", &["ending.quotative-ni"]);
const DECLARATIVE_NA: Suffix = suffix("나", &["ending.quotative-na"]);
const DANA: Suffix = suffix("다나", &["ending.quotative-na"]);
const DANDA: Suffix = suffix("단다", &["ending.quotative-danda"]);
const DECLARATIVE_NIKKA: Suffix = suffix("니까", &["ending.quotative-nikka"]);
const DECLARATIVE_NIKKANEUN: Suffix =
    suffix("니까는", &["ending.quotative-nikka", "particle.topic"]);
const DECLARATIVE_NIKKAYO: Suffix =
    suffix("니까요", &["ending.quotative-nikka", "ending.polite-yo"]);
const DANIKKA_ENDINGS: &[Suffix] = &[
    suffix("다니까", &["ending.quotative-nikka"]),
    suffix("다니까는", &["ending.quotative-nikka", "particle.topic"]),
    suffix("다니까요", &["ending.quotative-nikka", "ending.polite-yo"]),
];
const DECLARATIVE_MYEO: Suffix = suffix("며", &["ending.quotative-myeo"]);
const DECLARATIVE_JI: Suffix = suffix("지", &["ending.quotative-ji"]);
const DECLARATIVE_NE: Suffix = suffix("네", &["ending.final-ne"]);
const DECLARATIVE_NE_YO: Suffix = suffix("네요", &["ending.final-ne", "ending.polite-yo"]);
const DECLARATIVE_O: Suffix = suffix("오", &["ending.hao-reporting-dao"]);
const DAO: &[Suffix] = &[suffix("다오", &["ending.hao-reporting-dao"])];
const HONORIFIC_DAO: &[Suffix] = &[
    suffix(
        "신다오",
        &[
            "ending.honorific",
            "ending.declarative",
            "ending.hao-reporting-dao",
        ],
    ),
    suffix("시다오", &["ending.honorific", "ending.hao-reporting-dao"]),
    suffix(
        "셨다오",
        &[
            "ending.honorific",
            "ending.past",
            "ending.hao-reporting-dao",
        ],
    ),
    suffix(
        "시겠다오",
        &[
            "ending.honorific",
            "ending.future",
            "ending.hao-reporting-dao",
        ],
    ),
];
const HONORIFIC_NIEUN_DAO: &[Suffix] = &[suffix(
    "다오",
    &["ending.declarative", "ending.hao-reporting-dao"],
)];
const NEGATIVE_RAO: &[Suffix] = &[suffix("라오", &["ending.copula-ra-final"])];

const JI: Suffix = suffix("지", &["ending.confirmation-jiyo"]);
const JIYO: Suffix = suffix("지요", &["ending.confirmation-jiyo"]);
const JYO: Suffix = suffix("죠", &["ending.confirmation-jiyo"]);
const CONFIRMATION_JIYO: &[Suffix] = &[JIYO, JYO];
const HONORIFIC_JIYO: &[Suffix] = &[
    suffix("시지요", &["ending.honorific", "ending.confirmation-jiyo"]),
    suffix("시죠", &["ending.honorific", "ending.confirmation-jiyo"]),
    suffix(
        "셨지요",
        &[
            "ending.honorific",
            "ending.past",
            "ending.confirmation-jiyo",
        ],
    ),
    suffix(
        "셨죠",
        &[
            "ending.honorific",
            "ending.past",
            "ending.confirmation-jiyo",
        ],
    ),
    suffix(
        "시겠지요",
        &[
            "ending.honorific",
            "ending.future",
            "ending.confirmation-jiyo",
        ],
    ),
    suffix(
        "시겠죠",
        &[
            "ending.honorific",
            "ending.future",
            "ending.confirmation-jiyo",
        ],
    ),
    suffix(
        "셨겠지요",
        &[
            "ending.honorific",
            "ending.past",
            "ending.future",
            "ending.confirmation-jiyo",
        ],
    ),
    suffix(
        "셨겠죠",
        &[
            "ending.honorific",
            "ending.past",
            "ending.future",
            "ending.confirmation-jiyo",
        ],
    ),
];
const PAST_FUTURE_JIYO: &[Suffix] = &[
    suffix("겠지요", &["ending.future", "ending.confirmation-jiyo"]),
    suffix("겠죠", &["ending.future", "ending.confirmation-jiyo"]),
];

const HONORIFIC_FORMAL: Suffix =
    suffix("십시오", &["ending.honorific", "ending.imperative-formal"]);
const HONORIFIC_FORMAL_SHORT: Suffix = suffix(
    "십쇼",
    &["ending.honorific", "ending.imperative-formal-short"],
);
const HONORIFIC_PROPOSITIVE: Suffix = suffix("십시다", &["ending.honorific", "ending.propositive"]);
const PROPOSITIVE_SE: Suffix = suffix("세", &["ending.propositive-se"]);
const PROPOSITIVE_SENA: Suffix = suffix("세나", &["ending.propositive-se"]);
const DIRECTIVE_RAM: Suffix = suffix("람", &["ending.directive-ram"]);
const RYEOM_IMPERATIVES: &[Suffix] = &[
    suffix("렴", &["ending.imperative-ryeom"]),
    suffix("려무나", &["ending.imperative-ryeom"]),
    suffix("려마", &["ending.imperative-ryeom"]),
];
const RYEON_QUESTION: Suffix = suffix("련", &["ending.interrogative-ryeon"]);
const HONORIFIC_EARNEST_REQUEST: Suffix = suffix(
    "십시사",
    &["ending.honorific", "ending.earnest-request-sisa"],
);
pub(super) const INTENTIVE: Suffix = suffix("려", &["ending.intentive-ryeo"]);
const INTENTIVE_RYEOGO: Suffix = suffix("려고", &["ending.intentive-ryeogo"]);
const HONORIFIC_INTENTIVE_RYEOGO: Suffix =
    suffix("시려고", &["ending.honorific", "ending.intentive-ryeogo"]);
pub(super) const CONDITIONAL: Suffix = suffix("면", &["ending.conditional"]);
pub(super) const NORA_CONNECTIVES: &[Suffix] = &[
    suffix("노라니", &["ending.causal-norani"]),
    suffix("노라니까", &["ending.causal-norani"]),
    suffix("노라면", &["ending.conditional-noramyeon"]),
];
pub(super) const HONORIFIC_NORAMYEON: Suffix = suffix(
    "시노라면",
    &["ending.honorific", "ending.conditional-noramyeon"],
);
pub(super) const NONI: Suffix = suffix("노니", &["ending.archaic-noni"]);
pub(super) const HONORIFIC_NONI: Suffix =
    suffix("시노니", &["ending.honorific", "ending.archaic-noni"]);
pub(super) const COORDINATE: Suffix = suffix("며", &["ending.coordinate-myeo"]);
pub(super) const INTENTIVE_CONDITIONAL: Suffix = suffix("려면", &["ending.intentive-ryeomyeon"]);
pub(super) const INTENTIVE_RYEODEUN: Suffix = suffix("려든", &["ending.intentive-ryeodeun"]);
pub(super) const HONORIFIC_INTENTIVE_CONDITIONAL: Suffix = suffix(
    "시려면",
    &["ending.honorific", "ending.intentive-ryeomyeon"],
);

pub(super) const HONORIFIC_BIEUP_ENDINGS: &[Suffix] = &[
    HONORIFIC_FORMAL,
    HONORIFIC_FORMAL_SHORT,
    HONORIFIC_PROPOSITIVE,
    HONORIFIC_EARNEST_REQUEST,
];
const GEODEUN: Suffix = suffix("거든", &["ending.geodeun"]);
const GEODEUN_POLITE: Suffix = suffix("거든요", &["ending.geodeun-polite"]);
const GEODEULLANG: Suffix = suffix("거들랑", &["ending.geodeun"]);
const GEON: Suffix = suffix("건", &["ending.geodeun-short"]);
const HONORIFIC_GEODEUN: Suffix = suffix("시거든", &["ending.honorific", "ending.geodeun"]);
const HONORIFIC_GEODEUN_POLITE: Suffix =
    suffix("시거든요", &["ending.honorific", "ending.geodeun-polite"]);
const HONORIFIC_GEODEULLANG: Suffix = suffix("시거들랑", &["ending.honorific", "ending.geodeun"]);
const HONORIFIC_GEON: Suffix = suffix("시건", &["ending.honorific", "ending.geodeun-short"]);

pub(super) const GEODEUN_ENDINGS: &[Suffix] = &[GEODEUN, GEODEUN_POLITE, GEODEULLANG, GEON];
pub(super) const HONORIFIC_GEODEUN_ENDINGS: &[Suffix] = &[
    HONORIFIC_GEODEUN,
    HONORIFIC_GEODEUN_POLITE,
    HONORIFIC_GEODEULLANG,
    HONORIFIC_GEON,
];

pub(super) const POLITE_HONORIFIC_ENDINGS: &[Suffix] = &[
    suffix("시어요", &["ending.honorific", "ending.polite-imperative"]),
    suffix("셔요", &["ending.honorific", "ending.polite-imperative"]),
    suffix("세요", &["ending.honorific", "ending.polite-imperative"]),
];

pub(super) const HONORIFIC_VOWEL_CONNECTIVES: &[Suffix] = &[
    suffix(
        "시어야만",
        &["ending.honorific", "ending.aoeo", "ending.necessity-yaman"],
    ),
    suffix(
        "셔야만",
        &[
            "ending.honorific",
            "contraction.i-eo",
            "ending.aoeo",
            "ending.necessity-yaman",
        ],
    ),
    suffix("시어서", &["ending.honorific", "ending.aoeo-seo"]),
    suffix(
        "셔서",
        &["ending.honorific", "contraction.i-eo", "ending.aoeo-seo"],
    ),
    suffix(
        "시어도",
        &["ending.honorific", "ending.aoeo", "ending.connective-do"],
    ),
    suffix(
        "셔도",
        &[
            "ending.honorific",
            "contraction.i-eo",
            "ending.aoeo",
            "ending.connective-do",
        ],
    ),
];

pub(super) const HONORIFIC_CONNECTIVE_BASES: &[(&str, &[&str])] = &[
    ("시어", &["ending.honorific", "ending.aoeo"]),
    (
        "셔",
        &["ending.honorific", "contraction.i-eo", "ending.aoeo"],
    ),
];

const EU_SUFFIXES: &[Suffix] = &[
    suffix("시구", &["ending.honorific", "ending.connective-go"]),
    suffix(
        "셨구",
        &["ending.honorific", "ending.past", "ending.connective-go"],
    ),
    suffix(
        "시겠구",
        &["ending.honorific", "ending.future", "ending.connective-go"],
    ),
    suffix("시남", &["ending.honorific", "ending.self-question-nam"]),
    suffix("시것다", &["ending.honorific", "ending.geotda"]),
    suffix(
        "셨것다",
        &["ending.honorific", "ending.past", "ending.geotda"],
    ),
    suffix("시게", &["ending.honorific", "ending.adverbial-ge"]),
    suffix(
        "셨게",
        &["ending.honorific", "ending.past", "ending.final-ge"],
    ),
    suffix(
        "십니까",
        &["ending.honorific", "ending.formal-interrogative"],
    ),
    suffix(
        "십디까",
        &["ending.honorific", "ending.retrospective-interrogative"],
    ),
    suffix(
        "십디다",
        &["ending.honorific", "ending.retrospective-declarative"],
    ),
    suffix(
        "셨습니까",
        &[
            "ending.honorific",
            "ending.past",
            "ending.formal-interrogative",
        ],
    ),
    suffix(
        "셨습디까",
        &[
            "ending.honorific",
            "ending.past",
            "ending.retrospective-interrogative",
        ],
    ),
    suffix(
        "셨습디다",
        &[
            "ending.honorific",
            "ending.past",
            "ending.retrospective-declarative",
        ],
    ),
    suffix(
        "시겠습니까",
        &[
            "ending.honorific",
            "ending.future",
            "ending.formal-interrogative",
        ],
    ),
    suffix(
        "시겠습디까",
        &[
            "ending.honorific",
            "ending.future",
            "ending.retrospective-interrogative",
        ],
    ),
    suffix(
        "시겠습디다",
        &[
            "ending.honorific",
            "ending.future",
            "ending.retrospective-declarative",
        ],
    ),
    HONORIFIC_YAJI,
    HONORIFIC_YAJI_POLITE,
    HONORIFIC_YAJI_CONTRACTED,
    HONORIFIC_GEODEUN,
    HONORIFIC_GEODEUN_POLITE,
    HONORIFIC_GEODEULLANG,
    HONORIFIC_GEON,
    suffix(
        "셨건",
        &["ending.honorific", "ending.past", "ending.geodeun-short"],
    ),
    suffix(
        "셨거든",
        &["ending.honorific", "ending.past", "ending.geodeun"],
    ),
    suffix(
        "셨거든요",
        &["ending.honorific", "ending.past", "ending.geodeun-polite"],
    ),
    suffix(
        "셨거들랑",
        &["ending.honorific", "ending.past", "ending.geodeun"],
    ),
    HONORIFIC_FORMAL,
    HONORIFIC_FORMAL_SHORT,
    HONORIFIC_PROPOSITIVE,
    HONORIFIC_EARNEST_REQUEST,
    INTENTIVE,
    INTENTIVE_RYEOGO,
    HONORIFIC_INTENTIVE_RYEOGO,
    INTENTIVE_CONDITIONAL,
    INTENTIVE_RYEODEUN,
    HONORIFIC_INTENTIVE_CONDITIONAL,
    suffix("면서", &["ending.simultaneous-myeonseo"]),
    suffix("려던", &["ending.intentive-adnominal"]),
    PURPOSE_REO,
    HONORIFIC_PURPOSE_REO,
    CONCESSIVE_NA,
    suffix("시오", &["ending.imperative-sio"]),
    suffix("쇼", &["ending.imperative-sio-short"]),
    suffix(
        "시겠습니다",
        &[
            "ending.honorific",
            "ending.future",
            "ending.polite-declarative",
        ],
    ),
    suffix(
        "셨습니다",
        &[
            "ending.honorific",
            "ending.past",
            "ending.polite-declarative",
        ],
    ),
    suffix(
        "셨다",
        &["ending.honorific", "ending.past", "ending.final-da"],
    ),
    suffix(
        "셨어",
        &["ending.honorific", "ending.past", "ending.prefinal-eo"],
    ),
    suffix(
        "셨어요",
        &["ending.honorific", "ending.past", "ending.past-polite-yo"],
    ),
    suffix(
        "시겠어",
        &["ending.honorific", "ending.future", "ending.prefinal-eo"],
    ),
    suffix(
        "시겠어요",
        &[
            "ending.honorific",
            "ending.future",
            "ending.aoeo",
            "ending.polite-yo",
        ],
    ),
    suffix(
        "셨던",
        &[
            "ending.honorific",
            "ending.past",
            "ending.retrospective-adnominal",
        ],
    ),
    suffix(
        "셨고",
        &["ending.honorific", "ending.past", "ending.connective-go"],
    ),
    suffix("십니다", &["ending.honorific", "ending.polite-declarative"]),
    suffix("시다", &["ending.honorific", "ending.final-da"]),
    suffix("시는", &["ending.honorific", "ending.present-adnominal"]),
    suffix("시고", &["ending.honorific", "ending.connective-go"]),
    suffix("시면", &["ending.honorific", "ending.conditional"]),
    suffix(
        "시면서",
        &["ending.honorific", "ending.simultaneous-myeonseo"],
    ),
    suffix("신", &["ending.honorific", "ending.past-adnominal"]),
    suffix("실", &["ending.honorific", "ending.future-adnominal"]),
    CONDITIONAL,
    COORDINATE,
    suffix("니까는", &["ending.connective-ni"]),
    suffix("니까", &["ending.connective-ni"]),
    suffix("니깐", &["ending.connective-ni"]),
    suffix("니", &["ending.connective-ni"]),
];

macro_rules! rieul_endings {
    ($prefix:literal, [$($prior:literal),*] $(, $extension:expr)* $(,)?) => {
        &[
            $($extension,)*
            suffix(concat!($prefix, "지"), &[$($prior,)* "ending.doubt-rieulji"]),
            suffix(concat!($prefix, "지는"), &[$($prior,)* "ending.doubt-rieulji", "particle.topic"]),
            suffix(concat!($prefix, "지와"), &[$($prior,)* "ending.doubt-rieulji", "particle.comitative"]),
            suffix(concat!($prefix, "지의"), &[$($prior,)* "ending.doubt-rieulji", "particle.genitive"]),
            suffix(concat!($prefix, "지에"), &[$($prior,)* "ending.doubt-rieulji", "particle.locative"]),
            suffix(concat!($prefix, "지에는"), &[$($prior,)* "ending.doubt-rieulji", "particle.locative", "particle.topic"]),
            suffix(concat!($prefix, "지에도"), &[$($prior,)* "ending.doubt-rieulji", "particle.locative", "particle.additive"]),
            suffix(concat!($prefix, "지요"), &[$($prior,)* "ending.doubt-rieulji"]),
            suffix(concat!($prefix, "는지"), &[$($prior,)* "ending.doubt-rieulneunji"]),
            suffix(concat!($prefix, "는지는"), &[$($prior,)* "ending.doubt-rieulneunji", "particle.topic"]),
            suffix(concat!($prefix, "는지와"), &[$($prior,)* "ending.doubt-rieulneunji", "particle.comitative"]),
            suffix(concat!($prefix, "는지의"), &[$($prior,)* "ending.doubt-rieulneunji", "particle.genitive"]),
            suffix(concat!($prefix, "는지에"), &[$($prior,)* "ending.doubt-rieulneunji", "particle.locative"]),
            suffix(concat!($prefix, "는지에는"), &[$($prior,)* "ending.doubt-rieulneunji", "particle.locative", "particle.topic"]),
            suffix(concat!($prefix, "는지에도"), &[$($prior,)* "ending.doubt-rieulneunji", "particle.locative", "particle.additive"]),
            suffix(concat!($prefix, "는지요"), &[$($prior,)* "ending.doubt-rieulneunji"]),
            suffix(concat!($prefix, "걸"), &[$($prior,)* "ending.conjecture-rieulgeol"]),
            suffix(concat!($prefix, "걸요"), &[$($prior,)* "ending.conjecture-rieulgeol"]),
            suffix(concat!($prefix, "거나"), &[$($prior,)* "ending.interrogative-rieulgeona"]),
            suffix(concat!($prefix, "까"), &[$($prior,)* "ending.interrogative-rieulkka"]),
            suffix(concat!($prefix, "꼬"), &[$($prior,)* "ending.interrogative-rieulkko"]),
            suffix(concat!($prefix, "런가"), &[$($prior,)* "ending.interrogative-rieulreonga"]),
            suffix(concat!($prefix, "러니"), &[$($prior,)* "ending.retrospective-rieulreoni"]),
            suffix(concat!($prefix, "러라"), &[$($prior,)* "ending.conjecture-rieulreora"]),
            suffix(concat!($prefix, "라"), &[$($prior,)* "ending.concern-rieulra"]),
            suffix(concat!($prefix, "라고"), &[$($prior,)* "ending.doubt-rieulrago"]),
            suffix(concat!($prefix, "레라"), &[$($prior,)* "ending.conjecture-rieulrera"]),
            suffix(concat!($prefix, "레"), &[$($prior,)* "ending.conjecture-rieulre"]),
            suffix(concat!($prefix, "세"), &[$($prior,)* "ending.final-rieulse"]),
            suffix(concat!($prefix, "세라"), &[$($prior,)* "ending.concern-rieulsera"]),
            suffix(concat!($prefix, "수록"), &[$($prior,)* "ending.connective-rieulsurok"]),
            suffix(concat!($prefix, "뿐더러"), &[$($prior,)* "ending.connective-rieulppundeoreo"]),
            suffix(concat!($prefix, "망정"), &[$($prior,)* "ending.concessive-rieul"]),
            suffix(concat!($prefix, "지라도"), &[$($prior,)* "ending.concessive-rieul"]),
            suffix(concat!($prefix, "지언정"), &[$($prior,)* "ending.concessive-rieul"]),
            suffix(concat!($prefix, "밖에"), &[$($prior,)* "ending.final-rieulbakke"]),
            suffix(concat!($prefix, "쏘냐"), &[$($prior,)* "ending.interrogative-rieulssonya"]),
            suffix(concat!($prefix, "지니"), &[$($prior,)* "ending.connective-rieuljini"]),
            suffix(concat!($prefix, "지나"), &[$($prior,)* "ending.contrast-rieuljina"]),
            suffix(concat!($prefix, "지며"), &[$($prior,)* "ending.coordinate-rieuljimyeo"]),
            suffix(concat!($prefix, "시"), &[$($prior,)* "ending.connective-rieulsi"]),
            suffix(concat!($prefix, "시고"), &[$($prior,)* "ending.exclamative-rieulsigo"]),
            suffix(concat!($prefix, "지어다"), &[$($prior,)* "ending.imperative-rieuljieoda"]),
            suffix(concat!($prefix, "깝쇼"), &[$($prior,)* "ending.question-rieulkapsyo"]),
            suffix(concat!($prefix, "새"), &[$($prior,)* "ending.causal-rieulsae"]),
            suffix(concat!($prefix, "작시면"), &[$($prior,)* "ending.conditional-rieuljaksimyeon"]),
            suffix(concat!($prefix, "진대"), &[$($prior,)* "ending.conditional-rieuljindae"]),
            suffix(concat!($prefix, "진대는"), &[$($prior,)* "ending.conditional-rieuljindaeneun"]),
            suffix(concat!($prefix, "진댄"), &[$($prior,)* "ending.conditional-rieuljindaeneun"]),
            suffix(concat!($prefix, "세말이지"), &[$($prior,)* "ending.contrast-rieulse-maliji"]),
            suffix(concat!($prefix, "진저"), &[$($prior,)* "ending.final-rieuljinjeo"]),
            suffix(concat!($prefix, "지로다"), &[$($prior,)* "ending.final-rieuljiroda"]),
            suffix(concat!($prefix, "지라"), &[$($prior,)* "ending.final-rieuljira"]),
            suffix(concat!($prefix, "지니라"), &[$($prior,)* "ending.final-rieuljinira"]),
            suffix(concat!($prefix, "런고"), &[$($prior,)* "ending.interrogative-rieulreongo"]),
            suffix(concat!($prefix, "쏜가"), &[$($prior,)* "ending.interrogative-rieulssonga"]),
            suffix(concat!($prefix, "락"), &[$($prior,)* "ending.near-rieulrak"]),
            suffix(concat!($prefix, "까요"), &[$($prior,)* "ending.interrogative-rieulkka", "ending.polite-yo"]),
        ]
    };
}

macro_rules! present_rieul_endings {
    ($prefix:literal $(, $prior:literal)*) => {
        rieul_endings!($prefix, [$($prior),*],
            suffix(concat!($prefix, "사"), &[$($prior,)* "ending.exclamative-rieulsa"]),
            suffix(concat!($prefix, "데라니"), &[$($prior,)* "ending.exclamative-rieulderani"]),
            suffix(concat!($prefix, "래"), &[$($prior,)* "ending.intent-rieulrae"]),
            suffix(concat!($prefix, "래요"), &[$($prior,)* "ending.intent-rieulrae", "ending.polite-yo"]),
            suffix(concat!($prefix, "라치면"), &[$($prior,)* "ending.conditional-rieulrachimyeon"]),
            suffix(concat!($prefix, "라면"), &[$($prior,)* "ending.colloquial-rieulramyeon"]),
        )
    };
}

const RIEUL_FINAL: &[Suffix] = present_rieul_endings!("");
const PAST_RIEUL_FINAL: &[Suffix] = rieul_endings!("을", []);
const HONORIFIC_RIEUL_FINAL: &[Suffix] = present_rieul_endings!("실", "ending.honorific");
const HONORIFIC_PAST_RIEUL_FINAL: &[Suffix] =
    rieul_endings!("셨을", ["ending.honorific", "ending.past"]);

const BIEUP_FINAL: &[Suffix] = &[
    suffix("니다", &["ending.polite-declarative"]),
    suffix("니까", &["ending.formal-interrogative"]),
    suffix("디까", &["ending.retrospective-interrogative"]),
    suffix("디다", &["ending.retrospective-declarative"]),
];

macro_rules! formal_bieup_extensions {
    ($prefix:literal $(, $prior:literal)*) => {
        &[
            suffix(concat!($prefix, "네"), &[$($prior,)* "ending.formal-boast-ne"]),
            suffix(concat!($prefix, "늰다"), &[$($prior,)* "ending.formal-declarative-neunda"]),
            suffix(concat!($prefix, "딘다"), &[$($prior,)* "ending.formal-retrospective-dinda"]),
            suffix(concat!($prefix, "지요"), &[$($prior,)* "ending.formal-confirmation-jiyo"]),
            suffix(concat!($prefix, "죠"), &[$($prior,)* "ending.formal-confirmation-jiyo"]),
        ]
    };
}

const BIEUP_EXTENSIONS: &[Suffix] = formal_bieup_extensions!("");
const SEUP_EXTENSIONS: &[Suffix] = formal_bieup_extensions!("습");
const GET_SEUP_EXTENSIONS: &[Suffix] = formal_bieup_extensions!("겠습", "ending.future");
const SIP_EXTENSIONS: &[Suffix] = formal_bieup_extensions!("십", "ending.honorific");
const SYEOT_SEUP_EXTENSIONS: &[Suffix] =
    formal_bieup_extensions!("셨습", "ending.honorific", "ending.past");
const SIGET_SEUP_EXTENSIONS: &[Suffix] =
    formal_bieup_extensions!("시겠습", "ending.honorific", "ending.future");

macro_rules! directive_endings {
    ($prefix:literal, $base:expr, $quote:expr; $($tail:literal),*) => {
        &[
            suffix($prefix, $base),
            $(
                suffix(concat!($prefix, $tail), $quote),
            )*
        ]
    };
}

macro_rules! all_directive_endings {
    ($prefix:literal $(, $prior:literal)*) => {
        directive_endings!(
            $prefix,
            &[$($prior,)* "ending.directive-ra"],
            &[$($prior,)* "ending.directive-quotative"];
                "거나", "거든", "거든요", "거들랑", "고", "고요", "기에", "나", "네", "는", "는구나", "는군", "는군요", "는데", "는데요", "느니", "니", "니까", "니까는", "니까요", "니깐", "니요", "더군", "더군요", "더니", "더라", "던", "던가", "던데", "던데요", "데", "든지", "며", "면", "면서", "손", "오", "지", "죠"
        )
    };
}

const DIRECTIVE_ENDINGS: &[Suffix] = all_directive_endings!("라");
const HONORIFIC_DIRECTIVE_ENDINGS: &[Suffix] = all_directive_endings!("시라", "ending.honorific");

macro_rules! prospective_suffixes {
    ($prefix:literal $(, $rule:literal)*) => {
        &[
            suffix(concat!($prefix, "랴"), &[$($rule,)* "ending.rya"]),
            suffix(concat!($prefix, "렷다"), &[$($rule,)* "ending.ryeotda"]),
            suffix(concat!($prefix, "리"), &[$($rule,)* "ending.prospective-final"]),
            suffix(concat!($prefix, "리라"), &[$($rule,)* "ending.prospective-final"]),
            suffix(concat!($prefix, "리라오"), &[$($rule,)* "ending.prospective-final", "ending.hao-reporting-dao"]),
            suffix(concat!($prefix, "리라고"), &[$($rule,)* "ending.prospective-quotative"]),
            suffix(concat!($prefix, "리다"), &[$($rule,)* "ending.prospective-final"]),
            suffix(concat!($prefix, "리오"), &[$($rule,)* "ending.prospective-final"]),
            suffix(concat!($prefix, "리까"), &[$($rule,)* "ending.prospective-final"]),
            suffix(concat!($prefix, "리니라"), &[$($rule,)* "ending.prospective-final"]),
            suffix(concat!($prefix, "리로다"), &[$($rule,)* "ending.prospective-final"]),
            suffix(concat!($prefix, "리니"), &[$($rule,)* "ending.prospective-connective"]),
            suffix(concat!($prefix, "련마는"), &[$($rule,)* "ending.prospective-connective"]),
            suffix(concat!($prefix, "련만"), &[$($rule,)* "ending.prospective-connective"]),
            suffix(concat!($prefix, "리만치"), &[$($rule,)* "ending.prospective-connective"]),
            suffix(concat!($prefix, "리만큼"), &[$($rule,)* "ending.prospective-connective"]),
        ]
    };
}

const PROSPECTIVE: &[Suffix] = prospective_suffixes!("");
const PREFINAL_PROSPECTIVE: &[Suffix] = prospective_suffixes!("으");
const HONORIFIC_PROSPECTIVE: &[Suffix] = prospective_suffixes!("시", "ending.honorific");
const HONORIFIC_PAST_PROSPECTIVE: &[Suffix] =
    prospective_suffixes!("셨으", "ending.honorific", "ending.past");
const HONORIFIC_FUTURE_PROSPECTIVE: &[Suffix] =
    prospective_suffixes!("시겠으", "ending.honorific", "ending.future");

const RYAMANEUN: Suffix = suffix("랴마는", &["ending.concessive-ryamaneun"]);
const HONORIFIC_RYAMANEUN: Suffix = suffix(
    "시랴마는",
    &["ending.honorific", "ending.concessive-ryamaneun"],
);

fn starts_prospective(following: &str, prefix: &str) -> bool {
    following.strip_prefix(prefix).is_some_and(|tail| {
        tail.starts_with(['리', '랴', '렷'])
            || tail.starts_with("련마는")
            || tail.starts_with("련만")
    })
}

macro_rules! question {
    ($surface:literal, $rule:literal $(, $prior:literal)*) => {
        &[
            suffix($surface, &[$($prior,)* $rule]),
            suffix(concat!($surface, "고"), &[$($prior,)* $rule, "ending.quotative-go"]),
            suffix(concat!($surface, "고요"), &[$($prior,)* $rule, "ending.quotative-go", "ending.polite-yo"]),
            suffix(concat!($surface, "느니"), &[$($prior,)* "ending.quotative-nyaneuni"]),
            suffix(concat!($surface, "며"), &[$($prior,)* "ending.quotative-nyamyeo"]),
            suffix(concat!($surface, "면서"), &[$($prior,)* "ending.quotative-nyamyeo"]),
            suffix(concat!($surface, "는"), &[$($prior,)* $rule, "particle.topic"]),
            suffix(concat!($surface, "의"), &[$($prior,)* $rule, "particle.genitive"]),
        ]
    };
}

macro_rules! background {
    ($surface:literal, $rule:literal $(, $prior:literal)*) => {
        &[
            suffix($surface, &[$($prior,)* $rule]),
            suffix(concat!($surface, "도"), &[$($prior,)* $rule, "particle.additive"]),
            suffix(concat!($surface, "요"), &[$($prior,)* $rule, "ending.polite-yo"]),
        ]
    };
}

const NYA: &[Suffix] = question!("냐", "ending.interrogative-nya");
const NEUNYA: &[Suffix] = question!("느냐", "ending.interrogative-neunya");
const SI_NYA: &[Suffix] = question!("시냐", "ending.interrogative-nya", "ending.honorific");
const SI_NEUNYA: &[Suffix] = question!("시느냐", "ending.interrogative-neunya", "ending.honorific");
const DEONDE: &[Suffix] = background!("던데", "ending.connective-deonde");
const NEUNDE: &[Suffix] = background!("는데", "ending.connective-neunde");
const SINDE: &[Suffix] = background!("신데", "ending.connective-neunde", "ending.honorific");
const SINEUNDE: &[Suffix] = background!("시는데", "ending.connective-neunde", "ending.honorific");
const SYEOTNEUNDE: &[Suffix] = background!(
    "셨는데",
    "ending.connective-neunde",
    "ending.honorific",
    "ending.past"
);
const SIGETNEUNDE: &[Suffix] = background!(
    "시겠는데",
    "ending.connective-neunde",
    "ending.honorific",
    "ending.future"
);
const BACKGROUND: &[Suffix] = background!("데", "ending.connective-neunde");
pub(super) const DEPSYO: Suffix = suffix("뎁쇼", &["ending.formal-depsyo"]);
const NEUNDEPSYO: Suffix = suffix("는뎁쇼", &["ending.formal-depsyo"]);
const SINDEPSYO: Suffix = suffix("신뎁쇼", &["ending.honorific", "ending.formal-depsyo"]);
pub(super) const SINEUNDEPSYO: Suffix =
    suffix("시는뎁쇼", &["ending.honorific", "ending.formal-depsyo"]);
const SYEOT_NYA: &[Suffix] = question!(
    "셨냐",
    "ending.interrogative-nya",
    "ending.honorific",
    "ending.past"
);
const SYEOT_NEUNYA: &[Suffix] = question!(
    "셨느냐",
    "ending.interrogative-neunya",
    "ending.honorific",
    "ending.past"
);
const SIGET_NYA: &[Suffix] = question!(
    "시겠냐",
    "ending.interrogative-nya",
    "ending.honorific",
    "ending.future"
);
const SIGET_NEUNYA: &[Suffix] = question!(
    "시겠느냐",
    "ending.interrogative-neunya",
    "ending.honorific",
    "ending.future"
);

const INTERROGATIVE: &[Suffix] = &[
    suffix("의", &["particle.genitive"]),
    suffix("고", &["ending.quotative-go"]),
    suffix("고요", &["ending.quotative-go", "ending.polite-yo"]),
    suffix("느니", &["ending.quotative-nyaneuni"]),
    suffix("며", &["ending.quotative-nyamyeo"]),
    suffix("면서", &["ending.quotative-nyamyeo"]),
];

macro_rules! nieun_extensions {
    ($prefix:literal $(, $prior:literal)*) => {
        &[
            suffix(concat!($prefix, "고"), &[$($prior,)* "ending.interrogative-ngo"]),
            suffix(concat!($prefix, "걸"), &[$($prior,)* "ending.explanatory-ngeol"]),
            suffix(concat!($prefix, "걸요"), &[$($prior,)* "ending.explanatory-ngeol", "ending.polite-yo"]),
            suffix(concat!($prefix, "바"), &[$($prior,)* "ending.connective-nba"]),
        ]
    };
}

const NIEUN_EXTENSIONS: &[Suffix] = nieun_extensions!("");
const NEUN_EXTENSIONS: &[Suffix] = nieun_extensions!("는");
const DEON_EXTENSIONS: &[Suffix] = nieun_extensions!("던");
const SIDEON_EXTENSIONS: &[Suffix] = nieun_extensions!("시던", "ending.honorific");
const SIN_EXTENSIONS: &[Suffix] = nieun_extensions!("신", "ending.honorific");
const SINEUN_EXTENSIONS: &[Suffix] = nieun_extensions!("시는", "ending.honorific");
const SYEOTNEUN_EXTENSIONS: &[Suffix] =
    nieun_extensions!("셨는", "ending.honorific", "ending.past");
const SIGETNEUN_EXTENSIONS: &[Suffix] =
    nieun_extensions!("시겠는", "ending.honorific", "ending.future");
const NIEUNDEUL: Suffix = suffix("들", &["ending.concessive-nieundeul"]);
pub(super) const CAUSAL_NIEUNJUK: &[Suffix] = &[
    suffix("즉", &["ending.causal-nieunjuk"]),
    suffix("즉슨", &["ending.causal-nieunjuk"]),
];
const NJIGO: Suffix = suffix("지고", &["ending.exclamative-njigo"]);
const SINJIGO: Suffix = suffix("신지고", &["ending.honorific", "ending.exclamative-njigo"]);
const COMPLETED_NIEUN: &[Suffix] = &[
    NIEUNDEUL,
    suffix("걸", &["ending.explanatory-ngeol"]),
    suffix("걸요", &["ending.explanatory-ngeol", "ending.polite-yo"]),
    suffix("바", &["ending.connective-nba"]),
];

macro_rules! nieun_questions {
    ($prefix:literal $(, $prior:literal)*) => {
        &[
            suffix(concat!($prefix, "가"), &[$($prior,)* "ending.interrogative-nga"]),
            suffix(concat!($prefix, "가를"), &[$($prior,)* "ending.interrogative-nga", "particle.object"]),
            suffix(concat!($prefix, "가는"), &[$($prior,)* "ending.interrogative-nga", "particle.topic"]),
            suffix(concat!($prefix, "가도"), &[$($prior,)* "ending.interrogative-nga", "particle.additive"]),
            suffix(concat!($prefix, "가와"), &[$($prior,)* "ending.interrogative-nga", "particle.comitative"]),
            suffix(concat!($prefix, "가의"), &[$($prior,)* "ending.interrogative-nga", "particle.genitive"]),
            suffix(concat!($prefix, "가에"), &[$($prior,)* "ending.interrogative-nga", "particle.locative"]),
            suffix(concat!($prefix, "가에는"), &[$($prior,)* "ending.interrogative-nga", "particle.locative", "particle.topic"]),
            suffix(concat!($prefix, "가에도"), &[$($prior,)* "ending.interrogative-nga", "particle.locative", "particle.additive"]),
            suffix(concat!($prefix, "가요"), &[$($prior,)* "ending.interrogative-nga", "ending.polite-yo"]),
            suffix(concat!($prefix, "감"), &[$($prior,)* "ending.interrogative-ngam"]),
            suffix(concat!($prefix, "지"), &[$($prior,)* "ending.interrogative-nji"]),
            suffix(concat!($prefix, "지는"), &[$($prior,)* "ending.interrogative-nji", "particle.topic"]),
            suffix(concat!($prefix, "지와"), &[$($prior,)* "ending.interrogative-nji", "particle.comitative"]),
            suffix(concat!($prefix, "지의"), &[$($prior,)* "ending.interrogative-nji", "particle.genitive"]),
            suffix(concat!($prefix, "지에"), &[$($prior,)* "ending.interrogative-nji", "particle.locative"]),
            suffix(concat!($prefix, "지에는"), &[$($prior,)* "ending.interrogative-nji", "particle.locative", "particle.topic"]),
            suffix(concat!($prefix, "지에도"), &[$($prior,)* "ending.interrogative-nji", "particle.locative", "particle.additive"]),
            suffix(concat!($prefix, "지요"), &[$($prior,)* "ending.interrogative-nji", "ending.polite-yo"]),
        ]
    };
}

const NIEUN_QUESTIONS: &[Suffix] = nieun_questions!("");
const NEUN_QUESTIONS: &[Suffix] = nieun_questions!("는");
const SIN_QUESTIONS: &[Suffix] = nieun_questions!("신", "ending.honorific");
const SINEUN_QUESTIONS: &[Suffix] = nieun_questions!("시는", "ending.honorific");
const SYEOTNEUN_QUESTIONS: &[Suffix] = nieun_questions!("셨는", "ending.honorific", "ending.past");
const SIGETNEUN_QUESTIONS: &[Suffix] =
    nieun_questions!("시겠는", "ending.honorific", "ending.future");

fn nieun_question_tail(following: &str, prefix: &str) -> bool {
    following
        .strip_prefix(prefix)
        .is_some_and(|tail| tail.starts_with(['가', '감', '지']))
}

fn nieun_tail(following: &str, prefix: &str) -> bool {
    following
        .strip_prefix(prefix)
        .is_some_and(|tail| tail.starts_with(['고', '걸', '바']))
}

/// Consumes the longest suffix accepted by a predicate branch's verifier state.
#[must_use]
pub fn verify_predicate_continuation(
    state: ContinuationState,
    pos: PredicatePos,
    anchor: &str,
    following: &str,
) -> Option<PredicateContinuationMatch> {
    verify_predicate_continuation_with_prefinal_context(state, pos, anchor, following, || true)
}

/// The caller may require source evidence before composing prefinals inside a token.
#[must_use]
pub fn verify_predicate_continuation_with_prefinal_context(
    state: ContinuationState,
    pos: PredicatePos,
    anchor: &str,
    following: &str,
    allows_prefinal_chain: impl FnOnce() -> bool,
) -> Option<PredicateContinuationMatch> {
    if state == ContinuationState::AOrEo
        && pos != PredicatePos::Copula
        && let Some(copula_tail) = following
            .strip_prefix('서')
            .filter(|tail| tail.starts_with(['이', '인', '일', '입', '임', '였', '여']))
        && let copula = copula_tail
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap_or_default()
        && super::verify_complete_copula_surface(copula)
    {
        let consumed_bytes = '서'.len_utf8() + copula.len();
        return Some(PredicateContinuationMatch {
            token_end: anchor.len() + consumed_bytes,
            consumed_bytes,
            rule_path: vec![
                RuleId::from("ending.aoeo-seo"),
                RuleId::from("ending.aoeo-seo-copula"),
            ],
        });
    }
    if state == ContinuationState::Eu && pos.is_action() {
        for &(prefix, rules) in HONORIFIC_CONNECTIVE_BASES {
            if let Some(tail) = following.strip_prefix(prefix)
                && let Some(mut auxiliary) = trial::verify(anchor.len() + prefix.len(), tail)
            {
                auxiliary.consumed_bytes += prefix.len();
                auxiliary
                    .rule_path
                    .splice(0..0, rules.iter().copied().map(RuleId::from));
                return Some(with_connective_politeness(auxiliary, following));
            }
        }
    }
    if state == ContinuationState::AOrEo
        && following.starts_with("지이다")
        && let Some(ending) = verify_simple_continuation(state, pos, anchor, following)
        && ending.consumed_bytes == "지이다".len()
    {
        return Some(ending);
    }
    if state == ContinuationState::AOrEo
        && let Some(auxiliary) = match following.chars().next() {
            Some('보' | '봐' | '봤' | '본' | '볼' | '봅' | '봄') if pos.is_action() => {
                trial::verify(anchor.len(), following)
            }
            Some('온' | '왔') => auxiliary::verify_progression_oda(anchor.len(), following),
            Some('갈' | '갔') => auxiliary::verify_progression_gada(anchor.len(), following),
            _ => auxiliary::verify_resultative(anchor.len(), following).or_else(|| {
                auxiliary::verify_complete_vowel_auxiliary(anchor.len(), pos, following)
            }),
        }
    {
        return Some(with_connective_politeness(auxiliary, following));
    }
    if pos.is_action()
        && matches!(state, ContinuationState::StemEnding | ContinuationState::Eu)
        && let Some(auxiliary) = verify_gopeuda(state, anchor.len(), following)
    {
        return Some(auxiliary);
    }
    let reported = following
        .starts_with(['대', '댔', '래', '랬', '재', '쟀', '냬', '시', '신', '셨'])
        || following.starts_with("는대")
        || following.starts_with("는댔")
        || following.starts_with("느냬")
        || following.starts_with("라셨")
        || following.starts_with("라셔");
    let ordinary = reported
        .then(|| report::verify(state, pos, anchor, following))
        .flatten()
        .or_else(|| verify_simple_continuation(state, pos, anchor, following));
    let honorific_declarative = if state == ContinuationState::Eu {
        let declarative = if pos.is_action() { "신다" } else { "시다" };
        following.strip_prefix(declarative).and_then(|tail| {
            let suffix = declarative_suffix(tail);
            let complete_action_form =
                pos.is_action() && !tail.starts_with(|ch: char| ch.is_alphanumeric() || ch == '_');
            if suffix.is_none() && !complete_action_form {
                return None;
            }
            let base_rule = if pos.is_action() {
                "ending.declarative"
            } else {
                "ending.final-da"
            };
            let consumed_bytes =
                declarative.len() + suffix.map_or(0, |suffix| suffix.surface.len());
            Some(PredicateContinuationMatch {
                token_end: anchor.len() + consumed_bytes,
                consumed_bytes,
                rule_path: ["ending.honorific", base_rule]
                    .into_iter()
                    .chain(
                        suffix
                            .into_iter()
                            .flat_map(|suffix| suffix.rules.iter().copied()),
                    )
                    .map(RuleId::from_static)
                    .collect(),
            })
        })
    } else {
        None
    };
    let ordinary = ordinary
        .into_iter()
        .chain(honorific_declarative)
        .max_by_key(|matched| matched.consumed_bytes);
    if let Some(stacked) = verify_prefinal_chain(state, pos, anchor.len(), following)
        && ordinary
            .as_ref()
            .is_none_or(|matched| stacked.consumed_bytes > matched.consumed_bytes)
        && allows_prefinal_chain()
    {
        return Some(with_connective_politeness(stacked, following));
    }
    ordinary.map(|matched| with_connective_politeness(matched, following))
}

fn verify_gopeuda(
    state: ContinuationState,
    anchor_len: usize,
    following: &str,
) -> Option<PredicateContinuationMatch> {
    use ContinuationState::{AOrEo, BieupFinal, Eu, NieunEnding, Past, RieulFinal, Terminal};
    let (prefix, honorific, tail) = if state == Eu && following.starts_with("시고") {
        (
            "시고",
            Some("ending.honorific"),
            following.strip_prefix("시고")?,
        )
    } else {
        ("고", None, following.strip_prefix('고')?)
    };
    let (form, next, rule) = match tail.chars().next()? {
        '픈' => ("픈", NieunEnding, Some("ending.past-adnominal")),
        '플' => ("플", RieulFinal, Some("ending.future-adnominal")),
        '픕' => ("픕", BieupFinal, None),
        '픔' => ("픔", Terminal, Some("ending.nominalizer")),
        '파' => ("파", AOrEo, Some("ending.aoeo")),
        '팠' => ("팠", Past, Some("ending.past")),
        '프' => ("프", Eu, None),
        _ => return None,
    };
    let remaining = &tail[form.len()..];
    let matched = if form == "프" && remaining.starts_with('다') {
        matched(form.len(), Some(&suffix("다", &["ending.final-da"])))
    } else if form == "프" && remaining.starts_with('기') {
        matched(form.len(), Some(&NOMINALIZER_GI))
    } else if form == "프" && remaining.starts_with('고') {
        matched(form.len(), Some(&suffix("고", &["ending.connective-go"])))
    } else {
        verify_simple_continuation(next, PredicatePos::AuxiliaryAdjective, form, remaining)
            .or_else(|| {
                matches!(next, NieunEnding | RieulFinal).then(|| matched(form.len(), None))
            })?
    };
    if matches!(next, Eu | Past) && matched.consumed_bytes == 0 {
        return None;
    }
    if remaining[matched.consumed_bytes..]
        .chars()
        .next()
        .is_some_and(|next| next.is_alphanumeric() || next == '_')
    {
        return None;
    }
    let consumed_bytes = prefix.len() + form.len() + matched.consumed_bytes;
    Some(PredicateContinuationMatch {
        token_end: anchor_len + consumed_bytes,
        consumed_bytes,
        rule_path: honorific
            .into_iter()
            .chain(["ending.connective-go", "ending.auxiliary-gopeuda"])
            .chain(rule.filter(|_| {
                !matches!(next, NieunEnding | RieulFinal) || matched.consumed_bytes == 0
            }))
            .map(RuleId::from)
            .chain(matched.rule_path)
            .collect(),
    })
}

fn with_connective_politeness(
    mut matched: PredicateContinuationMatch,
    following: &str,
) -> PredicateContinuationMatch {
    if following
        .get(matched.consumed_bytes..)
        .is_some_and(|tail| tail.starts_with('요'))
        && matched.rule_path.last().is_some_and(|rule| {
            matches!(
                rule.as_str(),
                "ending.connective-go" | "ending.quotative-go" | "ending.intentive-ryeogo"
            )
        })
    {
        let polite_len = '요'.len_utf8();
        matched.consumed_bytes += polite_len;
        matched.token_end += polite_len;
    }
    matched
}

fn verify_prefinal_chain(
    state: ContinuationState,
    pos: PredicatePos,
    anchor_len: usize,
    following: &str,
) -> Option<PredicateContinuationMatch> {
    use ContinuationState::{Eu, Future, Past};

    let mut tail = following;
    let mut state = state;
    let mut honorific = false;
    if state == Eu {
        let (prefix, next_state) = if following.starts_with("시겠") {
            ("시겠", Future)
        } else if following.starts_with("시었") {
            ("시었", Past)
        } else if following.starts_with('셨') {
            ("셨", Past)
        } else {
            return None;
        };
        tail = &tail[prefix.len()..];
        state = next_state;
        honorific = true;
    } else if state != Past {
        return None;
    }
    let repeated_past = state == Past && tail.starts_with('었');
    if repeated_past {
        tail = &tail['었'.len_utf8()..];
    }
    let past_with_future = state == Past && tail.starts_with('겠');
    if past_with_future {
        tail = &tail['겠'.len_utf8()..];
        state = Future;
    }
    let prefix_len = following.len() - tail.len();
    if prefix_len == 0 {
        return None;
    }
    let prefix = &following[..prefix_len];
    let matched = verify_simple_continuation(state, pos, prefix, tail)?;
    if matched.consumed_bytes == 0 {
        return None;
    }
    let mut rule_path = Vec::new();
    if honorific {
        rule_path.push(RuleId::from("ending.honorific"));
        rule_path.push(RuleId::from(if prefix.starts_with("시겠") {
            "ending.future"
        } else {
            "ending.past"
        }));
    }
    if repeated_past {
        rule_path.push(RuleId::from("ending.past"));
    }
    if past_with_future {
        rule_path.push(RuleId::from("ending.future"));
    }
    rule_path.extend(matched.rule_path);
    Some(PredicateContinuationMatch {
        token_end: anchor_len + matched.token_end,
        consumed_bytes: prefix_len + matched.consumed_bytes,
        rule_path,
    })
}

fn verify_simple_continuation(
    state: ContinuationState,
    pos: PredicatePos,
    anchor: &str,
    following: &str,
) -> Option<PredicateContinuationMatch> {
    let necessity_prefix = match state {
        ContinuationState::AOrEo => "야겠",
        ContinuationState::Eu => "셔야겠",
        _ => "",
    };
    if !necessity_prefix.is_empty()
        && let Some(tail) = following.strip_prefix(necessity_prefix)
        && let Some(ending) = verify_simple_continuation(ContinuationState::Future, pos, "겠", tail)
        && ending.consumed_bytes != 0
    {
        let consumed_bytes = necessity_prefix.len() + ending.consumed_bytes;
        return Some(PredicateContinuationMatch {
            token_end: anchor.len() + consumed_bytes,
            consumed_bytes,
            rule_path: (state == ContinuationState::Eu)
                .then_some("ending.honorific")
                .into_iter()
                .chain(["ending.connective-ya", "ending.future"])
                .map(RuleId::from)
                .chain(ending.rule_path)
                .collect(),
        });
    }
    let candidates = match state {
        ContinuationState::Terminal => {
            return Some(matched(anchor.len(), None));
        }
        ContinuationState::AOrEo => A_OR_EO_SUFFIXES,
        ContinuationState::Past => PAST_SUFFIXES,
        ContinuationState::Future => FUTURE_SUFFIXES,
        ContinuationState::Declarative => {
            return Some(matched(anchor.len(), declarative_suffix(following)));
        }
        ContinuationState::Eu => EU_SUFFIXES,
        ContinuationState::StemEnding if following.starts_with("고요") => &[GO_YO],
        ContinuationState::StemEnding if pos.is_action() && following.starts_with('남') => &[NAM],
        ContinuationState::StemEnding => GEODEUN_ENDINGS,
        ContinuationState::NieunEnding => BACKGROUND,
        ContinuationState::CompletedNieunEnding => COMPLETED_NIEUN,
        ContinuationState::Interrogative => INTERROGATIVE,
        ContinuationState::CopulaRa => COPULA_RA_SUFFIXES,
        ContinuationState::RieulFinal => RIEUL_FINAL,
        ContinuationState::BieupFinal => BIEUP_FINAL,
        ContinuationState::Prospective => PROSPECTIVE,
        ContinuationState::ReportEnding
            if pos.is_action()
                && following.starts_with(['세', '람'])
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| !has_final(last)) =>
        {
            &[PROPOSITIVE_SE, PROPOSITIVE_SENA, DIRECTIVE_RAM]
        }
        ContinuationState::ReportEnding
            if pos.is_action() && following.starts_with(DANDA.surface) =>
        {
            &[DANDA]
        }
        ContinuationState::ReportEnding if pos.is_action() && following.starts_with('답') => {
            if following.starts_with("답시고") && !anchor.chars().next_back().is_some_and(has_final)
            {
                return None;
            }
            DAP_ENDINGS
        }
        ContinuationState::ReportEnding
            if pos.is_action()
                && following.starts_with('담')
                && anchor.chars().next_back().is_some_and(has_final) =>
        {
            &[DAM]
        }
        ContinuationState::ReportEnding => return None,
    };
    // The suffix tables describe endings attached to the anchor. CopulaRa
    // also has an empty surface carrying a rule, so use its usual selection.
    if state != ContinuationState::CopulaRa
        && following.chars().next().is_none_or(char::is_whitespace)
    {
        return finish_simple_continuation(state, anchor.len(), None);
    }
    if let Some(continuation) = humble::verify(state, pos, anchor, following) {
        return Some(continuation);
    }
    if following.starts_with(['고', '곤', '시'])
        && let Some(ending) = go_extension(state, pos, anchor, following)
    {
        return Some(matched(anchor.len(), Some(ending)));
    }
    let token_endings: &[Suffix] = match state {
        ContinuationState::StemEnding | ContinuationState::Eu
            if pos.is_action()
                && following.starts_with("사이다")
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| !has_final(last)) =>
        {
            &[suffix("사이다", &["ending.propositive-saida"])]
        }
        ContinuationState::Eu | ContinuationState::Prospective
            if pos.is_action() && following.starts_with('란') =>
        {
            &[suffix(
                "란",
                &["ending.directive-quotative-short-adnominal"],
            )]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시란") => &[suffix(
            "시란",
            &[
                "ending.honorific",
                "ending.directive-quotative-short-adnominal",
            ],
        )],
        ContinuationState::StemEnding
            if pos == PredicatePos::Adjective
                && following.starts_with('의')
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| has_final(last) && !has_rieul_final(last)) =>
        {
            &[suffix("의", &["ending.familiar-final-i"])]
        }
        ContinuationState::StemEnding if pos.is_action() && following.starts_with("자누") => {
            &[suffix(
                "자누",
                &["ending.propositive-ja", "ending.interrogative-nu"],
            )]
        }
        ContinuationState::Eu if following.starts_with("시지") => &[suffix(
            "시지",
            &["ending.honorific", "ending.confirmation-jiyo"],
        )],
        ContinuationState::Prospective if anchor.ends_with('시') && following.starts_with('지') => {
            &[JI]
        }
        ContinuationState::Eu
            if following.starts_with("시니까") || following.starts_with("시니깐") =>
        {
            HONORIFIC_CAUSAL_NI
        }
        ContinuationState::Eu | ContinuationState::Prospective
            if pos == PredicatePos::Adjective && following.starts_with("려고") =>
        {
            &[suffix("려고", &["ending.rhetorical-ryeogo"])]
        }
        ContinuationState::Past if following.starts_with("으려고") => {
            &[suffix("으려고", &["ending.rhetorical-ryeogo"])]
        }
        ContinuationState::StemEnding
            if following.starts_with(NONI.surface)
                && (pos.is_action() || anchor.ends_with('시'))
                && !anchor.chars().next_back().is_some_and(has_rieul_final) =>
        {
            &[NONI]
        }
        ContinuationState::Past | ContinuationState::Future
            if following.starts_with(NONI.surface) =>
        {
            &[NONI]
        }
        ContinuationState::Eu if following.starts_with(HONORIFIC_NONI.surface) => &[HONORIFIC_NONI],
        ContinuationState::Eu if pos != PredicatePos::Copula && following.starts_with('사') => {
            &[suffix("사", &["ending.archaic-honorific-sa"])]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시압") => {
            &[suffix("시압", &["ending.formal-directive-siap"])]
        }
        ContinuationState::Prospective
            if pos.is_action() && anchor.ends_with('시') && following.starts_with('압') =>
        {
            &[suffix("압", &["ending.formal-directive-siap"])]
        }
        ContinuationState::Eu
            if following.starts_with('뇨')
                && !pos.is_action()
                && !anchor.ends_with("있으")
                && !anchor.ends_with("없으")
                && anchor != "계시" =>
        {
            &[suffix("뇨", &["ending.archaic-interrogative-nyo"])]
        }
        ContinuationState::Prospective if anchor.ends_with('시') && following.starts_with('뇨') => {
            &[suffix("뇨", &["ending.archaic-interrogative-nyo"])]
        }
        ContinuationState::Prospective
            if anchor.ends_with('시') && following.starts_with("느뇨") =>
        {
            &[suffix("느뇨", &["ending.archaic-interrogative-nyo"])]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("느뇨") => {
            &[suffix("느뇨", &["ending.archaic-interrogative-nyo"])]
        }
        ContinuationState::Eu
            if following.starts_with("시뇨") || following.starts_with("시느뇨") =>
        {
            &[
                suffix(
                    "시뇨",
                    &["ending.honorific", "ending.archaic-interrogative-nyo"],
                ),
                suffix(
                    "시느뇨",
                    &["ending.honorific", "ending.archaic-interrogative-nyo"],
                ),
            ]
        }
        ContinuationState::Eu | ContinuationState::Prospective
            if following.starts_with(RYAMANEUN.surface) =>
        {
            &[RYAMANEUN]
        }
        ContinuationState::Eu if following.starts_with(HONORIFIC_RYAMANEUN.surface) => {
            &[HONORIFIC_RYAMANEUN]
        }
        ContinuationState::StemEnding
            if pos != PredicatePos::Copula
                && following.starts_with('와')
                && !anchor.chars().next_back().is_some_and(has_final) =>
        {
            &[suffix("와", &["ending.humble-wa"])]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if pos != PredicatePos::Copula
                && following.starts_with("사와")
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| has_final(last) && !has_rieul_final(last)) =>
        {
            &[suffix("사와", &["ending.humble-wa"])]
        }
        ContinuationState::Eu if following.starts_with("시와") => {
            &[suffix("시와", &["ending.honorific", "ending.humble-wa"])]
        }
        ContinuationState::Eu
            if pos != PredicatePos::Copula
                && anchor.ends_with('으')
                && following.starts_with('와') =>
        {
            &[suffix("와", &["ending.humble-euwa"])]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("으와") => {
            &[suffix("으와", &["ending.humble-euwa"])]
        }
        ContinuationState::Past if following.starts_with("에라") => {
            &[suffix("에라", &["ending.exclamative-era"])]
        }
        ContinuationState::Eu if following.starts_with("셨에라") => &[suffix(
            "셨에라",
            &["ending.honorific", "ending.past", "ending.exclamative-era"],
        )],
        ContinuationState::Past | ContinuationState::Future if following.starts_with("다손") => {
            &[suffix("다손", &["ending.concessive-dason"])]
        }
        ContinuationState::Past | ContinuationState::Future
            if following.starts_with("다고")
                || following.starts_with("다네")
                || following.starts_with("다지") =>
        {
            &[
                suffix("다고", &["ending.final-da", "ending.quotative-go"]),
                suffix(
                    "다고요",
                    &["ending.final-da", "ending.quotative-go", "ending.polite-yo"],
                ),
                suffix("다네", &["ending.final-da", "ending.final-ne"]),
                suffix(
                    "다네요",
                    &["ending.final-da", "ending.final-ne", "ending.polite-yo"],
                ),
                suffix("다지", &["ending.final-da", "ending.quotative-ji"]),
            ]
        }
        // The dictionary lists this ending specifically after the adjective 같다.
        ContinuationState::Eu
            if pos == PredicatePos::Adjective
                && anchor == "같으"
                && following.starts_with("니라고") =>
        {
            &[suffix("니라고", &["ending.reproach-eunirago"])]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if pos != PredicatePos::Copula && following.starts_with("나니") =>
        {
            &[suffix("나니", &["ending.archaic-nani"])]
        }
        ContinuationState::Eu
            if following.starts_with("시나니")
                || following.starts_with("셨나니")
                || following.starts_with("시겠나니") =>
        {
            &[
                suffix("시나니", &["ending.honorific", "ending.archaic-nani"]),
                suffix(
                    "셨나니",
                    &["ending.honorific", "ending.past", "ending.archaic-nani"],
                ),
                suffix(
                    "시겠나니",
                    &["ending.honorific", "ending.future", "ending.archaic-nani"],
                ),
            ]
        }
        ContinuationState::StemEnding
            if (pos.is_action() || matches!(anchor, "있" | "없" | "계시"))
                && !anchor.chars().next_back().is_some_and(has_rieul_final)
                && (following.starts_with("노라니") || following.starts_with("노라면")) =>
        {
            NORA_CONNECTIVES
        }
        ContinuationState::StemEnding | ContinuationState::Eu
            if following.starts_with("시노라면")
                && (state == ContinuationState::Eu
                    || !anchor.chars().next_back().is_some_and(has_final)) =>
        {
            &[HONORIFIC_NORAMYEON]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if pos.is_action() && following.starts_with("노라") =>
        {
            &[
                suffix("노라", &["ending.archaic-nora"]),
                suffix("노라고", &["ending.archaic-nora", "ending.quotative-go"]),
            ]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with("거드면") =>
        {
            &[suffix("거드면", &["ending.conditional-geodeumyeon"])]
        }
        ContinuationState::StemEnding | ContinuationState::Past
            if following.starts_with("관데") =>
        {
            &[suffix("관데", &["ending.causal-gwande"])]
        }
        ContinuationState::StemEnding | ContinuationState::Eu
            if (following.starts_with("시거드면") || following.starts_with("시관데"))
                && (state == ContinuationState::Eu
                    || !anchor.chars().next_back().is_some_and(has_final)) =>
        {
            &[
                suffix(
                    "시거드면",
                    &["ending.honorific", "ending.conditional-geodeumyeon"],
                ),
                suffix("시관데", &["ending.honorific", "ending.causal-gwande"]),
            ]
        }
        ContinuationState::Eu
            if following.starts_with("셨거드면")
                || following.starts_with("셨관데")
                || following.starts_with("시겠거드면") =>
        {
            &[
                suffix(
                    "셨거드면",
                    &[
                        "ending.honorific",
                        "ending.past",
                        "ending.conditional-geodeumyeon",
                    ],
                ),
                suffix(
                    "셨관데",
                    &["ending.honorific", "ending.past", "ending.causal-gwande"],
                ),
                suffix(
                    "시겠거드면",
                    &[
                        "ending.honorific",
                        "ending.future",
                        "ending.conditional-geodeumyeon",
                    ],
                ),
            ]
        }
        ContinuationState::StemEnding if pos.is_action() && following.starts_with("누나") => {
            &[suffix("누나", &["ending.exclamative-nuna"])]
        }
        ContinuationState::StemEnding if pos.is_action() && following.starts_with("누먼") => {
            &[suffix("누먼", &["ending.exclamative-numeon"])]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with('누') =>
        {
            &[suffix("누", &["ending.interrogative-nu"])]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시누나") => {
            &[suffix(
                "시누나",
                &["ending.honorific", "ending.exclamative-nuna"],
            )]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시누먼") => {
            &[suffix(
                "시누먼",
                &["ending.honorific", "ending.exclamative-numeon"],
            )]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("다며") => {
            &[suffix("다며", &["ending.quotative-damyeo"])]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("십사") => &[suffix(
            "십사",
            &["ending.honorific", "ending.honorific-request-sipsa"],
        )],
        ContinuationState::BieupFinal
            if pos.is_action() && anchor.ends_with('십') && following.starts_with('사') =>
        {
            &[suffix("사", &["ending.honorific-request-sipsa"])]
        }
        ContinuationState::StemEnding | ContinuationState::Past
            if following.starts_with("길래") =>
        {
            &[suffix("길래", &["ending.connective-gie"])]
        }
        ContinuationState::Eu
            if following.starts_with("시길래") || following.starts_with("셨길래") =>
        {
            &[
                suffix("시길래", &["ending.honorific", "ending.connective-gie"]),
                suffix(
                    "셨길래",
                    &["ending.honorific", "ending.past", "ending.connective-gie"],
                ),
            ]
        }
        ContinuationState::AOrEo if pos.is_action() && following.starts_with('다') => &[
            suffix("다", &["ending.aoeo-daga"]),
            suffix("다가", &["ending.aoeo-daga"]),
        ],
        ContinuationState::AOrEo if following.starts_with("지이다") => {
            &[suffix("지이다", &["ending.desiderative-jida"])]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("다더라") => {
            &[suffix(
                "다더라",
                &["ending.final-da", "ending.quotative-deora"],
            )]
        }
        ContinuationState::StemEnding | ContinuationState::Past if following.starts_with('든') => {
            &[
                suffix("든", &["ending.alternative-deunji"]),
                suffix("든지", &["ending.alternative-deunji"]),
                suffix("든가", &["ending.alternative-deunji"]),
            ]
        }
        ContinuationState::Eu if following.starts_with("시든") || following.starts_with("셨든") => {
            &[
                suffix("시든", &["ending.honorific", "ending.alternative-deunji"]),
                suffix("시든지", &["ending.honorific", "ending.alternative-deunji"]),
                suffix("시든가", &["ending.honorific", "ending.alternative-deunji"]),
                suffix(
                    "셨든",
                    &[
                        "ending.honorific",
                        "ending.past",
                        "ending.alternative-deunji",
                    ],
                ),
                suffix(
                    "셨든지",
                    &[
                        "ending.honorific",
                        "ending.past",
                        "ending.alternative-deunji",
                    ],
                ),
                suffix(
                    "셨든가",
                    &[
                        "ending.honorific",
                        "ending.past",
                        "ending.alternative-deunji",
                    ],
                ),
            ]
        }
        ContinuationState::Future
            if pos != PredicatePos::Copula && following.starts_with("을거나") =>
        {
            &[suffix("을거나", &["ending.interrogative-rieulgeona"])]
        }
        ContinuationState::Eu
            if pos != PredicatePos::Copula && following.starts_with("시겠을거나") =>
        {
            &[suffix(
                "시겠을거나",
                &[
                    "ending.honorific",
                    "ending.future",
                    "ending.interrogative-rieulgeona",
                ],
            )]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with("거늘") =>
        {
            &[suffix("거늘", &["ending.connective-geoneul"])]
        }
        ContinuationState::Eu
            if following.starts_with("시거늘")
                || following.starts_with("셨거늘")
                || following.starts_with("시겠거늘") =>
        {
            &[
                suffix("시거늘", &["ending.honorific", "ending.connective-geoneul"]),
                suffix(
                    "셨거늘",
                    &[
                        "ending.honorific",
                        "ending.past",
                        "ending.connective-geoneul",
                    ],
                ),
                suffix(
                    "시겠거늘",
                    &[
                        "ending.honorific",
                        "ending.future",
                        "ending.connective-geoneul",
                    ],
                ),
            ]
        }
        ContinuationState::StemEnding
            if pos.is_action()
                && following.starts_with("세나")
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| has_final(last) && !has_rieul_final(last)) =>
        {
            &[PROPOSITIVE_SENA]
        }
        ContinuationState::StemEnding | ContinuationState::Past
            if following.starts_with("기로선들") =>
        {
            &[suffix("기로선들", &["ending.concessive-giroseoni"])]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with("기로") =>
        {
            &[
                suffix("기로니", &["ending.concessive-giroseoni"]),
                suffix("기로서니", &["ending.concessive-giroseoni"]),
            ]
        }
        ContinuationState::Eu
            if following.starts_with("시기로")
                || following.starts_with("셨기로")
                || following.starts_with("시겠기로") =>
        {
            &[
                suffix(
                    "시기로니",
                    &["ending.honorific", "ending.concessive-giroseoni"],
                ),
                suffix(
                    "셨기로니",
                    &[
                        "ending.honorific",
                        "ending.past",
                        "ending.concessive-giroseoni",
                    ],
                ),
                suffix(
                    "시겠기로니",
                    &[
                        "ending.honorific",
                        "ending.future",
                        "ending.concessive-giroseoni",
                    ],
                ),
                suffix(
                    "시기로서니",
                    &["ending.honorific", "ending.concessive-giroseoni"],
                ),
                suffix(
                    "셨기로서니",
                    &[
                        "ending.honorific",
                        "ending.past",
                        "ending.concessive-giroseoni",
                    ],
                ),
                suffix(
                    "시겠기로서니",
                    &[
                        "ending.honorific",
                        "ending.future",
                        "ending.concessive-giroseoni",
                    ],
                ),
            ]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with('듯') =>
        {
            &[
                suffix("듯", &["ending.connective-deusi"]),
                suffix("듯이", &["ending.connective-deusi"]),
            ]
        }
        ContinuationState::Eu if following.starts_with("시듯") => &[
            suffix("시듯", &["ending.honorific", "ending.connective-deusi"]),
            suffix("시듯이", &["ending.honorific", "ending.connective-deusi"]),
        ],
        ContinuationState::StemEnding
            if following.starts_with("느라")
                && pos.is_action()
                && !anchor.chars().next_back().is_some_and(has_rieul_final) =>
        {
            NEURAGO_ENDINGS
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시느라") => &[
            suffix("시느라", &["ending.honorific", "ending.causal-neurago"]),
            suffix("시느라고", &["ending.honorific", "ending.causal-neurago"]),
        ],
        ContinuationState::StemEnding | ContinuationState::Past
            if following.starts_with("다마다") || following.starts_with("고말고") =>
        {
            &[
                suffix("다마다", &["ending.affirmative-emphasis"]),
                suffix("고말고", &["ending.affirmative-emphasis"]),
            ]
        }
        ContinuationState::Eu
            if following.starts_with("시다마다") || following.starts_with("시고말고") =>
        {
            &[
                suffix(
                    "시다마다",
                    &["ending.honorific", "ending.affirmative-emphasis"],
                ),
                suffix(
                    "시고말고",
                    &["ending.honorific", "ending.affirmative-emphasis"],
                ),
            ]
        }
        ContinuationState::RieulFinal if following.starts_with('게') && pos.is_action() => &[
            suffix("게", &["ending.promise-rieulge"]),
            suffix("게요", &["ending.promise-rieulge", "ending.polite-yo"]),
        ],
        ContinuationState::StemEnding
            if following.starts_with("게끔") && pos != PredicatePos::Copula =>
        {
            &[suffix("게끔", &["ending.adverbial-ge"])]
        }
        ContinuationState::Eu if following.starts_with("시게끔") => &[suffix(
            "시게끔",
            &["ending.honorific", "ending.adverbial-ge"],
        )],
        ContinuationState::StemEnding if pos.is_action() && following.starts_with("게나") => {
            &[suffix("게나", &["ending.imperative-gena"])]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시게나") => {
            &[suffix(
                "시게나",
                &["ending.honorific", "ending.imperative-gena"],
            )]
        }
        ContinuationState::StemEnding if following.starts_with("자꾸나") && pos.is_action() => {
            &[suffix("자꾸나", &["ending.propositive-ja"])]
        }
        ContinuationState::StemEnding if pos.is_action() && following.starts_with("자느니") => {
            &[suffix("자느니", &["ending.quotative-janeuni"])]
        }
        ContinuationState::StemEnding if pos.is_action() && following.starts_with("자는") => {
            &[suffix("자는", &["ending.propositive-quotative-adnominal"])]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시자는") => {
            &[suffix(
                "시자는",
                &["ending.honorific", "ending.propositive-quotative-adnominal"],
            )]
        }
        ContinuationState::StemEnding if pos.is_action() && following.starts_with("자나") => {
            &[suffix("자나", &["ending.propositive-quotation"])]
        }
        ContinuationState::StemEnding if pos.is_action() && following.starts_with("자손") => {
            &[suffix("자손", &["ending.propositive-concessive"])]
        }
        ContinuationState::StemEnding
            if pos.is_action()
                && (following.starts_with("자며")
                    || following.starts_with("자면")
                    || following.starts_with("자니까")) =>
        {
            &[
                suffix("자며", &["ending.propositive-quotation"]),
                suffix("자면서", &["ending.propositive-quotation"]),
                suffix("자니까", &["ending.propositive-quotation"]),
                suffix("자면", &["ending.propositive-conditional"]),
            ]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with('디') && pos != PredicatePos::Copula =>
        {
            &[suffix("디", &["ending.retrospective-direct-question"])]
        }
        ContinuationState::Eu if following.starts_with("시디") && pos != PredicatePos::Copula => {
            &[suffix(
                "시디",
                &["ending.honorific", "ending.retrospective-direct-question"],
            )]
        }
        ContinuationState::StemEnding
            if following.starts_with("느니")
                && (pos.is_action() || anchor.ends_with(['있', '없']) || anchor == "계시")
                && !anchor.chars().next_back().is_some_and(has_rieul_final) =>
        {
            &[NEUNI, NEUNIMAN]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("느니") => {
            &[NEUNI]
        }
        ContinuationState::Eu if following.starts_with("시느니") => &[
            suffix("시느니", &["ending.honorific", "ending.neuni"]),
            suffix(
                "시느니만",
                &["ending.honorific", "ending.comparative-neuniman"],
            ),
        ],
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with("걸랑") =>
        {
            &[suffix("걸랑", &["ending.geodeun"])]
        }
        ContinuationState::Eu if following.starts_with("시걸랑") => {
            &[suffix("시걸랑", &["ending.honorific", "ending.geodeun"])]
        }
        ContinuationState::Eu if following.starts_with("심에랴") => &[suffix(
            "심에랴",
            &["ending.honorific", "ending.final-merya"],
        )],
        ContinuationState::StemEnding
            if pos == PredicatePos::Copula && anchor == "이" && following.starts_with("심에랴") =>
        {
            &[suffix(
                "심에랴",
                &["ending.honorific", "ending.final-merya"],
            )]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("으려나") => {
            &[suffix("으려나", &["ending.conjecture-ryeo"])]
        }
        ContinuationState::Eu if following.starts_with("시려나") => &[suffix(
            "시려나",
            &["ending.honorific", "ending.conjecture-ryeo"],
        )],
        ContinuationState::Past | ContinuationState::Future if following.starts_with("으려니") => {
            &[
                suffix("으려니", &["ending.conjecture-ryeo"]),
                suffix("으려니와", &["ending.concessive-ryeoniwa"]),
            ]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with('데') =>
        {
            &[
                suffix("데", &["ending.retrospective-de"]),
                suffix("데요", &["ending.retrospective-de"]),
            ]
        }
        ContinuationState::Eu if following.starts_with("시데") => &[
            suffix("시데", &["ending.honorific", "ending.retrospective-de"]),
            suffix("시데요", &["ending.honorific", "ending.retrospective-de"]),
        ],
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with("다시피") && pos != PredicatePos::Copula =>
        {
            &[suffix("다시피", &["ending.connective-dasipi"])]
        }
        ContinuationState::Eu
            if following.starts_with("시다시피") && pos != PredicatePos::Copula =>
        {
            &[suffix(
                "시다시피",
                &["ending.honorific", "ending.connective-dasipi"],
            )]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with("거니") =>
        {
            &[
                suffix("거니", &["ending.connective-geoni"]),
                suffix("거니와", &["ending.connective-geoni"]),
            ]
        }
        ContinuationState::Eu if following.starts_with("시거니") => &[
            suffix("시거니", &["ending.honorific", "ending.connective-geoni"]),
            suffix("시거니와", &["ending.honorific", "ending.connective-geoni"]),
        ],
        ContinuationState::CompletedNieunEnding if following.starts_with('즉') => CAUSAL_NIEUNJUK,
        ContinuationState::NieunEnding
            if following.starts_with('즉') && !anchor.ends_with('는') =>
        {
            CAUSAL_NIEUNJUK
        }
        ContinuationState::Past if following.starts_with("은즉") => &[
            suffix("은즉", &["ending.causal-nieunjuk"]),
            suffix("은즉슨", &["ending.causal-nieunjuk"]),
        ],
        ContinuationState::Eu if following.starts_with("신즉") => &[
            suffix("신즉", &["ending.honorific", "ending.causal-nieunjuk"]),
            suffix("신즉슨", &["ending.honorific", "ending.causal-nieunjuk"]),
        ],
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with("도다") =>
        {
            &[suffix("도다", &["ending.exclamative-doda"])]
        }
        ContinuationState::NieunEnding
            if pos.is_action() && anchor.ends_with('는') && following.starts_with("도다") =>
        {
            &[suffix("도다", &["ending.exclamative-neundoda"])]
        }
        ContinuationState::Eu if following.starts_with("시도다") => &[suffix(
            "시도다",
            &["ending.honorific", "ending.exclamative-doda"],
        )],
        ContinuationState::Eu if following.starts_with("셨도다") => &[suffix(
            "셨도다",
            &["ending.honorific", "ending.past", "ending.exclamative-doda"],
        )],
        ContinuationState::Eu if following.starts_with("시겠도다") => &[suffix(
            "시겠도다",
            &[
                "ending.honorific",
                "ending.future",
                "ending.exclamative-doda",
            ],
        )],
        ContinuationState::Eu if pos.is_action() && following.starts_with("시는도다") => {
            &[suffix(
                "시는도다",
                &["ending.honorific", "ending.exclamative-neundoda"],
            )]
        }
        _ => &[],
    };
    if let Some(ending) = token_endings.iter().find(|ending| {
        following.strip_prefix(ending.surface).is_some_and(|tail| {
            !tail.starts_with(|next: char| next.is_alphanumeric() || next == '_')
        })
    }) {
        return Some(matched(anchor.len(), Some(ending)));
    }
    let additional_endings: &[Suffix] = match state {
        ContinuationState::Eu | ContinuationState::Prospective
            if pos.is_action() && following.starts_with("려거든") =>
        {
            &[suffix("려거든", &["ending.conditional-ryeogeodeun"])]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시려거든") => {
            &[suffix(
                "시려거든",
                &["ending.honorific", "ending.conditional-ryeogeodeun"],
            )]
        }
        ContinuationState::Eu | ContinuationState::Prospective
            if pos.is_action() && following.starts_with('렵') =>
        {
            &[
                suffix("렵니까", &["ending.formal-intention-question"]),
                suffix("렵니다", &["ending.formal-intention-statement"]),
            ]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시렵") => &[
            suffix(
                "시렵니까",
                &["ending.honorific", "ending.formal-intention-question"],
            ),
            suffix(
                "시렵니다",
                &["ending.honorific", "ending.formal-intention-statement"],
            ),
        ],
        ContinuationState::AOrEo if following.starts_with("야만") => {
            &[suffix("야만", &["ending.necessity-yaman"])]
        }
        ContinuationState::Past if following.starts_with("어야만") => {
            &[suffix("어야만", &["ending.aoeo", "ending.necessity-yaman"])]
        }
        ContinuationState::Eu if following.starts_with('락') => {
            &[suffix("락", &["ending.alternating-rak"])]
        }
        ContinuationState::StemEnding
            if pos != PredicatePos::Copula
                && following.starts_with('락')
                && anchor.chars().next_back().is_some_and(has_rieul_final) =>
        {
            &[suffix("락", &["ending.alternating-rak"])]
        }
        ContinuationState::StemEnding
            if following.starts_with(['러', '런'])
                && (pos == PredicatePos::Copula || anchor == "아니") =>
        {
            reo::COPULA_REO_ENDINGS
        }
        ContinuationState::Prospective
            if following.starts_with(['러', '런']) && anchor.ends_with('시') =>
        {
            reo::COPULA_REO_ENDINGS
        }
        ContinuationState::Eu if following.starts_with("시러") || following.starts_with("시런") => {
            reo::HONORIFIC_REO_ENDINGS
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with("더러") || following.starts_with("더런") =>
        {
            reo::RETROSPECTIVE_REO_ENDINGS
        }
        ContinuationState::Eu
            if following.starts_with("시더러") || following.starts_with("시더런") =>
        {
            reo::HONORIFIC_RETROSPECTIVE_REO
        }
        ContinuationState::Eu | ContinuationState::Prospective
            if following.starts_with("리러") || following.starts_with("리런") =>
        {
            reo::PROSPECTIVE_REO
        }
        ContinuationState::Eu
            if following.starts_with("시리러") || following.starts_with("시리런") =>
        {
            reo::HONORIFIC_PROSPECTIVE_REO
        }
        ContinuationState::Past | ContinuationState::Future
            if following.starts_with("으리러") || following.starts_with("으리런") =>
        {
            reo::PREFINAL_PROSPECTIVE_REO
        }
        ContinuationState::NieunEnding | ContinuationState::CompletedNieunEnding
            if following.starts_with("지고") =>
        {
            &[NJIGO]
        }
        ContinuationState::Eu if following.starts_with("신지고") => &[SINJIGO],
        ContinuationState::NieunEnding | ContinuationState::CompletedNieunEnding
            if following.starts_with("지라") =>
        {
            &[suffix("지라", &["ending.causal-jira"])]
        }
        ContinuationState::Eu if following.starts_with("신지라") => &[suffix(
            "신지라",
            &["ending.honorific", "ending.causal-jira"],
        )],
        ContinuationState::Eu if following.starts_with("시는지라") => &[suffix(
            "시는지라",
            &["ending.honorific", "ending.causal-jira"],
        )],
        ContinuationState::Past | ContinuationState::Future if following.starts_with("는지라") => {
            &[suffix("는지라", &["ending.causal-jira"])]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시세나") => {
            &[suffix(
                "시세나",
                &["ending.honorific", "ending.propositive-se"],
            )]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with(['세', '람']) => {
            &[PROPOSITIVE_SE, PROPOSITIVE_SENA, DIRECTIVE_RAM]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시람") => &[suffix(
            "시람",
            &["ending.honorific", "ending.directive-ram"],
        )],
        ContinuationState::StemEnding
            if pos.is_action()
                && following.starts_with(['세', '람'])
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| !has_final(last)) =>
        {
            &[PROPOSITIVE_SE, PROPOSITIVE_SENA, DIRECTIVE_RAM]
        }
        ContinuationState::StemEnding
            if pos.is_action()
                && following.starts_with("는단다")
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| has_final(last) && !has_rieul_final(last)) =>
        {
            &[suffix("는단다", &["ending.quotative-danda"])]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if (state != ContinuationState::StemEnding || !pos.is_action())
                && following.starts_with(DANDA.surface) =>
        {
            &[DANDA]
        }
        ContinuationState::Eu if following.starts_with("신단다") && pos.is_action() => {
            &[suffix(
                "신단다",
                &["ending.honorific", "ending.quotative-danda"],
            )]
        }
        ContinuationState::Eu if following.starts_with("시단다") => &[suffix(
            "시단다",
            &["ending.honorific", "ending.quotative-danda"],
        )],
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if (state != ContinuationState::StemEnding || !pos.is_action())
                && following.starts_with(DANA.surface) =>
        {
            &[DANA]
        }
        ContinuationState::Eu if following.starts_with("시다나") => &[suffix(
            "시다나",
            &["ending.honorific", "ending.quotative-na"],
        )],
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if (state != ContinuationState::StemEnding || !pos.is_action())
                && following.starts_with("다니까") =>
        {
            DANIKKA_ENDINGS
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with(DANI.surface) =>
        {
            &[DANI]
        }
        ContinuationState::Eu if following.starts_with("시다니") => &[suffix(
            "시다니",
            &["ending.honorific", "ending.quotative-ni"],
        )],
        ContinuationState::AOrEo
            if matches!(
                pos,
                PredicatePos::Adjective | PredicatePos::AuxiliaryAdjective
            ) && following.starts_with('라') =>
        {
            &[EXCLAMATIVE_AOEO_RA]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if (state != ContinuationState::StemEnding || !pos.is_action())
                && (following.starts_with("다마") || following.starts_with("다만")) =>
        {
            &[DAMANEUN, DAMAN]
        }
        ContinuationState::Eu
            if following.starts_with("시다마") || following.starts_with("시다만") =>
        {
            &[
                suffix(
                    "시다마는",
                    &["ending.honorific", "ending.concessive-damaneun"],
                ),
                suffix(
                    "시다만",
                    &["ending.honorific", "ending.concessive-damaneun"],
                ),
            ]
        }
        ContinuationState::StemEnding
            if following.starts_with("은들") && anchor.ends_with(['있', '없']) =>
        {
            &[suffix("은들", &["ending.concessive-nieundeul"])]
        }
        ContinuationState::Eu if following.starts_with("신들") => &[suffix(
            "신들",
            &["ending.honorific", "ending.concessive-nieundeul"],
        )],
        ContinuationState::Eu if following.starts_with("셨던들") => &[suffix(
            "셨던들",
            &[
                "ending.honorific",
                "ending.past",
                "ending.counterfactual-deondeul",
            ],
        )],
        ContinuationState::StemEnding
            if following.starts_with("으되") && anchor.ends_with(['있', '없']) =>
        {
            &[EUDOE]
        }
        ContinuationState::Eu if following.starts_with("시되") => &[suffix(
            "시되",
            &["ending.honorific", "ending.connective-doe"],
        )],
        ContinuationState::StemEnding
            if pos.is_action()
                && following.starts_with("는답")
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| has_final(last) && !has_rieul_final(last)) =>
        {
            NEUNDAP_ENDINGS
        }
        ContinuationState::StemEnding
            if (matches!(
                pos,
                PredicatePos::Adjective | PredicatePos::AuxiliaryAdjective
            ) || (pos.is_action() && anchor == "있"))
                && following.starts_with('답') =>
        {
            DAP_ENDINGS
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with('답') => {
            DAP_ENDINGS
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("신답") => {
            SINDAP_ENDINGS
        }
        ContinuationState::Eu if following.starts_with("시답") => SIDAP_ENDINGS,
        ContinuationState::Eu if following.starts_with("셨답") => SYEOTDAP_ENDINGS,
        ContinuationState::Eu if following.starts_with("시겠답") => SIGETDAP_ENDINGS,
        ContinuationState::StemEnding | ContinuationState::Eu
            if pos == PredicatePos::Adjective
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| !has_final(last))
                && following.strip_prefix('이').is_some_and(|tail| {
                    tail.chars()
                        .next()
                        .is_none_or(|next| !next.is_alphanumeric() && next != '_')
                }) =>
        {
            &[suffix("이", &["ending.familiar-final-i"])]
        }
        ContinuationState::StemEnding
            if pos == PredicatePos::Adjective
                && anchor.chars().next_back().is_some_and(has_rieul_final)
                && following.strip_prefix("으이").is_some_and(|tail| {
                    tail.chars()
                        .next()
                        .is_none_or(|next| !next.is_alphanumeric() && next != '_')
                }) =>
        {
            &[suffix("으이", &["ending.familiar-final-i"])]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if starts_with_daga_particle(following) =>
        {
            DAGA_PARTICLE_ENDINGS
        }
        ContinuationState::Eu
            if following
                .strip_prefix('시')
                .is_some_and(starts_with_daga_particle) =>
        {
            SI_DAGA_PARTICLE_ENDINGS
        }
        ContinuationState::Eu
            if following
                .strip_prefix('셨')
                .is_some_and(starts_with_daga_particle) =>
        {
            SYEOT_DAGA_PARTICLE_ENDINGS
        }
        ContinuationState::Eu
            if following
                .strip_prefix("시겠")
                .is_some_and(starts_with_daga_particle) =>
        {
            SIGET_DAGA_PARTICLE_ENDINGS
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with('마') => &[PROMISE_MA],
        ContinuationState::StemEnding
            if pos.is_action()
                && following.starts_with('마')
                && anchor.chars().next_back().is_some_and(has_rieul_final) =>
        {
            &[PROMISE_MA]
        }
        ContinuationState::StemEnding
            if pos.is_action()
                && following.starts_with("는담")
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| has_final(last) && !has_rieul_final(last)) =>
        {
            &[NEUNDAM]
        }
        ContinuationState::StemEnding
            if following.starts_with('담') && !pos.is_action() && pos != PredicatePos::Copula =>
        {
            &[DAM]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with('담') => {
            &[DAM]
        }
        ContinuationState::NieunEnding
            if pos.is_action() && anchor.ends_with('신') && following.starts_with('담') =>
        {
            &[DAM]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("신담") => {
            &[HONORIFIC_NDAM]
        }
        ContinuationState::Eu if following.starts_with("시담") => &[HONORIFIC_DAM],
        ContinuationState::Past | ContinuationState::Future
            if pos != PredicatePos::Copula && following.starts_with('나') =>
        {
            &[
                INTERROGATIVE_NA,
                INTERROGATIVE_NA_YO,
                INTERROGATIVE_NA_MANEUN,
            ]
        }
        ContinuationState::StemEnding
            if matches!(
                pos,
                PredicatePos::Adjective | PredicatePos::AuxiliaryAdjective
            ) && following.starts_with('나')
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| has_final(last) && !has_rieul_final(last)) =>
        {
            &[
                INTERROGATIVE_NA,
                INTERROGATIVE_NA_YO,
                INTERROGATIVE_NA_MANEUN,
            ]
        }
        ContinuationState::StemEnding
            if pos.is_action()
                && !anchor.chars().next_back().is_some_and(has_rieul_final)
                && following.strip_prefix('나').is_some_and(|tail| {
                    let next = tail.trim_start_matches(|character: char| {
                        character.is_whitespace() && !matches!(character, '\n' | '\r')
                    });
                    next.is_empty()
                        || next.starts_with(['?', '？', '\n', '\r'])
                        || (next.len() < tail.len()
                            && next
                                .split(|character: char| {
                                    !character.is_alphanumeric() && character != '_'
                                })
                                .next()
                                .is_some_and(
                                    crate::structure::matches_interrogative_auxiliary_inflection,
                                ))
                }) =>
        {
            &[INTERROGATIVE_NA]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if pos != PredicatePos::Copula
                && following
                    .strip_prefix('나')
                    .is_some_and(|tail| tail.starts_with('요') || tail.starts_with("마는"))
                && (state != ContinuationState::StemEnding
                    || !anchor.chars().next_back().is_some_and(has_rieul_final)) =>
        {
            &[INTERROGATIVE_NA_YO, INTERROGATIVE_NA_MANEUN]
        }
        ContinuationState::Eu
            if pos != PredicatePos::Copula
                && following
                    .strip_prefix("시나")
                    .is_some_and(|tail| tail.starts_with('요') || tail.starts_with("마는")) =>
        {
            &[
                HONORIFIC_INTERROGATIVE_NA_YO,
                HONORIFIC_INTERROGATIVE_NA_MANEUN,
            ]
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if pos != PredicatePos::Copula && following.starts_with('긴') =>
        {
            &[NOMINALIZER_GIN]
        }
        ContinuationState::Eu if following.starts_with("시긴") => &[HONORIFIC_NOMINALIZER_GIN],
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if pos != PredicatePos::Copula && following.starts_with('길') =>
        {
            &[NOMINALIZER_GIL]
        }
        ContinuationState::Eu if following.starts_with("시길") => &[HONORIFIC_NOMINALIZER_GIL],
        ContinuationState::StemEnding if pos.is_action() && following.starts_with("자마자") => {
            &[IMMEDIATE]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시자마자") => {
            &[HONORIFIC_IMMEDIATE]
        }
        ContinuationState::Eu if following.starts_with("시어") || following.starts_with('셔') => {
            HONORIFIC_VOWEL_CONNECTIVES
        }
        ContinuationState::StemEnding
            if following.starts_with("려고")
                && pos.is_action()
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| last == '시' || has_rieul_final(last)) =>
        {
            &[INTENTIVE_RYEOGO]
        }
        ContinuationState::StemEnding if following.starts_with('진') => &[NEGATIVE_TOPIC],
        ContinuationState::StemEnding if following.starts_with('질') => &[NEGATIVE_OBJECT],
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following
                .strip_prefix('지')
                .is_some_and(|tail| tail.starts_with(['도', '는', '를'])) =>
        {
            NEGATIVE_WITH_PARTICLE
        }
        ContinuationState::Eu
            if following
                .strip_prefix("시지")
                .is_some_and(|tail| tail.starts_with(['도', '는', '를'])) =>
        {
            HONORIFIC_NEGATIVE_WITH_PARTICLE
        }
        ContinuationState::Eu if following.starts_with("시진") || following.starts_with("시질") => {
            HONORIFIC_NEGATIVE_PARTICLES
        }
        ContinuationState::StemEnding
            if following.starts_with("지만") || following.starts_with("지마는") =>
        {
            &[JIMAN, JIMANEUN]
        }
        ContinuationState::StemEnding if following.starts_with("거나") => &[GEONA],
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with("건마") || following.starts_with("건만") =>
        {
            GEONMAN_ENDINGS
        }
        ContinuationState::Eu
            if following.starts_with("시건마") || following.starts_with("시건만") =>
        {
            HONORIFIC_GEONMAN_ENDINGS
        }
        ContinuationState::StemEnding
            if following.starts_with("나마")
                && pos != PredicatePos::Copula
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| !has_final(last)) =>
        {
            &[NAMA]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("으나마") => {
            &[EUNAMA]
        }
        ContinuationState::Eu if following.starts_with("시나마") => &[HONORIFIC_NAMA],
        ContinuationState::Eu if anchor.ends_with('으') && following.starts_with("나마") => {
            &[NAMA]
        }
        ContinuationState::StemEnding if anchor.ends_with('시') && following.starts_with('나') => {
            &[CONCESSIVE_NA]
        }
        ContinuationState::Eu
            if following.starts_with("시지만")
                || following.starts_with("시지마는")
                || following.starts_with("시거나")
                || following.starts_with("시며")
                || following.starts_with("시나") =>
        {
            HONORIFIC_COORDINATING_ENDINGS
        }
        ContinuationState::Eu if following.starts_with("시네") => &HONORIFIC_NE_ENDINGS,
        ContinuationState::Eu
            if following.starts_with("셨네") || following.starts_with("시겠네") =>
        {
            HONORIFIC_PREFINAL_NE_ENDINGS
        }
        ContinuationState::NieunEnding
            if following.starts_with(['군', '구'])
                && anchor.ends_with('는')
                && (pos.is_action() || anchor.ends_with("있는") || anchor.ends_with("없는")) =>
        {
            &[NEUN_GUN, NEUN_GUN_YO, NEUN_GUNA, NEUN_GURYO, NEUN_GUMEON]
        }
        ContinuationState::StemEnding
            if following.starts_with('군')
                && !pos.is_action()
                && pos != PredicatePos::Copula
                && anchor != "아니" =>
        {
            &[GUN, GUN_YO]
        }
        ContinuationState::Prospective if following.starts_with('군') && anchor.ends_with('시') => {
            &[GUN, GUN_YO]
        }
        ContinuationState::Eu
            if (following.starts_with("시는군") || following.starts_with("시는구"))
                && (pos.is_action() || anchor.ends_with(['있', '없'])) =>
        {
            &[
                HONORIFIC_NEUN_GUN,
                HONORIFIC_NEUN_GUN_YO,
                suffix(
                    "시는구나",
                    &["ending.honorific", "ending.final-neun-exclamative"],
                ),
                suffix(
                    "시는구려",
                    &["ending.honorific", "ending.final-neun-exclamative"],
                ),
                suffix(
                    "시는구먼",
                    &["ending.honorific", "ending.final-neun-exclamative"],
                ),
            ]
        }
        ContinuationState::Eu if following.starts_with("시구") => HONORIFIC_GU_EXCLAMATIVES,
        ContinuationState::Prospective if following.starts_with('구') && anchor.ends_with('시') => {
            &[GUNA, GURYO, GUMEON]
        }
        ContinuationState::Eu
            if following.starts_with("시군")
                || following.starts_with("셨군")
                || following.starts_with("시겠군") =>
        {
            HONORIFIC_GUN_ENDINGS
        }
        ContinuationState::AOrEo if following.starts_with('서') => A_OR_EO_SEO_SUFFIXES,
        ContinuationState::StemEnding
            if following.starts_with("고서") && (pos.is_action() || anchor == "아니") =>
        {
            GOSEO
        }
        ContinuationState::Eu if following.starts_with("시고서") => HONORIFIC_GOSEO,
        ContinuationState::StemEnding if anchor.ends_with('시') && following.starts_with('러') => {
            &[PURPOSE_REO]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("다오") => {
            DAO
        }
        ContinuationState::StemEnding
            if anchor.ends_with('시') && following.starts_with("다오") =>
        {
            DAO
        }
        ContinuationState::NieunEnding
            if pos.is_action() && anchor.ends_with('신') && following.starts_with("다오") =>
        {
            HONORIFIC_NIEUN_DAO
        }
        ContinuationState::Eu
            if following.starts_with("시다오")
                || following.starts_with("셨다오")
                || following.starts_with("시겠다오")
                || (pos.is_action() && following.starts_with("신다오")) =>
        {
            HONORIFIC_DAO
        }
        ContinuationState::StemEnding if anchor == "아니" && following.starts_with("라오") => {
            NEGATIVE_RAO
        }
        ContinuationState::Eu | ContinuationState::Prospective if following.starts_with('매') => {
            &[MAE]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("으매") => {
            &[EUMAE]
        }
        ContinuationState::Eu if following.starts_with("시매") => &[HONORIFIC_MAE],
        ContinuationState::Eu | ContinuationState::Prospective
            if pos != PredicatePos::Copula && following.starts_with('므') =>
        {
            MEURO
        }
        ContinuationState::StemEnding
            if pos == PredicatePos::Copula && anchor == "이" && following.starts_with('므') =>
        {
            MEURO
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("으므") => {
            EUMEURO
        }
        ContinuationState::Eu | ContinuationState::StemEnding
            if (state == ContinuationState::Eu
                || (pos == PredicatePos::Copula && anchor == "이"))
                && (following.starts_with("시므")
                    || following.starts_with("셨으므")
                    || following.starts_with("시겠으므")) =>
        {
            HONORIFIC_MEURO_ENDINGS
        }
        ContinuationState::Eu | ContinuationState::Prospective
            if pos.is_action()
                && following.starts_with('련')
                && !starts_prospective(following, "") =>
        {
            &[RYEON_QUESTION]
        }
        ContinuationState::Eu
            if pos.is_action()
                && (following.starts_with('렴')
                    || following.starts_with("려무나")
                    || following.starts_with("려마")) =>
        {
            RYEOM_IMPERATIVES
        }
        ContinuationState::Eu | ContinuationState::Prospective
            if following.starts_with("려나") || following.starts_with("려니") =>
        {
            RYEO_CONJECTURE
        }
        ContinuationState::Eu | ContinuationState::Prospective
            if pos != PredicatePos::Copula && following.starts_with('라') =>
        {
            DIRECTIVE_ENDINGS
        }
        ContinuationState::Eu if following.starts_with("시라") => HONORIFIC_DIRECTIVE_ENDINGS,
        ContinuationState::BieupFinal => BIEUP_EXTENSIONS,
        ContinuationState::Past | ContinuationState::Future if following.starts_with('습') => {
            SEUP_EXTENSIONS
        }
        ContinuationState::Past if following.starts_with("겠습") => GET_SEUP_EXTENSIONS,
        ContinuationState::Eu if following.starts_with('십') => SIP_EXTENSIONS,
        ContinuationState::Eu if following.starts_with("셨습") => SYEOT_SEUP_EXTENSIONS,
        ContinuationState::Eu if following.starts_with("시겠습") => SIGET_SEUP_EXTENSIONS,
        ContinuationState::StemEnding | ContinuationState::Past
            if following.starts_with("것다") =>
        {
            GEOTDA
        }
        ContinuationState::StemEnding
            if pos == PredicatePos::Copula
                && matches!(anchor, "이" | "이시")
                && following.starts_with("니라") =>
        {
            &[NIRA]
        }
        ContinuationState::StemEnding
            if following.starts_with("니만")
                && (pos == PredicatePos::Copula || !pos.is_action() || anchor.ends_with('시'))
                && anchor
                    .chars()
                    .next_back()
                    .is_some_and(|last| !has_final(last)) =>
        {
            &[
                suffix("니만큼", &["ending.causal-nimankeum"]),
                suffix("니만치", &["ending.causal-nimankeum"]),
            ]
        }
        ContinuationState::Eu
            if following.starts_with("니만") && (anchor.ends_with('으') || !pos.is_action()) =>
        {
            &[
                suffix("니만큼", &["ending.causal-nimankeum"]),
                suffix("니만치", &["ending.causal-nimankeum"]),
            ]
        }
        ContinuationState::Eu if following.starts_with("시니만") => &[
            suffix("시니만큼", &["ending.honorific", "ending.causal-nimankeum"]),
            suffix("시니만치", &["ending.honorific", "ending.causal-nimankeum"]),
        ],
        ContinuationState::StemEnding
            if following.starts_with("느니만")
                && (pos.is_action() || anchor.ends_with(['있', '없']))
                && !anchor.chars().next_back().is_some_and(has_rieul_final) =>
        {
            &[
                suffix("느니만큼", &["ending.causal-nimankeum"]),
                suffix("느니만치", &["ending.causal-nimankeum"]),
            ]
        }
        ContinuationState::Eu if pos.is_action() && following.starts_with("시느니만") => &[
            suffix(
                "시느니만큼",
                &["ending.honorific", "ending.causal-nimankeum"],
            ),
            suffix(
                "시느니만치",
                &["ending.honorific", "ending.causal-nimankeum"],
            ),
        ],
        ContinuationState::Past | ContinuationState::Future if following.starts_with("으니만") => {
            &[
                suffix("으니만큼", &["ending.causal-nimankeum"]),
                suffix("으니만치", &["ending.causal-nimankeum"]),
            ]
        }
        ContinuationState::StemEnding
            if pos == PredicatePos::Copula
                && anchor == "이시"
                && following.starts_with("느니라") =>
        {
            &[NEUNIRA]
        }
        ContinuationState::Eu if !pos.is_action() && following.starts_with("니라") => &[NIRA],
        ContinuationState::StemEnding
            if (pos.is_action() || anchor.ends_with(['있', '없']) || anchor == "계시")
                && !anchor.chars().next_back().is_some_and(has_rieul_final)
                && following.starts_with("느니라") =>
        {
            &[NEUNIRA]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("느니라") => {
            &[NEUNIRA]
        }
        ContinuationState::Eu
            if following.starts_with("시니라") || following.starts_with("시느니라") =>
        {
            HONORIFIC_NIRA
        }
        ContinuationState::StemEnding
            if (pos == PredicatePos::Copula || anchor == "아니")
                && following.starts_with(COPULA_RAN.surface)
                && !following.starts_with("란다") =>
        {
            &[COPULA_RAN]
        }
        ContinuationState::StemEnding
            if (pos == PredicatePos::Copula || anchor == "아니")
                && following.starts_with(['란', '람', '랍', '래', '로']) =>
        {
            COPULA_REPORTING_AND_RO_ENDINGS
        }
        ContinuationState::StemEnding
            if (pos == PredicatePos::Copula || anchor == "아니")
                && following
                    .chars()
                    .next()
                    .is_some_and(|initial| contains_initial(&COPULA_INITIALS, initial)) =>
        {
            &COPULA_COMMON_ENDINGS
        }
        ContinuationState::StemEnding if following.starts_with('구') => {
            if !pos.is_action() {
                &[GUNA, GURYO, GUMEON, COLLOQUIAL_GU]
            } else {
                &[GURYO, COLLOQUIAL_GU]
            }
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with('구') => {
            &[GUNA, GURYO, GUMEON, COLLOQUIAL_GU]
        }
        ContinuationState::StemEnding
            if following.starts_with('니')
                && !anchor.chars().next_back().is_some_and(has_rieul_final) =>
        {
            &[FAMILIAR_QUESTION]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with('니') => {
            &[FAMILIAR_QUESTION]
        }
        ContinuationState::Eu if following.starts_with("시니") => &[HONORIFIC_FAMILIAR_QUESTION],
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with('죠') || following.starts_with("지요") =>
        {
            CONFIRMATION_JIYO
        }
        ContinuationState::Past
            if following.starts_with("겠죠") || following.starts_with("겠지요") =>
        {
            PAST_FUTURE_JIYO
        }
        ContinuationState::Eu
            if ["시", "셨", "시겠", "셨겠"].iter().any(|prefix| {
                following
                    .strip_prefix(*prefix)
                    .is_some_and(|tail| tail.starts_with('죠') || tail.starts_with("지요"))
            }) =>
        {
            HONORIFIC_JIYO
        }
        ContinuationState::NieunEnding if nieun_question_tail(following, "") => NIEUN_QUESTIONS,
        ContinuationState::Past | ContinuationState::Future
            if nieun_question_tail(following, "는") =>
        {
            NEUN_QUESTIONS
        }
        ContinuationState::Eu if nieun_question_tail(following, "신") => SIN_QUESTIONS,
        ContinuationState::Eu if nieun_question_tail(following, "시는") => SINEUN_QUESTIONS,
        ContinuationState::Eu if nieun_question_tail(following, "셨는") => SYEOTNEUN_QUESTIONS,
        ContinuationState::Eu if nieun_question_tail(following, "시겠는") => SIGETNEUN_QUESTIONS,
        ContinuationState::NieunEnding
            if !anchor.ends_with('는') && following.starts_with('들') =>
        {
            &[NIEUNDEUL]
        }
        ContinuationState::NieunEnding
            if following.starts_with(DEPSYO.surface)
                && (!pos.is_action() || anchor.ends_with('는')) =>
        {
            &[DEPSYO]
        }
        ContinuationState::NieunEnding => NIEUN_EXTENSIONS,
        ContinuationState::Past | ContinuationState::Future if nieun_tail(following, "는") => {
            NEUN_EXTENSIONS
        }
        ContinuationState::StemEnding | ContinuationState::Past if nieun_tail(following, "던") => {
            DEON_EXTENSIONS
        }
        ContinuationState::Eu if nieun_tail(following, "신") => SIN_EXTENSIONS,
        ContinuationState::Eu if nieun_tail(following, "시던") => SIDEON_EXTENSIONS,
        ContinuationState::Eu if nieun_tail(following, "시는") => SINEUN_EXTENSIONS,
        ContinuationState::Eu if nieun_tail(following, "셨는") => SYEOTNEUN_EXTENSIONS,
        ContinuationState::Eu if nieun_tail(following, "시겠는") => SIGETNEUN_EXTENSIONS,
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with('냐') =>
        {
            NYA
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("느냐") => {
            NEUNYA
        }
        ContinuationState::StemEnding | ContinuationState::Past
            if following.starts_with("던데") =>
        {
            DEONDE
        }
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with('던') =>
        {
            if state == ContinuationState::StemEnding && pos == PredicatePos::Copula {
                COPULA_DEON
            } else {
                DEON_RECOLLECTION
            }
        }
        ContinuationState::Eu if following.starts_with("시던") => SI_DEON,
        ContinuationState::StemEnding | ContinuationState::Past | ContinuationState::Future
            if following.starts_with('더') =>
        {
            RETROSPECTIVE
        }
        ContinuationState::Past if following.starts_with("겠더") => GET_RETROSPECTIVE,
        ContinuationState::Eu if following.starts_with("시더") => SI_RETROSPECTIVE,
        ContinuationState::Eu if following.starts_with("셨더") => SYEOT_RETROSPECTIVE,
        ContinuationState::Eu if following.starts_with("시겠더") => SIGET_RETROSPECTIVE,
        ContinuationState::StemEnding
            if following.starts_with(NEUNDEPSYO.surface)
                && (pos.is_action() || matches!(anchor, "있" | "없" | "계시"))
                && !anchor.chars().next_back().is_some_and(has_rieul_final) =>
        {
            &[NEUNDEPSYO]
        }
        ContinuationState::Past | ContinuationState::Future
            if following.starts_with(NEUNDEPSYO.surface) =>
        {
            &[NEUNDEPSYO]
        }
        ContinuationState::Eu if following.starts_with(SINDEPSYO.surface) => &[SINDEPSYO],
        ContinuationState::Eu if following.starts_with(SINEUNDEPSYO.surface) => &[SINEUNDEPSYO],
        ContinuationState::Eu
            if following.starts_with("셨는뎁쇼") || following.starts_with("시겠는뎁쇼") =>
        {
            &[
                suffix(
                    "셨는뎁쇼",
                    &["ending.honorific", "ending.past", "ending.formal-depsyo"],
                ),
                suffix(
                    "시겠는뎁쇼",
                    &["ending.honorific", "ending.future", "ending.formal-depsyo"],
                ),
            ]
        }
        ContinuationState::Past | ContinuationState::Future if following.starts_with("는데") => {
            NEUNDE
        }
        ContinuationState::Eu if following.starts_with("시냐") => SI_NYA,
        ContinuationState::Eu if following.starts_with("시로") => HONORIFIC_RO_ENDINGS,
        ContinuationState::Eu if following.starts_with("시느냐") => SI_NEUNYA,
        ContinuationState::Eu if following.starts_with("셨냐") => SYEOT_NYA,
        ContinuationState::Eu if following.starts_with("셨느냐") => SYEOT_NEUNYA,
        ContinuationState::Eu if following.starts_with("시겠냐") => SIGET_NYA,
        ContinuationState::Eu if following.starts_with("시겠느냐") => SIGET_NEUNYA,
        ContinuationState::Eu if following.starts_with("신데") => SINDE,
        ContinuationState::Eu if following.starts_with("시는데") => SINEUNDE,
        ContinuationState::Eu if following.starts_with("셨는데") => SYEOTNEUNDE,
        ContinuationState::Eu if following.starts_with("시겠는데") => SIGETNEUNDE,
        ContinuationState::Past | ContinuationState::Future
            if starts_prospective(following, "으") =>
        {
            PREFINAL_PROSPECTIVE
        }
        ContinuationState::Eu if starts_prospective(following, "") => PROSPECTIVE,
        ContinuationState::Eu if starts_prospective(following, "시") => HONORIFIC_PROSPECTIVE,
        ContinuationState::Eu if starts_prospective(following, "셨으") => {
            HONORIFIC_PAST_PROSPECTIVE
        }
        ContinuationState::Eu if starts_prospective(following, "시겠으") => {
            HONORIFIC_FUTURE_PROSPECTIVE
        }
        ContinuationState::Past if following.starts_with('을') => PAST_RIEUL_FINAL,
        ContinuationState::Eu if following.starts_with('실') => HONORIFIC_RIEUL_FINAL,
        ContinuationState::Eu if following.starts_with("셨을") => HONORIFIC_PAST_RIEUL_FINAL,
        _ => hao::additional_endings(state, pos, anchor, following),
    };

    let suffix = candidates
        .iter()
        .chain(additional_endings)
        .chain(
            if state == ContinuationState::Eu
                && (following.starts_with("시어") || following.starts_with(['셔', '세']))
            {
                POLITE_HONORIFIC_ENDINGS
            } else {
                &[]
            },
        )
        .filter(|suffix| {
            let dapsigo = suffix.rules.last() == Some(&"ending.connective-dapsigo");
            let requires_token_end = matches!(
                suffix.rules.last().copied(),
                Some(
                    "ending.connective-daganeun"
                        | "ending.interrogative-ryeon"
                        | "ending.interrogative-ngam"
                        | "ending.interrogative-na"
                        | "ending.concessive-nieundeul"
                        | "ending.concessive-damaneun"
                        | "ending.concessive-nama"
                        | "ending.geodeun-short"
                        | "ending.alternating-rak"
                        | "ending.causal-nimankeum"
                        | "ending.causal-jira"
                        | "ending.exclamative-njigo"
                        | "ending.exclamative-numeon"
                        | "ending.conjecture-rieulreora"
                        | "ending.exclamative-rieulsa"
                        | "ending.necessity-yaman"
                        | "ending.formal-intention-question"
                        | "ending.conditional-ryeogeodeun"
                        | "ending.formal-intention-statement"
                        | "ending.final-rieuljiroda"
                        | "ending.doubt-rieulrago"
                        | "ending.conjecture-rieulrera"
                        | "ending.conjecture-rieulre"
                        | "ending.final-rieulse"
                        | "ending.final-merya"
                        | "ending.contrast-rieuljina"
                        | "ending.coordinate-rieuljimyeo"
                        | "ending.connective-rieulsi"
                        | "ending.exclamative-rieulsigo"
                        | "ending.imperative-rieuljieoda"
                        | "ending.contrast-rieulse-maliji"
                        | "ending.exclamative-rieulderani"
                        | "ending.conditional-rieuljindaeneun"
                        | "ending.question-rieulkapsyo"
                        | "ending.causal-rieulsae"
                        | "ending.causal-norani"
                        | "ending.conditional-noramyeon"
                        | "ending.conditional-geodeumyeon"
                        | "ending.formal-depsyo"
                        | "ending.causal-gwande"
                        | "ending.conditional-rieuljaksimyeon"
                        | "ending.interrogative-rieulgeona"
                        | "ending.final-rieuljira"
                        | "ending.final-rieuljinira"
                        | "ending.interrogative-rieulreongo"
                        | "ending.interrogative-rieulssonga"
                        | "ending.copula-olsida"
                        | "ending.copula-concessive-eon"
                        | "ending.retrospective-reoni"
                        | "ending.retrospective-rieulreoni"
                        | "ending.retrospective-reo-final"
                        | "ending.retrospective-reondeul"
                        | "ending.concessive-geonman"
                        | "ending.exclamative-aoeora"
                        | "ending.exclamative-era"
                        | "ending.humble-wa"
                        | "ending.quotative-nyaneuni"
                        | "ending.quotative-nyamyeo"
                        | "ending.quotative-daneuni"
                        | "ending.quotative-janeuni"
                        | "ending.propositive-quotative-adnominal"
                        | "ending.final-gu-exclamative"
                        | "ending.quotative-na"
                        | "ending.quotative-danda"
                        | "ending.quotative-nikka"
                        | "ending.quotative-ni"
                        | "ending.propositive-se"
                        | "ending.directive-ram"
                        | "ending.counterfactual-deondeul"
                        | "ending.dialect-past-je"
                        | "ending.desiderative-jida"
                        | "ending.copula-enumerative-yo"
                        | "ending.colloquial-rieulramyeon"
                )
            ) || dapsigo
                || suffix
                    .rules
                    .ends_with(&["ending.connective-daga", "particle.additive"])
                || suffix
                    .rules
                    .ends_with(&["ending.connective-goseo", "particle.topic"])
                || (suffix
                    .rules
                    .last()
                    .is_some_and(|rule| rule.starts_with("particle."))
                    && suffix.rules.contains(&"ending.interrogative-nga"))
                || suffix.surface.ends_with("든가")
                || matches!(suffix.surface, "자나" | "자손")
                || (suffix.rules.last() == Some(&"ending.connective-go")
                    && suffix.surface.ends_with('구'))
                || (suffix.rules == ["ending.connective-ni"] && suffix.surface.starts_with('으'))
                || matches!(suffix.surface, "으려나" | "시려나");
            following.starts_with(suffix.surface)
                && (suffix.rules.last() != Some(&"ending.copula-enumerative-yo")
                    || following[suffix.surface.len()..]
                        .strip_prefix(',')
                        .unwrap_or(&following[suffix.surface.len()..])
                        .starts_with(|ch: char| ch.is_whitespace() && ch != '\r' && ch != '\n'))
                && (suffix.rules.last() != Some(&"ending.near-rieulrak")
                    || (pos.is_action() && has_separate_malrak(&following[suffix.surface.len()..])))
                && (suffix.rules.last() != Some(&"ending.coordinate-rieuljimyeo")
                    || suffix.surface.contains('을')
                    || pos.is_action()
                    || (suffix.surface == "지며" && anchor.ends_with('을')))
                && (suffix.rules.last() != Some(&"ending.exclamative-rieulsigo")
                    || !pos.is_action())
                && (suffix.rules.last() != Some(&"ending.exclamative-rieulsa")
                    || matches!(
                        pos,
                        PredicatePos::Adjective | PredicatePos::AuxiliaryAdjective
                    ) && state == ContinuationState::RieulFinal)
                && (suffix.rules.last() != Some(&"ending.exclamative-rieulderani")
                    || matches!(
                        pos,
                        PredicatePos::Adjective | PredicatePos::AuxiliaryAdjective
                    ))
                && (suffix.rules.last() != Some(&"ending.imperative-rieuljieoda")
                    || pos.is_action()
                    || pos == PredicatePos::Copula)
                && !(dapsigo
                    && state == ContinuationState::StemEnding
                    && pos.is_action()
                    && suffix.surface == "답시고")
                && (!requires_token_end
                    || !following[suffix.surface.len()..]
                        .chars()
                        .next()
                        .is_some_and(|next| next.is_alphanumeric() || next == '_'))
                && (pos != PredicatePos::Copula
                    || suffix.rules.last() != Some(&"ending.interrogative-rieulgeona"))
                && (pos.is_action()
                    || !suffix.rules.iter().any(|rule| {
                        matches!(
                            *rule,
                            "ending.imperative-ra"
                                | "ending.imperative-sio"
                                | "ending.imperative-sio-short"
                                | "ending.imperative-formal"
                                | "ending.imperative-formal-short"
                                | "ending.propositive"
                                | "ending.earnest-request-sisa"
                                | "ending.intentive-ryeo"
                                | "ending.intentive-ryeogo"
                                | "ending.intentive-ryeodeun"
                                | "ending.intentive-adnominal"
                                | "ending.purpose-reo"
                                | "ending.present-adnominal"
                                | "ending.intent-rieulrae"
                                | "ending.question-rieulkapsyo"
                                | "ending.conditional-rieuljaksimyeon"
                                | "ending.conditional-rieulrachimyeon"
                                | "ending.colloquial-rieulramyeon"
                        )
                    }))
        })
        .max_by_key(|suffix| suffix.surface.len())
        .filter(|suffix| {
            !(suffix.rules.last() == Some(&"ending.connective-na")
                && following[suffix.surface.len()..].starts_with('요'))
        });
    if state == ContinuationState::CopulaRa
        && suffix.is_some_and(|suffix| suffix.surface.is_empty())
        && following
            .chars()
            .next()
            .is_some_and(|next| next.is_alphanumeric() || next == '_')
    {
        return None;
    }
    finish_simple_continuation(state, anchor.len(), suffix)
}

fn finish_simple_continuation(
    state: ContinuationState,
    anchor_len: usize,
    suffix: Option<&Suffix>,
) -> Option<PredicateContinuationMatch> {
    if suffix.is_none()
        && matches!(
            state,
            ContinuationState::Eu
                | ContinuationState::StemEnding
                | ContinuationState::NieunEnding
                | ContinuationState::CompletedNieunEnding
                | ContinuationState::RieulFinal
                | ContinuationState::BieupFinal
                | ContinuationState::Prospective
                | ContinuationState::ReportEnding
        )
    {
        return None;
    }
    Some(matched(anchor_len, suffix))
}

macro_rules! go_extensions {
    ($prefix:literal $(, $prior:literal)*) => {
        &[
            suffix(concat!($prefix, "고는"), &[$($prior,)* "ending.connective-go", "particle.topic"]),
            suffix(concat!($prefix, "곤"), &[$($prior,)* "ending.connective-go", "particle.topic"]),
            suffix(concat!($prefix, "고도"), &[$($prior,)* "ending.connective-go", "particle.additive"]),
            suffix(concat!($prefix, "고야"), &[$($prior,)* "ending.connective-goya"]),
            suffix(concat!($prefix, "고자"), &[$($prior,)* "ending.intentive-goja"]),
        ]
    };
}

fn go_extension(
    state: ContinuationState,
    pos: PredicatePos,
    anchor: &str,
    following: &str,
) -> Option<&'static Suffix> {
    const PLAIN: &[Suffix] = go_extensions!("");
    const HONORIFIC: &[Suffix] = go_extensions!("시", "ending.honorific");
    let endings = match state {
        ContinuationState::StemEnding => PLAIN,
        ContinuationState::Eu if following.starts_with("시고") || following.starts_with("시곤") => {
            HONORIFIC
        }
        _ => return None,
    };
    endings.iter().find(|ending| {
        if !following.strip_prefix(ending.surface).is_some_and(|rest| {
            !rest.starts_with(|next: char| next.is_alphanumeric() || next == '_')
        }) {
            return false;
        }
        match ending.rules.last().copied() {
            Some("particle.topic") => pos != PredicatePos::Copula,
            Some("ending.connective-goya") => pos.is_action(),
            Some("ending.intentive-goja") => {
                pos.is_action() || anchor.ends_with(['있', '없']) || anchor == "계시"
            }
            _ => true,
        }
    })
}

fn declarative_suffix(following: &str) -> Option<&'static Suffix> {
    let ends_at_boundary = |suffix| {
        following.strip_prefix(suffix).is_some_and(|tail| {
            !tail
                .chars()
                .next()
                .is_some_and(|next| next.is_alphanumeric() || next == '_')
        })
    };
    match following.chars().next()? {
        '마' if ends_at_boundary(MANEUN.surface) => Some(&MANEUN),
        '만' if ends_at_boundary(MAN.surface) => Some(&MAN),
        '면' if following.starts_with(DECLARATIVE_MYEONSEO.surface) => Some(&DECLARATIVE_MYEONSEO),
        '면' => Some(&DECLARATIVE_CONDITIONAL),
        '는' if following.starts_with(DECLARATIVE_NEUNDE.surface) => Some(&DECLARATIVE_NEUNDE),
        '는' if following.starts_with(DECLARATIVE_NEUN_GUN_YO.surface) => {
            Some(&DECLARATIVE_NEUN_GUN_YO)
        }
        '는' => Some(&DECLARATIVE_ADNOMINAL),
        '느' if ends_at_boundary(DECLARATIVE_NEUNI.surface) => Some(&DECLARATIVE_NEUNI),
        '고' => Some(&DECLARATIVE_GO),
        '네' if following.starts_with("네요") => Some(&DECLARATIVE_NE_YO),
        '네' => Some(&DECLARATIVE_NE),
        '손' if ends_at_boundary(DECLARATIVE_SON.surface) => Some(&DECLARATIVE_SON),
        '던' if ends_at_boundary(DECLARATIVE_DEONDE_YO.surface) => Some(&DECLARATIVE_DEONDE_YO),
        '던' if ends_at_boundary(DECLARATIVE_DEONDE.surface) => Some(&DECLARATIVE_DEONDE),
        '던' => Some(&DECLARATIVE_RETROSPECTIVE),
        '더' if following.starts_with(DECLARATIVE_DEONIMANEUN.surface) => {
            Some(&DECLARATIVE_DEONIMANEUN)
        }
        '더' if following.starts_with(DECLARATIVE_DEONIMAN.surface) => Some(&DECLARATIVE_DEONIMAN),
        '더' if following.starts_with(DECLARATIVE_DEONI.surface) => Some(&DECLARATIVE_DEONI),
        '더' if ends_at_boundary(DECLARATIVE_DEORA.surface) => Some(&DECLARATIVE_DEORA),
        '나' if ends_at_boundary(DECLARATIVE_NA.surface) => Some(&DECLARATIVE_NA),
        '니' if ends_at_boundary(DECLARATIVE_NIKKANEUN.surface) => Some(&DECLARATIVE_NIKKANEUN),
        '니' if ends_at_boundary(DECLARATIVE_NIKKAYO.surface) => Some(&DECLARATIVE_NIKKAYO),
        '니' if ends_at_boundary(DECLARATIVE_NIKKA.surface) => Some(&DECLARATIVE_NIKKA),
        '니' if ends_at_boundary(DECLARATIVE_NI.surface) => Some(&DECLARATIVE_NI),
        '며' => Some(&DECLARATIVE_MYEO),
        '지' => Some(&DECLARATIVE_JI),
        '오' => Some(&DECLARATIVE_O),
        '우' => Some(&hao::HAO_U),
        _ => None,
    }
}

fn has_separate_malrak(tail: &str) -> bool {
    tail.starts_with(char::is_whitespace)
        && tail
            .trim_start()
            .strip_prefix("말락")
            .is_some_and(|rest| !rest.starts_with(|ch: char| ch.is_alphanumeric() || ch == '_'))
}

fn matched(anchor_len: usize, suffix: Option<&Suffix>) -> PredicateContinuationMatch {
    let consumed_bytes = suffix.map_or(0, |suffix| suffix.surface.len());
    let rule_path = suffix.map_or_else(Vec::new, |suffix| {
        suffix
            .rules
            .iter()
            .copied()
            .map(RuleId::from_static)
            .collect()
    });
    PredicateContinuationMatch {
        token_end: anchor_len + consumed_bytes,
        consumed_bytes,
        rule_path,
    }
}

const fn suffix(surface: &'static str, rules: &'static [&'static str]) -> Suffix {
    Suffix { surface, rules }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_ends_attached_suffix_search_without_changing_bare_rules() {
        for following in ["", " 다", "\t겠", "\n고", "\u{3000}요"] {
            let bare = verify_simple_continuation(
                ContinuationState::AOrEo,
                PredicatePos::Verb,
                "가",
                following,
            )
            .unwrap();
            assert_eq!(bare.consumed_bytes, 0);
            assert!(bare.rule_path.is_empty());
            assert!(
                verify_simple_continuation(
                    ContinuationState::StemEnding,
                    PredicatePos::Verb,
                    "가",
                    following,
                )
                .is_none()
            );
            let copula = verify_simple_continuation(
                ContinuationState::CopulaRa,
                PredicatePos::Copula,
                "이라",
                following,
            )
            .unwrap();
            assert_eq!(copula.consumed_bytes, 0);
            assert_eq!(
                copula.rule_path,
                [RuleId::from("ending.copula-ra-connective")]
            );
        }
    }

    #[test]
    fn bare_interrogative_na_requires_a_question_boundary_or_auxiliary() {
        for following in ["나", "나  \n다음 줄", "나 싶을 정도였다."] {
            let matched = verify_predicate_continuation(
                ContinuationState::StemEnding,
                PredicatePos::Verb,
                "맞",
                following,
            )
            .unwrap();
            assert_eq!(
                matched.rule_path,
                [RuleId::from_static("ending.interrogative-na")]
            );
            assert_eq!(matched.consumed_bytes, "나".len());
        }
        let competing = verify_predicate_continuation(
            ContinuationState::StemEnding,
            PredicatePos::Verb,
            "가",
            "나 대표팀이 도착했다.",
        );
        assert!(competing.is_none_or(|matched| {
            matched
                .rule_path
                .iter()
                .all(|rule| rule.as_str() != "ending.interrogative-na")
        }));
    }

    #[test]
    fn alternating_rak_requires_an_eligible_stem_and_token_end() {
        assert!(
            verify_predicate_continuation(
                ContinuationState::StemEnding,
                PredicatePos::Verb,
                "접",
                "락 펴락"
            )
            .is_none()
        );
        assert!(
            verify_predicate_continuation(
                ContinuationState::Eu,
                PredicatePos::Verb,
                "접으",
                "락말"
            )
            .is_none()
        );
    }

    #[test]
    fn near_rieulrak_requires_a_verb_and_a_separate_malrak() {
        for (pos, following) in [
            (PredicatePos::Verb, "락 그쳤다."),
            (PredicatePos::Verb, "락말락 했다."),
            (PredicatePos::Verb, "락 말락하는 소리."),
            (PredicatePos::Adjective, "락 말락 했다."),
        ] {
            assert!(
                verify_predicate_continuation(
                    ContinuationState::RieulFinal,
                    pos,
                    "들릴",
                    following
                )
                .is_none()
            );
        }
    }

    #[test]
    fn bare_dana_does_not_extend_an_action_verb_stem() {
        let continuation = verify_predicate_continuation(
            ContinuationState::StemEnding,
            PredicatePos::Verb,
            "읽",
            "다나?",
        );
        assert!(continuation.is_none_or(|matched| matched.consumed_bytes == 0));
    }

    #[test]
    fn daganeun_continuation_requires_the_end_of_the_token() {
        for ending in ["다가는", "다간", "단"] {
            let text = format!("{ending}.");
            let found = verify_predicate_continuation(
                ContinuationState::StemEnding,
                PredicatePos::Verb,
                "읽",
                &text,
            )
            .expect("connective ending before punctuation");
            assert_eq!(found.consumed_bytes, ending.len());
            assert_eq!(found.rule_path[0].as_str(), "ending.connective-daganeun");

            let text = format!("{ending}다");
            let found = verify_predicate_continuation(
                ContinuationState::StemEnding,
                PredicatePos::Verb,
                "읽",
                &text,
            );
            assert!(
                found.is_none_or(|matched| !matched
                    .rule_path
                    .iter()
                    .any(|rule| rule.as_str() == "ending.connective-daganeun")),
                "accepted an internal connective ending in {text}",
            );
        }
    }

    #[test]
    fn dagado_consumes_the_particle_at_the_end_of_the_token() {
        let expected = ["ending.connective-daga", "particle.additive"].map(RuleId::from);
        for (state, pos, anchor, ending) in [
            (
                ContinuationState::StemEnding,
                PredicatePos::Verb,
                "읽",
                "다가도",
            ),
            (
                ContinuationState::StemEnding,
                PredicatePos::Adjective,
                "괜찮",
                "다가도",
            ),
            (
                ContinuationState::StemEnding,
                PredicatePos::Copula,
                "이",
                "다가도",
            ),
            (
                ContinuationState::Past,
                PredicatePos::Verb,
                "읽었",
                "다가도",
            ),
            (
                ContinuationState::Future,
                PredicatePos::Verb,
                "읽겠",
                "다가도",
            ),
            (
                ContinuationState::Eu,
                PredicatePos::Verb,
                "읽으",
                "시다가도",
            ),
            (
                ContinuationState::Eu,
                PredicatePos::Verb,
                "읽으",
                "셨다가도",
            ),
            (
                ContinuationState::Eu,
                PredicatePos::Verb,
                "읽으",
                "시겠다가도",
            ),
        ] {
            let text = format!("{ending}, 뒤 절");
            let found = verify_predicate_continuation(state, pos, anchor, &text)
                .expect("connective ending with a particle");
            assert_eq!(found.consumed_bytes, ending.len(), "{anchor}{text}");
            assert!(found.rule_path.ends_with(&expected));

            // An attached topic marker is intentionally invalid in this particle chain.
            let text = format!("{ending}는");
            let found = verify_predicate_continuation(state, pos, anchor, &text);
            assert!(found.is_none_or(|matched| matched.consumed_bytes < ending.len()));
        }
    }

    #[test]
    fn consumes_contracted_nominalizer_with_topic_particle() {
        for (state, pos, anchor, suffix, expected_rules) in [
            (
                ContinuationState::StemEnding,
                PredicatePos::Adjective,
                "맛있",
                "긴",
                &["ending.nominalizer-gi", "particle.topic"][..],
            ),
            (
                ContinuationState::Past,
                PredicatePos::Verb,
                "읽었",
                "긴",
                &["ending.nominalizer-gi", "particle.topic"][..],
            ),
            (
                ContinuationState::Eu,
                PredicatePos::Verb,
                "읽으",
                "시긴",
                &[
                    "ending.honorific",
                    "ending.nominalizer-gi",
                    "particle.topic",
                ][..],
            ),
        ] {
            let following = format!("{suffix} 하다");
            let found = verify_predicate_continuation(state, pos, anchor, &following)
                .expect("nominalized predicate with a topic particle");
            assert_eq!(found.consumed_bytes, suffix.len());
            assert!(
                found
                    .rule_path
                    .iter()
                    .map(RuleId::as_str)
                    .eq(expected_rules.iter().copied())
            );
        }
    }

    #[test]
    fn colloquial_intent_condition_is_terminal_and_requires_an_action() {
        for (pos, following, expected) in [
            (PredicatePos::Verb, "라면 지금 가라.", true),
            (PredicatePos::Verb, "라면집", false),
            (PredicatePos::Adjective, "라면 지금", false),
        ] {
            let found =
                verify_predicate_continuation(ContinuationState::RieulFinal, pos, "갈", following);
            assert_eq!(
                found.is_some_and(|matched| matched
                    .rule_path
                    .iter()
                    .any(|rule| rule.as_str() == "ending.colloquial-rieulramyeon")),
                expected
            );
        }
    }

    #[test]
    fn past_state_consumes_a_bounded_suffix() {
        let matched = verify_predicate_continuation(
            ContinuationState::Past,
            PredicatePos::Verb,
            "걸었",
            "습니다. 다음",
        )
        .expect("valid continuation");
        assert_eq!(matched.consumed_bytes, "습니다".len());
        assert_eq!(matched.token_end, "걸었습니다".len());
        assert_eq!(matched.rule_path[0].as_str(), "ending.polite-declarative");

        let informal = verify_predicate_continuation(
            ContinuationState::Past,
            PredicatePos::Adjective,
            "좋았",
            "어요",
        )
        .expect("past polite continuation");
        assert_eq!(informal.token_end, "좋았어요".len());
        assert_eq!(informal.rule_path[0].as_str(), "ending.past-polite-yo");
    }

    #[test]
    fn prefinal_states_consume_eudoe_connectives() {
        for (state, anchor) in [
            (ContinuationState::Past, "치렀"),
            (ContinuationState::Future, "하겠"),
        ] {
            let matched = verify_predicate_continuation(
                state,
                PredicatePos::Verb,
                anchor,
                "으되 조건은 남는다",
            )
            .expect("eudoe continuation");
            assert_eq!(matched.token_end, format!("{anchor}으되").len());
            assert_eq!(matched.rule_path, [RuleId::from("ending.connective-eudoe")]);
        }
    }

    #[test]
    fn declarative_state_consumes_bounded_continuations() {
        for (following, surface, rule_id) in [
            ("고 말했다", "쓴다고", "ending.quotative-go"),
            ("는 말", "쓴다는", "ending.quotative-adnominal"),
            ("던 말", "쓴다던", "ending.quotative-retrospective"),
            ("면 알겠다", "쓴다면", "ending.conditional"),
            ("니 놀랍다", "쓴다니", "ending.quotative-ni"),
            ("며 나섰다", "쓴다며", "ending.quotative-myeo"),
            ("면서 미뤘다", "쓴다면서", "ending.quotative-myeonseo"),
            ("는데 기다렸다", "쓴다는데", "ending.quotative-neunde"),
            ("지?", "쓴다지", "ending.quotative-ji"),
        ] {
            let matched = verify_predicate_continuation(
                ContinuationState::Declarative,
                PredicatePos::Verb,
                "쓴다",
                following,
            )
            .expect("declarative continuation");
            assert_eq!(matched.token_end, surface.len());
            assert_eq!(matched.rule_path, [RuleId::from(rule_id)]);
        }

        let bare = verify_predicate_continuation(
            ContinuationState::Declarative,
            PredicatePos::Verb,
            "쓴다",
            " 말했다",
        )
        .expect("bare declarative");
        assert_eq!(bare.consumed_bytes, 0);

        let unsupported = verify_predicate_continuation(
            ContinuationState::Declarative,
            PredicatePos::Verb,
            "쓴다",
            "도 말했다",
        )
        .expect("completed declarative remains valid");
        assert_eq!(unsupported.consumed_bytes, 0);
    }

    #[test]
    fn eu_state_requires_a_licensed_suffix() {
        let matched = verify_predicate_continuation(
            ContinuationState::Eu,
            PredicatePos::Verb,
            "걸으",
            "셨다.",
        )
        .expect("valid continuation");
        assert_eq!(matched.token_end, "걸으셨다".len());
        assert!(
            verify_predicate_continuation(ContinuationState::Eu, PredicatePos::Verb, "걸으", "xyz")
                .is_none()
        );

        let connective = verify_predicate_continuation(
            ContinuationState::Eu,
            PredicatePos::Adjective,
            "좋으",
            "니까는 계속한다",
        )
        .expect("reason connective");
        assert_eq!(connective.token_end, "좋으니까는".len());
        assert_eq!(connective.consumed_bytes, "니까는".len());

        let contracted = verify_predicate_continuation(
            ContinuationState::Eu,
            PredicatePos::Adjective,
            "좋으",
            "니깐 계속한다",
        )
        .expect("contracted reason connective");
        assert_eq!(contracted.token_end, "좋으니깐".len());

        let prospective = verify_predicate_continuation(
            ContinuationState::Eu,
            PredicatePos::Verb,
            "얻으",
            "리라고 생각했다",
        )
        .expect("prospective quotative");
        assert_eq!(prospective.token_end, "얻으리라고".len());

        let prospective_final = verify_predicate_continuation(
            ContinuationState::Eu,
            PredicatePos::Verb,
            "않으",
            "리라 생각했다",
        )
        .expect("prospective final");
        assert_eq!(prospective_final.token_end, "않으리라".len());
        assert_eq!(
            prospective_final.rule_path,
            [RuleId::from("ending.prospective-final")]
        );
    }

    #[test]
    fn eu_state_consumes_honorific_imperative_and_past_continuations() {
        for (following, expected, rules) in [
            (
                "세요",
                "걸으세요",
                vec!["ending.honorific", "ending.polite-imperative"],
            ),
            (
                "셨고",
                "걸으셨고",
                vec!["ending.honorific", "ending.past", "ending.connective-go"],
            ),
            (
                "셨던",
                "걸으셨던",
                vec![
                    "ending.honorific",
                    "ending.past",
                    "ending.retrospective-adnominal",
                ],
            ),
        ] {
            let matched = verify_predicate_continuation(
                ContinuationState::Eu,
                PredicatePos::Verb,
                "걸으",
                following,
            )
            .expect("licensed honorific continuation");
            assert_eq!(matched.token_end, expected.len());
            assert_eq!(
                matched.rule_path,
                rules.into_iter().map(RuleId::from).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn causal_mae_does_not_consume_a_bare_ending_after_a_consonant() {
        assert!(
            verify_predicate_continuation(
                ContinuationState::StemEnding,
                PredicatePos::Verb,
                "먹",
                "매 기쁘다."
            )
            .is_none()
        );
    }

    #[test]
    fn promise_ma_requires_eu_or_retained_rieul_on_action_verbs() {
        for (state, pos, anchor) in [
            (ContinuationState::StemEnding, PredicatePos::Verb, "갚"),
            (ContinuationState::Eu, PredicatePos::Adjective, "좋으"),
        ] {
            let result = verify_predicate_continuation(state, pos, anchor, "마.");
            assert_eq!(result.map_or(0, |matched| matched.consumed_bytes), 0);
        }
    }

    #[test]
    fn self_question_dam_preserves_stem_and_position_constraints() {
        for (state, pos, anchor, tail) in [
            (
                ContinuationState::StemEnding,
                PredicatePos::Verb,
                "마시",
                "담?",
            ),
            (
                ContinuationState::StemEnding,
                PredicatePos::Verb,
                "읽",
                "담?",
            ),
            (
                ContinuationState::StemEnding,
                PredicatePos::Verb,
                "살",
                "는담?",
            ),
            (
                ContinuationState::ReportEnding,
                PredicatePos::Adjective,
                "좋은",
                "담?",
            ),
        ] {
            assert!(verify_predicate_continuation(state, pos, anchor, tail).is_none());
        }
    }

    #[test]
    fn continuation_respects_ending_paths_and_pos_requirements() {
        let future = verify_predicate_continuation(
            ContinuationState::Eu,
            PredicatePos::Verb,
            "걸으",
            "시겠습니다",
        )
        .expect("honorific future path");
        assert_eq!(future.token_end, "걸으시겠습니다".len());

        assert!(
            verify_predicate_continuation(ContinuationState::AOrEo, PredicatePos::Verb, "가", "라")
                .is_some()
        );
        let adjective = verify_predicate_continuation(
            ContinuationState::AOrEo,
            PredicatePos::Adjective,
            "예뻐",
            "라",
        )
        .expect("adjective exclamative");
        assert_eq!(adjective.token_end, "예뻐라".len());
        assert_eq!(
            adjective.rule_path,
            [RuleId::from("ending.exclamative-aoeora")]
        );
    }

    #[test]
    fn terminal_and_completed_vowel_states_accept_a_boundary() {
        for state in [ContinuationState::Terminal, ContinuationState::AOrEo] {
            let matched = verify_predicate_continuation(state, PredicatePos::Verb, "걸어", " 갔다")
                .expect("boundary is valid");
            assert_eq!(matched.consumed_bytes, 0);
        }
    }

    #[test]
    fn uses_the_longest_vowel_and_future_continuations() {
        let aeo = verify_predicate_continuation(
            ContinuationState::AOrEo,
            PredicatePos::Verb,
            "걸어",
            "서도 좋다",
        )
        .expect("valid continuation");
        assert_eq!(aeo.token_end, "걸어서도".len());
        assert_eq!(aeo.rule_path.len(), 2);

        let future = verify_predicate_continuation(
            ContinuationState::Future,
            PredicatePos::Verb,
            "걷겠",
            "습니다",
        )
        .expect("valid continuation");
        assert_eq!(future.token_end, "걷겠습니다".len());
    }

    #[test]
    fn accepts_gold_retrospective_quotative_and_change_suffixes() {
        let retrospective = verify_predicate_continuation(
            ContinuationState::Past,
            PredicatePos::Adjective,
            "예뻤",
            "던",
        )
        .expect("retrospective adnominal");
        assert_eq!(retrospective.consumed_bytes, "던".len());

        let quotative = verify_predicate_continuation(
            ContinuationState::Past,
            PredicatePos::Verb,
            "되었",
            "다고",
        )
        .expect("quotative connective");
        assert_eq!(quotative.consumed_bytes, "다고".len());

        let past_adnominal = verify_predicate_continuation(
            ContinuationState::Past,
            PredicatePos::Verb,
            "불렀",
            "을 때",
        )
        .expect("past adnominal");
        assert_eq!(past_adnominal.token_end, "불렀을".len());
        assert_eq!(
            past_adnominal.rule_path[0].as_str(),
            "ending.future-adnominal"
        );

        let changed = verify_predicate_continuation(
            ContinuationState::AOrEo,
            PredicatePos::Adjective,
            "빨라",
            "졌다",
        )
        .expect("change auxiliary");
        assert_eq!(changed.consumed_bytes, "졌다".len());
    }

    #[test]
    fn resultative_uses_the_auxiliary_verbs_ending_and_provenance() {
        for (pos, anchor, following, rules) in [
            (
                PredicatePos::Verb,
                "다뤄",
                "진다",
                &["ending.declarative"][..],
            ),
            (
                PredicatePos::Verb,
                "바꿔",
                "진다고",
                &["ending.declarative", "ending.quotative-go"],
            ),
            (
                PredicatePos::Adjective,
                "흐려",
                "지더니",
                &["ending.retrospective-connective"],
            ),
            (
                PredicatePos::Verb,
                "버려",
                "졌던가",
                &["ending.past", "ending.retrospective-question-deon"],
            ),
            (
                PredicatePos::Adjective,
                "넓어",
                "지겠다",
                &["ending.future", "ending.final-da"],
            ),
        ] {
            let matched =
                verify_predicate_continuation(ContinuationState::AOrEo, pos, anchor, following)
                    .expect("resultative continuation");
            assert_eq!(matched.token_end, anchor.len() + following.len());
            assert!(
                matched
                    .rule_path
                    .iter()
                    .map(RuleId::as_str)
                    .eq(std::iter::once("ending.auxiliary-jida").chain(rules.iter().copied()))
            );
        }
    }

    #[test]
    fn accepts_bounded_progression_auxiliary_suffixes() {
        let coordinate = verify_predicate_continuation(
            ContinuationState::AOrEo,
            PredicatePos::Verb,
            "망해",
            "가고 있다",
        )
        .expect("progression coordinate");
        assert_eq!(coordinate.consumed_bytes, "가고".len());
        assert_eq!(
            coordinate.rule_path,
            ["ending.auxiliary-gada", "ending.connective-go"]
                .into_iter()
                .map(RuleId::from)
                .collect::<Vec<_>>()
        );

        let required = verify_predicate_continuation(
            ContinuationState::AOrEo,
            PredicatePos::Verb,
            "만들어",
            "가야 한다",
        )
        .expect("progression requirement");
        assert_eq!(required.consumed_bytes, "가야".len());

        for (anchor, following, surface, rules) in [
            ("이어", "가게 되었다", "가게", &["ending.adverbial-ge"][..]),
            (
                "이어",
                "갈 전망이다",
                "갈",
                &["ending.future-adnominal"][..],
            ),
            (
                "굳어져",
                "갔다.",
                "갔다",
                &["ending.past", "ending.final-da"][..],
            ),
        ] {
            let progression = verify_predicate_continuation(
                ContinuationState::AOrEo,
                PredicatePos::Verb,
                anchor,
                following,
            )
            .expect("progression auxiliary");
            assert_eq!(progression.consumed_bytes, surface.len());
            assert!(
                progression
                    .rule_path
                    .iter()
                    .map(RuleId::as_str)
                    .eq(std::iter::once("ending.auxiliary-gada").chain(rules.iter().copied()))
            );
        }

        let unsupported = verify_predicate_continuation(
            ContinuationState::AOrEo,
            PredicatePos::Verb,
            "해",
            "가며 배운다",
        )
        .expect("completed vowel anchor remains valid");
        assert_eq!(unsupported.consumed_bytes, 0);
    }

    #[test]
    fn accepts_bounded_past_interrogative_suffixes() {
        let topicalized = verify_predicate_continuation(
            ContinuationState::Past,
            PredicatePos::Verb,
            "했",
            "느냐는 문제",
        )
        .expect("topicalized past interrogative");
        assert_eq!(topicalized.consumed_bytes, "느냐는".len());
        assert_eq!(
            topicalized.rule_path,
            ["ending.interrogative-neunya", "particle.topic"]
                .into_iter()
                .map(RuleId::from)
                .collect::<Vec<_>>()
        );

        let bare = verify_predicate_continuation(
            ContinuationState::Past,
            PredicatePos::Verb,
            "먹었",
            "느냐?",
        )
        .expect("bare past interrogative");
        assert_eq!(bare.consumed_bytes, "느냐".len());

        let unsupported = verify_predicate_continuation(
            ContinuationState::Past,
            PredicatePos::Verb,
            "했",
            "느냐도 논점이다",
        )
        .expect("past interrogative remains valid");
        assert_eq!(unsupported.consumed_bytes, "느냐".len());
    }
}
