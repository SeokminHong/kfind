use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;

use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use yada::DoubleArray;
use yada::builder::DoubleArrayBuilder;

use crate::{DataError, DataErrorKind, DataFinePos, MecabSourceMorphologyEntry, SourceLocation};

mod nominal_roles;
mod payload;

pub use nominal_roles::NominalRole;
use nominal_roles::NominalRoleLayout;
use payload::{ComponentPosLayout, PayloadLayout, StringLayout};

const MAGIC: &[u8; 8] = b"KFCMPLT\0";
const SCHEMA_VERSION: u32 = 5;
const LEGACY_NOMINAL_ROLE_SCHEMA_VERSION: u32 = 6;
const NOMINAL_ROLE_SCHEMA_VERSION: u32 = 7;
const INDEX_KIND_DOUBLE_ARRAY: u8 = 1;
const SECTION_COUNT: usize = 3;
const RESOURCE_VERSION_LEN: usize = 32;
#[cfg(test)]
const SECTION_LENGTHS_OFFSET: usize = 92;
const HEADER_LEN: usize = 212;
const NOMINAL_ROLE_HEADER_LEN: usize = HEADER_LEN + 8 + 32;
pub const MAX_COMPONENT_RESOURCE_BYTES: usize = 128 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const PARALLEL_DIGEST_MIN_SECTION_LEN: usize = 1024 * 1024;

pub const COMPONENT_RESOURCE_SOURCE_DIGEST: [u8; 32] = [
    0xfd, 0x62, 0xd3, 0xd6, 0xd8, 0xfa, 0x85, 0x14, 0x55, 0x28, 0x06, 0x5f, 0xab, 0xad, 0x4d, 0x7c,
    0xb2, 0x0f, 0x6b, 0x22, 0x01, 0xe7, 0x1b, 0xe4, 0x08, 0x1a, 0x4e, 0x97, 0x01, 0xa5, 0xb3, 0x30,
];
pub const COMPONENT_RESOURCE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComponentPart<'a> {
    pub span: Range<usize>,
    pub pos: &'a str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComponentAnalysis<'a> {
    pub pos: &'a str,
    pub positions: &'a [ComponentPos],
    pub components: Vec<ComponentPart<'a>>,
}

#[derive(Clone, Copy)]
pub struct ComponentAnalysisRef<'a> {
    resource: &'a ComponentResource,
    record: u32,
}

impl fmt::Debug for ComponentAnalysisRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ComponentAnalysisRef")
            .field("record", &self.record)
            .finish_non_exhaustive()
    }
}

impl<'a> ComponentAnalysisRef<'a> {
    #[must_use]
    pub fn pos(self) -> &'a str {
        self.resource
            .analysis_pos(self.record)
            .expect("validated component analysis has a POS")
    }

    #[must_use]
    pub fn positions(self) -> &'a [ComponentPos] {
        self.resource
            .analysis_positions(self.record)
            .expect("validated component analysis has typed POS positions")
    }

    pub fn components(self) -> impl ExactSizeIterator<Item = ComponentPart<'a>> + Clone + 'a {
        self.resource
            .analysis_components(self.record)
            .expect("validated component analysis has a component range")
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(transparent)]
pub struct ComponentPos(u8);

