use std::fmt::{self, Display, Formatter};

use sha2::{Digest, Sha256};

use crate::binary::read_varint;
use crate::{DataFinePos, parse_sha256};

const MAGIC: &[u8] = b"KFPF1\0";
const SOURCE_SHA256: &str = "a8ab7d044d4f6341e0f217db63f38f4d18beed3e1f153130f6cb4e9494fea1d6";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FrameSourcePos {
    Verb,
    Adjective,
    AuxiliaryVerb,
    AuxiliaryAdjective,
}

impl FrameSourcePos {
    #[must_use]
    pub const fn fine_pos(self) -> DataFinePos {
        match self {
            Self::Verb => DataFinePos::Vv,
            Self::Adjective => DataFinePos::Va,
            Self::AuxiliaryVerb | Self::AuxiliaryAdjective => DataFinePos::Vx,
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum FrameMarker {
    Particle(Box<str>),
    ClauseEnding(Box<str>),
}

#[derive(Debug, Eq, PartialEq)]
pub struct FrameSlot {
    pub number: u32,
    pub optional: bool,
    pub markers: Vec<FrameMarker>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct FramePattern {
    pub original: Box<str>,
    pub slots: Vec<FrameSlot>,
    pub unresolved: Vec<Box<str>>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct FrameSense {
    pub lemma: Box<str>,
    pub source_pos: FrameSourcePos,
    pub entry_id: Box<str>,
    pub sense_id: Box<str>,
    pub status: Box<str>,
    pub patterns: Vec<FramePattern>,
    pub syntactic_annotations: Vec<Box<str>>,
    pub usage_notes: Vec<Box<str>>,
}

impl FrameSense {
    fn sort_key(&self) -> (&str, FrameSourcePos, &str, &str) {
        (&self.lemma, self.source_pos, &self.entry_id, &self.sense_id)
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum PredicateFrameError {
    Schema,
    Source,
    PayloadDigest,
    Records,
}

impl Display for PredicateFrameError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Schema => "용언 문형 파일의 헤더 또는 형식 버전이 올바르지 않습니다",
            Self::Source => "용언 문형 파일의 한국어기초사전 SHA-256이 일치하지 않습니다",
            Self::PayloadDigest => "용언 문형 파일 본문의 SHA-256이 일치하지 않습니다",
            Self::Records => "용언 문형 파일의 레코드가 올바르지 않습니다",
        })
    }
}

impl std::error::Error for PredicateFrameError {}

/// An optional, independently loaded KRDict resource licensed CC-BY-SA-2.0-KR.
#[derive(Debug)]
pub struct PredicateFrames {
    senses: Vec<FrameSense>,
}

impl PredicateFrames {
    pub const SOURCE: &str = "krdict";
    pub const LICENSE: &str = "CC-BY-SA-2.0-KR";

    pub fn decode(bytes: &[u8]) -> Result<Self, PredicateFrameError> {
        use PredicateFrameError as Error;
        let header = bytes.strip_prefix(MAGIC).ok_or(Error::Schema)?;
        let (source, rest) = header.split_at_checked(32).ok_or(Error::Schema)?;
        let (digest, payload) = rest.split_at_checked(32).ok_or(Error::Schema)?;
        if source != parse_sha256(SOURCE_SHA256).expect("fixed KRDict source SHA-256") {
            return Err(Error::Source);
        }
        if digest != Sha256::digest(payload).as_slice() {
            return Err(Error::PayloadDigest);
        }
        let mut senses = Vec::<FrameSense>::new();
        let mut reader = Reader { payload, cursor: 0 };
        while reader.cursor != payload.len() {
            let sense = reader.sense().ok_or(Error::Records)?;
            if senses
                .last()
                .is_some_and(|previous| previous.sort_key() >= sense.sort_key())
            {
                return Err(Error::Records);
            }
            senses.push(sense);
        }
        Ok(Self { senses })
    }

    #[must_use]
    pub fn lookup(&self, lemma: &str, pos: DataFinePos) -> &[FrameSense] {
        let query = (lemma, pos);
        let start = self
            .senses
            .partition_point(|sense| (sense.lemma.as_ref(), sense.source_pos.fine_pos()) < query);
        let matches = &self.senses[start..];
        let end = matches
            .partition_point(|sense| (sense.lemma.as_ref(), sense.source_pos.fine_pos()) == query);
        &matches[..end]
    }

    #[must_use]
    pub fn senses(&self) -> &[FrameSense] {
        &self.senses
    }
}

struct Reader<'a> {
    payload: &'a [u8],
    cursor: usize,
}

impl Reader<'_> {
    fn take(&mut self, count: usize) -> Option<&[u8]> {
        let end = self.cursor.checked_add(count)?;
        let data = self.payload.get(self.cursor..end)?;
        self.cursor = end;
        Some(data)
    }

    fn number(&mut self) -> Option<u32> {
        read_varint(self.payload, &mut self.cursor).ok()
    }

    fn string(&mut self) -> Option<Box<str>> {
        let count = usize::try_from(self.number()?).ok()?;
        Some(std::str::from_utf8(self.take(count)?).ok()?.into())
    }

    fn list<T>(&mut self, mut read: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.number()?;
        let mut items = Vec::new();
        for _ in 0..count {
            items.push(read(self)?);
        }
        Some(items)
    }

    fn slot(&mut self) -> Option<FrameSlot> {
        let number = self.number()?;
        let optional = match self.take(1)?[0] {
            0 => false,
            1 => true,
            _ => return None,
        };
        let markers = self.list(|reader| {
            let marker = reader.string()?;
            if marker.starts_with('-') {
                Some(FrameMarker::ClauseEnding(marker))
            } else if !marker.is_empty() {
                Some(FrameMarker::Particle(marker))
            } else {
                None
            }
        })?;
        (number > 0 && !markers.is_empty()).then_some(FrameSlot {
            number,
            optional,
            markers,
        })
    }

    fn pattern(&mut self) -> Option<FramePattern> {
        Some(FramePattern {
            original: self.string()?,
            slots: self.list(Self::slot)?,
            unresolved: self.list(Self::string)?,
        })
    }

    fn sense(&mut self) -> Option<FrameSense> {
        let lemma = self.string()?;
        if !lemma.ends_with('다') || !unicode_normalization::is_nfc(&lemma) {
            return None;
        }
        let source_pos = match self.take(1)?[0] {
            0 => FrameSourcePos::Verb,
            1 => FrameSourcePos::Adjective,
            2 => FrameSourcePos::AuxiliaryVerb,
            3 => FrameSourcePos::AuxiliaryAdjective,
            _ => return None,
        };
        let entry_id = self.string()?;
        let sense_id = self.string()?;
        if entry_id.is_empty() || sense_id.is_empty() {
            return None;
        }
        Some(FrameSense {
            lemma,
            source_pos,
            entry_id,
            sense_id,
            status: self.string()?,
            patterns: self.list(Self::pattern)?,
            syntactic_annotations: self.list(Self::string)?,
            usage_notes: self.list(Self::string)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_number(bytes: &mut Vec<u8>, value: u32) {
        // The fixture uses counts that each fit in one encoded byte.
        let value = u8::try_from(value).unwrap();
        assert!(value < 0x80);
        bytes.push(value);
    }

    fn encode_string(bytes: &mut Vec<u8>, value: &str) {
        encode_number(bytes, u32::try_from(value.len()).unwrap());
        bytes.extend(value.as_bytes());
    }

    fn resource() -> Vec<u8> {
        let mut payload = Vec::new();
        for (pos, entry) in [(0, "1"), (2, "2"), (3, "3")] {
            encode_string(&mut payload, "있다");
            payload.push(pos);
            for value in [entry, "1", ""] {
                encode_string(&mut payload, value);
            }
            encode_number(&mut payload, 1);
            encode_string(&mut payload, "(1이) 2-고 있다");
            encode_number(&mut payload, 2);
            for (slot, optional, marker) in [(1, 1, "이"), (2, 0, "-고")] {
                encode_number(&mut payload, slot);
                payload.push(optional);
                encode_number(&mut payload, 1);
                encode_string(&mut payload, marker);
            }
            for _ in 0..3 {
                encode_number(&mut payload, 0);
            }
        }
        let mut bytes = MAGIC.to_vec();
        bytes.extend(parse_sha256(SOURCE_SHA256).unwrap());
        bytes.extend(Sha256::digest(&payload));
        bytes.extend(payload);
        bytes
    }

    #[test]
    fn looks_up_every_sense_in_the_requested_pos() {
        let frames = PredicateFrames::decode(&resource()).unwrap();
        let auxiliary = frames.lookup("있다", DataFinePos::Vx);
        assert_eq!(auxiliary.len(), 2);
        assert_eq!(auxiliary[0].source_pos, FrameSourcePos::AuxiliaryVerb);
        assert_eq!(auxiliary[1].source_pos, FrameSourcePos::AuxiliaryAdjective);
        assert_eq!(auxiliary[0].patterns[0].slots[0].number, 1);
        assert!(auxiliary[0].patterns[0].slots[0].optional);
        assert_eq!(
            auxiliary[0].patterns[0].slots[1].markers,
            [FrameMarker::ClauseEnding("-고".into())]
        );
        assert_eq!(frames.lookup("있다", DataFinePos::Vv).len(), 1);
        assert!(frames.lookup("있다", DataFinePos::Va).is_empty());
    }

    #[test]
    fn rejects_the_wrong_snapshot_and_an_incomplete_payload() {
        let mut wrong_source = resource();
        wrong_source[MAGIC.len()] ^= 1;
        assert_eq!(
            PredicateFrames::decode(&wrong_source).unwrap_err(),
            PredicateFrameError::Source
        );
        let mut incomplete = resource();
        incomplete.pop();
        assert_eq!(
            PredicateFrames::decode(&incomplete).unwrap_err(),
            PredicateFrameError::PayloadDigest
        );
        let digest_start = MAGIC.len() + 32;
        let payload_start = digest_start + 32;
        let digest = Sha256::digest(&incomplete[payload_start..]);
        incomplete[digest_start..payload_start].copy_from_slice(&digest);
        assert_eq!(
            PredicateFrames::decode(&incomplete).unwrap_err(),
            PredicateFrameError::Records
        );
    }
}