impl ComponentPos {
    pub const NNG: Self = Self(DataFinePos::Nng.code());
    pub const NNP: Self = Self(DataFinePos::Nnp.code());
    pub const NNB: Self = Self(DataFinePos::Nnb.code());
    pub const NR: Self = Self(DataFinePos::Nr.code());
    pub const NP: Self = Self(DataFinePos::Np.code());
    pub const VV: Self = Self(DataFinePos::Vv.code());
    pub const VA: Self = Self(DataFinePos::Va.code());
    pub const VX: Self = Self(DataFinePos::Vx.code());
    pub const VCP: Self = Self(DataFinePos::Vcp.code());
    pub const VCN: Self = Self(DataFinePos::Vcn.code());
    pub const MM: Self = Self(DataFinePos::Mm.code());
    pub const MAG: Self = Self(DataFinePos::Mag.code());
    pub const MAJ: Self = Self(DataFinePos::Maj.code());
    pub const IC: Self = Self(DataFinePos::Ic.code());
    pub const JKS: Self = Self(DataFinePos::Jks.code());
    pub const JKC: Self = Self(DataFinePos::Jkc.code());
    pub const JKG: Self = Self(DataFinePos::Jkg.code());
    pub const JKO: Self = Self(DataFinePos::Jko.code());
    pub const JKB: Self = Self(DataFinePos::Jkb.code());
    pub const JKV: Self = Self(DataFinePos::Jkv.code());
    pub const JKQ: Self = Self(DataFinePos::Jkq.code());
    pub const JX: Self = Self(DataFinePos::Jx.code());
    pub const JC: Self = Self(DataFinePos::Jc.code());
    pub const NNBC: Self = Self(23);
    pub const EP: Self = Self(24);
    pub const EF: Self = Self(25);
    pub const EC: Self = Self(26);
    pub const ETN: Self = Self(27);
    pub const ETM: Self = Self(28);
    pub const XPN: Self = Self(29);
    pub const XSN: Self = Self(30);
    pub const XSV: Self = Self(31);
    pub const XSA: Self = Self(32);
    pub const XR: Self = Self(33);
    const OTHER_ENDING: Self = Self(34);
    const OTHER_PARTICLE: Self = Self(35);
    const OTHER_PREDICATE: Self = Self(36);
    const OTHER: Self = Self(37);
    const OTHER_NOMINAL: Self = Self(38);

    fn parse(value: &str) -> Self {
        if let Some(pos) = DataFinePos::parse(value) {
            return Self(pos.code());
        }
        match value {
            "NNBC" => Self::NNBC,
            "EP" => Self::EP,
            "EF" => Self::EF,
            "EC" => Self::EC,
            "ETN" => Self::ETN,
            "ETM" => Self::ETM,
            "XPN" => Self::XPN,
            "XSN" => Self::XSN,
            "XSV" => Self::XSV,
            "XSA" => Self::XSA,
            "XR" => Self::XR,
            _ if value.starts_with('E') => Self::OTHER_ENDING,
            _ if value.starts_with('J') => Self::OTHER_PARTICLE,
            _ if value.starts_with('V') => Self::OTHER_PREDICATE,
            _ if value.starts_with('N') => Self::OTHER_NOMINAL,
            _ => Self::OTHER,
        }
    }

    #[must_use]
    pub fn fine_pos(self) -> Option<DataFinePos> {
        DataFinePos::from_code(self.0)
    }

    #[must_use]
    pub const fn is_nominal(self) -> bool {
        self.0 <= Self::NP.0
    }

    #[must_use]
    pub const fn is_nominal_tag(self) -> bool {
        self.is_nominal() || self.0 == Self::NNBC.0 || self.0 == Self::OTHER_NOMINAL.0
    }

    #[must_use]
    pub const fn is_predicate(self) -> bool {
        self.0 >= Self::VV.0 && self.0 <= Self::VCN.0
    }

    #[must_use]
    pub const fn is_predicate_tag(self) -> bool {
        self.is_predicate() || self.0 == Self::OTHER_PREDICATE.0
    }

    #[must_use]
    pub const fn is_ending(self) -> bool {
        matches!(
            self,
            Self::EP | Self::EF | Self::EC | Self::ETN | Self::ETM | Self::OTHER_ENDING
        )
    }

    #[must_use]
    pub const fn is_particle(self) -> bool {
        (self.0 >= Self::JKS.0 && self.0 <= Self::JC.0) || self.0 == Self::OTHER_PARTICLE.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComponentResourceStats {
    pub schema_version: u32,
    pub resource_version: String,
    pub surface_count: u32,
    pub analysis_count: u32,
    pub component_count: u32,
    pub pos_counts: BTreeMap<String, u32>,
}

#[derive(Clone, Debug)]
struct Sections {
    index: Range<usize>,
    payload: Range<usize>,
    strings: Range<usize>,
}

#[derive(Debug)]
pub struct ComponentResource {
    bytes: Box<[u8]>,
    stats: ComponentResourceStats,
    sections: Sections,
    payload: PayloadLayout,
    strings: StringLayout,
    positions: ComponentPosLayout,
    nominal_roles: Option<(Range<usize>, NominalRoleLayout)>,
}

impl ComponentResource {
    #[must_use]
    pub fn stats(&self) -> &ComponentResourceStats {
        &self.stats
    }

    #[must_use]
    pub fn has_nominal_role(&self, noun: &str, role: NominalRole) -> bool {
        self.nominal_roles
            .as_ref()
            .is_some_and(|(range, layout)| layout.contains(&self.bytes[range.clone()], noun, role))
    }

    #[must_use]
    pub fn has_nominal_roles(&self) -> bool {
        self.nominal_roles.is_some()
    }

    #[must_use]
    pub fn into_bytes(self) -> Box<[u8]> {
        self.bytes
    }

    pub fn common_prefixes<'a>(
        &'a self,
        input: &[u8],
        mut emit: impl FnMut(usize, &[ComponentAnalysis<'a>]),
    ) {
        self.common_prefix_groups(input, |length, analyses| emit(length, &analyses));
    }

    pub fn common_prefix_groups<'a>(
        &'a self,
        input: &[u8],
        mut emit: impl FnMut(usize, Vec<ComponentAnalysis<'a>>),
    ) {
        let index = DoubleArray::new(&self.bytes[self.sections.index.clone()]);
        let payload = &self.bytes[self.sections.payload.clone()];
        let strings = &self.bytes[self.sections.strings.clone()];
        for (group, length) in index.common_prefix_search(input) {
            if let Some(analyses) =
                self.payload
                    .group(payload, group, strings, &self.strings, &self.positions)
            {
                emit(length, analyses);
            }
        }
    }

    pub fn common_prefix_analysis_refs<'a>(
        &'a self,
        input: &[u8],
        mut emit: impl FnMut(usize, ComponentAnalysisRef<'a>),
    ) {
        let index = DoubleArray::new(&self.bytes[self.sections.index.clone()]);
        let payload = &self.bytes[self.sections.payload.clone()];
        for (group, length) in index.common_prefix_search(input) {
            let Some(records) = self.payload.group_range(payload, group) else {
                continue;
            };
            for record in records {
                emit(
                    length,
                    ComponentAnalysisRef {
                        resource: self,
                        record,
                    },
                );
            }
        }
    }

    pub fn common_prefix_positions<'a>(
        &'a self,
        input: &[u8],
        mut emit: impl FnMut(usize, &'a [ComponentPos]),
    ) {
        let index = DoubleArray::new(&self.bytes[self.sections.index.clone()]);
        let payload = &self.bytes[self.sections.payload.clone()];
        for (group, length) in index.common_prefix_search(input) {
            self.payload
                .for_each_positions(payload, group, &self.positions, |positions| {
                    emit(length, positions);
                });
        }
    }

    fn analysis_pos(&self, record: u32) -> Option<&str> {
        self.payload.analysis_pos(
            &self.bytes[self.sections.payload.clone()],
            record,
            &self.bytes[self.sections.strings.clone()],
            &self.strings,
        )
    }

    fn analysis_positions(&self, record: u32) -> Option<&[ComponentPos]> {
        self.payload.analysis_positions(
            &self.bytes[self.sections.payload.clone()],
            record,
            &self.positions,
        )
    }

    fn analysis_components(
        &self,
        record: u32,
    ) -> Option<impl ExactSizeIterator<Item = ComponentPart<'_>> + Clone + '_> {
        self.payload.analysis_components(
            &self.bytes[self.sections.payload.clone()],
            record,
            &self.bytes[self.sections.strings.clone()],
            &self.strings,
        )
    }
}

pub fn encode_component_resource(
    source_digest: [u8; 32],
    entries: &[MecabSourceMorphologyEntry],
) -> Result<Vec<u8>, DataError> {
    encode_resource(source_digest, entries, None)
}

pub fn encode_component_resource_with_nominal_roles(
    source_digest: [u8; 32],
    entries: &[MecabSourceMorphologyEntry],
    roles: &[(&str, NominalRole)],
) -> Result<Vec<u8>, DataError> {
    let section = nominal_roles::encode(roles)?;
    encode_resource(source_digest, entries, Some(&section))
}

fn encode_resource(
    source_digest: [u8; 32],
    entries: &[MecabSourceMorphologyEntry],
    roles: Option<&[u8]>,
) -> Result<Vec<u8>, DataError> {
    let mut grouped = BTreeMap::<String, Vec<MecabSourceMorphologyEntry>>::new();
    for entry in entries {
        let surface = entry.surface.nfc().collect::<String>();
        if surface.is_empty() {
            return Err(build_error("component entry surface is empty"));
        }
        if crate::mecab::is_mistagged_saisiot_determiner(&surface, &entry.pos) {
            continue;
        }
        grouped.entry(surface).or_default().push(entry.clone());
    }
    if grouped.is_empty() {
        return Err(build_error("component entries are empty"));
    }
    for analyses in grouped.values_mut() {
        analyses.sort_unstable();
        analyses.dedup();
    }
    let groups = grouped.into_iter().collect::<Vec<_>>();
    let keys = groups
        .iter()
        .enumerate()
        .map(|(group, (surface, _))| {
            Ok((
                surface.as_bytes(),
                u32::try_from(group).map_err(build_conversion_error)?,
            ))
        })
        .collect::<Result<Vec<_>, DataError>>()?;
    let index = DoubleArrayBuilder::build(&keys)
        .ok_or_else(|| build_error("failed to build component Double-Array index"))?;
    let encoded = payload::encode(&groups)?;
    let sections: [&[u8]; SECTION_COUNT] = [&index, &encoded.bytes, &encoded.strings];
    let (schema, header_len) = if roles.is_some() {
        (NOMINAL_ROLE_SCHEMA_VERSION, NOMINAL_ROLE_HEADER_LEN)
    } else {
        (SCHEMA_VERSION, HEADER_LEN)
    };
    let mut output = Vec::with_capacity(
        header_len
            + sections.iter().map(|section| section.len()).sum::<usize>()
            + roles.map_or(0, <[u8]>::len),
    );
    output.extend_from_slice(MAGIC);
    output.extend_from_slice(&schema.to_le_bytes());
    output.push(INDEX_KIND_DOUBLE_ARRAY);
    output.extend_from_slice(&[0; 3]);
    output.extend_from_slice(&source_digest);
    output.extend_from_slice(&encoded_resource_version()?);
    output.extend_from_slice(
        &u32::try_from(groups.len())
            .map_err(build_conversion_error)?
            .to_le_bytes(),
    );
    output.extend_from_slice(&encoded.analysis_count.to_le_bytes());
    output.extend_from_slice(&encoded.component_count.to_le_bytes());
    for section in sections {
        output.extend_from_slice(
            &u64::try_from(section.len())
                .map_err(build_conversion_error)?
                .to_le_bytes(),
        );
    }
    for section in sections {
        output.extend_from_slice(&sha256(section));
    }
    if let Some(roles) = roles {
        output.extend_from_slice(
            &u64::try_from(roles.len())
                .map_err(build_conversion_error)?
                .to_le_bytes(),
        );
        output.extend_from_slice(&sha256(roles));
    }
    if output.len() != header_len {
        return Err(build_error("component header length is inconsistent"));
    }
    for section in sections {
        output.extend_from_slice(section);
    }
    if let Some(roles) = roles {
        output.extend_from_slice(roles);
    }
    Ok(output)
}

pub fn decode_component_resource(
    source: &str,
    input: Vec<u8>,
    expected_source_digest: &[u8; 32],
) -> Result<ComponentResource, DataError> {
    validate_encoded_size(input.len(), source)?;
    let bytes = input.into_boxed_slice();
    if bytes.len() < HEADER_LEN || bytes.get(..MAGIC.len()) != Some(MAGIC) {
        return Err(resource_error(source, "truncated header or invalid magic"));
    }
    let mut cursor = MAGIC.len();
    let schema =
        read_u32(&bytes, &mut cursor).map_err(|message| resource_error(source, message))?;
    if !matches!(
        schema,
        SCHEMA_VERSION | LEGACY_NOMINAL_ROLE_SCHEMA_VERSION | NOMINAL_ROLE_SCHEMA_VERSION
    ) {
        return Err(DataError::new(
            SourceLocation::new(source),
            DataErrorKind::ComponentResourceSchema {
                expected: NOMINAL_ROLE_SCHEMA_VERSION,
                actual: schema,
            },
        ));
    }
    if bytes[cursor] != INDEX_KIND_DOUBLE_ARRAY || bytes[cursor + 1..cursor + 4] != [0; 3] {
        return Err(resource_error(
            source,
            "unsupported index kind or reserved bytes",
        ));
    }
    cursor += 4;
    let source_digest =
        read_array::<32>(&bytes, &mut cursor).map_err(|message| resource_error(source, message))?;
    if &source_digest != expected_source_digest {
        return Err(DataError::new(
            SourceLocation::new(source),
            DataErrorKind::ComponentResourceSourceMismatch,
        ));
    }
    let version_bytes = read_array::<RESOURCE_VERSION_LEN>(&bytes, &mut cursor)
        .map_err(|message| resource_error(source, message))?;
    let resource_version = decode_resource_version(source, &version_bytes)?;
    if resource_version != COMPONENT_RESOURCE_VERSION {
        return Err(DataError::new(
            SourceLocation::new(source),
            DataErrorKind::ComponentResourceVersionMismatch {
                expected: COMPONENT_RESOURCE_VERSION.to_owned(),
                actual: resource_version.to_owned(),
            },
        ));
    }
    let surface_count =
        read_u32(&bytes, &mut cursor).map_err(|message| resource_error(source, message))?;
    let analysis_count =
        read_u32(&bytes, &mut cursor).map_err(|message| resource_error(source, message))?;
    let component_count =
        read_u32(&bytes, &mut cursor).map_err(|message| resource_error(source, message))?;
    if surface_count == 0 || analysis_count == 0 {
        return Err(resource_error(source, "empty resource counts"));
    }
    let mut lengths = [0_usize; SECTION_COUNT];
    for length in &mut lengths {
        *length = usize::try_from(
            read_u64(&bytes, &mut cursor).map_err(|message| resource_error(source, message))?,
        )
        .map_err(|error| resource_error(source, &error.to_string()))?;
    }
    let mut digests = [[0_u8; 32]; SECTION_COUNT];
    for digest in &mut digests {
        *digest =
            read_array(&bytes, &mut cursor).map_err(|message| resource_error(source, message))?;
    }
    if cursor != HEADER_LEN {
        return Err(resource_error(source, "invalid header length"));
    }
    let nominal_roles = if schema != SCHEMA_VERSION {
        let len = read_u64(&bytes, &mut cursor)
            .ok()
            .and_then(|len| usize::try_from(len).ok())
            .ok_or_else(|| resource_error(source, "invalid nominal role section length"))?;
        let digest = read_array::<32>(&bytes, &mut cursor)
            .map_err(|message| resource_error(source, message))?;
        let start = bytes
            .len()
            .checked_sub(len)
            .filter(|start| *start >= cursor)
            .ok_or_else(|| resource_error(source, "truncated nominal role section"))?;
        let section = &bytes[start..];
        if sha256(section) != digest {
            return Err(resource_error(
                source,
                "nominal role section digest mismatch",
            ));
        }
        Some((
            start..bytes.len(),
            NominalRoleLayout::parse(
                source,
                section,
                schema == LEGACY_NOMINAL_ROLE_SCHEMA_VERSION,
            )?,
        ))
    } else {
        None
    };
    let component_end = nominal_roles
        .as_ref()
        .map_or(bytes.len(), |(range, _)| range.start);
    let ranges = section_ranges(source, component_end, cursor, lengths)?;
    let sections = Sections {
        index: ranges[0].clone(),
        payload: ranges[1].clone(),
        strings: ranges[2].clone(),
    };
    let (strings, payload, pos_counts) = validate_resource_sections(
        source,
        &bytes,
        &ranges,
        digests,
        &sections,
        surface_count,
        analysis_count,
        component_count,
    )?;
    let positions = ComponentPosLayout::parse(source, &bytes[sections.strings.clone()], &strings)?;
    Ok(ComponentResource {
        bytes,
        stats: ComponentResourceStats {
            schema_version: schema,
            resource_version: resource_version.to_owned(),
            surface_count,
            analysis_count,
            component_count,
            pos_counts,
        },
        sections,
        payload,
        strings,
        positions,
        nominal_roles,
    })
}

fn validate_encoded_size(len: usize, source: &str) -> Result<(), DataError> {
    if len > MAX_COMPONENT_RESOURCE_BYTES {
        return Err(resource_error(source, "resource size exceeds the limit"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn validate_resource_layout(
    source: &str,
    bytes: &[u8],
    sections: &Sections,
    surface_count: u32,
    analysis_count: u32,
    component_count: u32,
) -> Result<(StringLayout, PayloadLayout, BTreeMap<String, u32>), DataError> {
    if sections.index.is_empty() || !sections.index.len().is_multiple_of(4) {
        return Err(resource_error(source, "invalid Double-Array section"));
    }
    if sections.payload.is_empty() || sections.strings.is_empty() {
        return Err(resource_error(source, "empty structural section"));
    }
    let strings = StringLayout::parse(source, &bytes[sections.strings.clone()])?;
    let (payload, pos_counts) = PayloadLayout::parse(
        source,
        &bytes[sections.payload.clone()],
        surface_count,
        analysis_count,
        component_count,
        &bytes[sections.strings.clone()],
        &strings,
    )?;
    Ok((strings, payload, pos_counts))
}

#[cfg(target_arch = "wasm32")]
#[allow(clippy::too_many_arguments)]
fn validate_resource_sections(
    source: &str,
    bytes: &[u8],
    ranges: &[Range<usize>; SECTION_COUNT],
    digests: [[u8; 32]; SECTION_COUNT],
    sections: &Sections,
    surface_count: u32,
    analysis_count: u32,
    component_count: u32,
) -> Result<(StringLayout, PayloadLayout, BTreeMap<String, u32>), DataError> {
    validate_section_digests(source, bytes, ranges, digests)?;
    validate_resource_layout(
        source,
        bytes,
        sections,
        surface_count,
        analysis_count,
        component_count,
    )
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
fn validate_resource_sections(
    source: &str,
    bytes: &[u8],
    ranges: &[Range<usize>; SECTION_COUNT],
    digests: [[u8; 32]; SECTION_COUNT],
    sections: &Sections,
    surface_count: u32,
    analysis_count: u32,
    component_count: u32,
) -> Result<(StringLayout, PayloadLayout, BTreeMap<String, u32>), DataError> {
    if ranges[0].len() < PARALLEL_DIGEST_MIN_SECTION_LEN
        || ranges[1].len() < PARALLEL_DIGEST_MIN_SECTION_LEN
    {
        validate_section_digests(source, bytes, ranges, digests)?;
        return validate_resource_layout(
            source,
            bytes,
            sections,
            surface_count,
            analysis_count,
            component_count,
        );
    }

    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name("kfind-component-payload-validation".to_owned())
            .spawn_scoped(scope, || {
                validate_resource_layout(
                    source,
                    bytes,
                    sections,
                    surface_count,
                    analysis_count,
                    component_count,
                )
            });
        let digest_result = validate_section_digests(source, bytes, ranges, digests);
        let Ok(worker) = worker else {
            digest_result?;
            return validate_resource_layout(
                source,
                bytes,
                sections,
                surface_count,
                analysis_count,
                component_count,
            );
        };
        let layout_result = worker
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
        digest_result?;
        layout_result
    })
}

fn encoded_resource_version() -> Result<[u8; RESOURCE_VERSION_LEN], DataError> {
    let version = COMPONENT_RESOURCE_VERSION.as_bytes();
    if version.is_empty() || version.len() > RESOURCE_VERSION_LEN {
        return Err(build_error(
            "component resource version does not fit the header",
        ));
    }
    let mut encoded = [0_u8; RESOURCE_VERSION_LEN];
    encoded[..version.len()].copy_from_slice(version);
    Ok(encoded)
}

fn decode_resource_version<'a>(
    source: &str,
    encoded: &'a [u8; RESOURCE_VERSION_LEN],
) -> Result<&'a str, DataError> {
    let end = encoded
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(encoded.len());
    if end == 0 || encoded[end..].iter().any(|byte| *byte != 0) {
        return Err(resource_error(source, "invalid component resource version"));
    }
    std::str::from_utf8(&encoded[..end]).map_err(|error| {
        resource_error(
            source,
            &format!("invalid component resource version: {error}"),
        )
    })
}

fn validate_section_digests(
    source: &str,
    bytes: &[u8],
    ranges: &[Range<usize>; SECTION_COUNT],
    expected: [[u8; 32]; SECTION_COUNT],
) -> Result<(), DataError> {
    if section_digests(bytes, ranges) != expected {
        return Err(resource_error(source, "section digest mismatch"));
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn section_digests(
    bytes: &[u8],
    ranges: &[Range<usize>; SECTION_COUNT],
) -> [[u8; 32]; SECTION_COUNT] {
    sequential_section_digests(bytes, ranges)
}

#[cfg(not(target_arch = "wasm32"))]
fn section_digests(
    bytes: &[u8],
    ranges: &[Range<usize>; SECTION_COUNT],
) -> [[u8; 32]; SECTION_COUNT] {
    if ranges[0].len() < PARALLEL_DIGEST_MIN_SECTION_LEN
        || ranges[1].len() < PARALLEL_DIGEST_MIN_SECTION_LEN
    {
        return sequential_section_digests(bytes, ranges);
    }
    std::thread::scope(|scope| {
        let index_bytes = &bytes[ranges[0].clone()];
        let worker = std::thread::Builder::new()
            .name("kfind-component-index-digest".to_owned())
            .spawn_scoped(scope, move || sha256(index_bytes));
        let Ok(worker) = worker else {
            return sequential_section_digests(bytes, ranges);
        };
        let payload = sha256(&bytes[ranges[1].clone()]);
        let strings = sha256(&bytes[ranges[2].clone()]);
        let index = worker
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
        [index, payload, strings]
    })
}

fn sequential_section_digests(
    bytes: &[u8],
    ranges: &[Range<usize>; SECTION_COUNT],
) -> [[u8; 32]; SECTION_COUNT] {
    ranges.each_ref().map(|range| sha256(&bytes[range.clone()]))
}

fn section_ranges(
    source: &str,
    input_len: usize,
    mut cursor: usize,
    lengths: [usize; SECTION_COUNT],
) -> Result<[Range<usize>; SECTION_COUNT], DataError> {
    let mut ranges = Vec::with_capacity(SECTION_COUNT);
    for length in lengths {
        let end = cursor
            .checked_add(length)
            .ok_or_else(|| resource_error(source, "section length overflow"))?;
        if end > input_len {
            return Err(resource_error(source, "truncated section"));
        }
        ranges.push(cursor..end);
        cursor = end;
    }
    if cursor != input_len {
        return Err(resource_error(source, "section lengths do not match file"));
    }
    ranges
        .try_into()
        .map_err(|_| resource_error(source, "invalid section count"))
}

fn read_u32(input: &[u8], cursor: &mut usize) -> Result<u32, &'static str> {
    Ok(u32::from_le_bytes(read_array(input, cursor)?))
}

fn read_u64(input: &[u8], cursor: &mut usize) -> Result<u64, &'static str> {
    Ok(u64::from_le_bytes(read_array(input, cursor)?))
}

fn read_array<const N: usize>(input: &[u8], cursor: &mut usize) -> Result<[u8; N], &'static str> {
    let end = cursor.checked_add(N).ok_or("header offset overflow")?;
    let bytes = input.get(*cursor..end).ok_or("truncated header field")?;
    *cursor = end;
    bytes.try_into().map_err(|_| "invalid header field")
}

fn sha256(input: &[u8]) -> [u8; 32] {
    #[cfg(target_arch = "wasm32")]
    {
        // Let the runtime switch to optimized compression code between batches.
        // A single call over a large section can stay in baseline code until it returns.
        let mut digest = Sha256::new();
        for batch in input.chunks(64 * 1024) {
            digest.update(batch);
        }
        digest.finalize().into()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Sha256::digest(input).into()
    }
}

fn build_conversion_error(error: impl ToString) -> DataError {
    build_error(&error.to_string())
}

fn build_error(message: &str) -> DataError {
    DataError::new(
        SourceLocation::new("component-resource"),
        DataErrorKind::ComponentResourceBuild(message.to_owned()),
    )
}

fn resource_error(source: &str, message: &str) -> DataError {
    DataError::new(
        SourceLocation::new(source),
        DataErrorKind::ComponentResourceCorrupt(message.to_owned()),
    )
}

#[cfg(test)]
mod tests;
