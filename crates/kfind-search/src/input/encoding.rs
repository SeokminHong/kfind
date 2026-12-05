use std::cell::Cell;
use std::io::{self, Read};

use encoding_rs::{Decoder, DecoderResult, EUC_KR, Encoding, UTF_8, UTF_16BE, UTF_16LE};

use super::InputEncoding;

const INPUT_BYTES: usize = 8 * 1024;

/// Incremental Unicode input shared by regional and grep-based searches.
pub(super) struct DecodedReader<'a, R> {
    source: R,
    requested: InputEncoding,
    selected: &'a Cell<Option<&'static str>>,
    decoder: Option<Decoder>,
    input: [u8; INPUT_BYTES],
    start: usize,
    end: usize,
    output: [u8; INPUT_BYTES * 3],
    output_start: usize,
    output_end: usize,
    initial: bool,
    eof: bool,
    finished: bool,
}

impl<'a, R: Read> DecodedReader<'a, R> {
    pub(super) fn new(
        source: R,
        requested: InputEncoding,
        selected: &'a Cell<Option<&'static str>>,
    ) -> Self {
        Self {
            source,
            requested,
            selected,
            decoder: None,
            input: [0; INPUT_BYTES],
            start: 0,
            end: 0,
            output: [0; INPUT_BYTES * 3],
            output_start: 0,
            output_end: 0,
            initial: true,
            eof: false,
            finished: false,
        }
    }

    fn fill(&mut self, minimum: usize) -> io::Result<()> {
        if self.start > 0 {
            self.input.copy_within(self.start..self.end, 0);
            self.end -= self.start;
            self.start = 0;
        }
        while self.end < minimum && !self.eof {
            match self.source.read(&mut self.input[self.end..]) {
                Ok(0) => self.eof = true,
                Ok(read) => self.end += read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn select(&mut self, encoding: &'static Encoding) {
        self.selected.set(Some(if encoding == EUC_KR {
            "cp949"
        } else if encoding == UTF_16LE {
            "utf-16le"
        } else if encoding == UTF_16BE {
            "utf-16be"
        } else {
            "utf-8"
        }));
        self.decoder = Some(encoding.new_decoder_without_bom_handling());
    }

    fn initialize(&mut self) -> io::Result<()> {
        self.fill(1)?;
        if matches!(self.input.first(), Some(0xef | 0xff | 0xfe)) && self.end > 0 {
            self.fill(3)?;
        }
        let bom = Encoding::for_bom(&self.input[..self.end]);
        let explicit = match self.requested {
            InputEncoding::Auto => None,
            InputEncoding::Utf8 => Some(UTF_8),
            InputEncoding::Utf16Le => Some(UTF_16LE),
            InputEncoding::Utf16Be => Some(UTF_16BE),
            InputEncoding::EucKr => Some(EUC_KR),
        };
        if let Some((encoding, length)) = bom {
            if explicit.is_some_and(|explicit| explicit != encoding) {
                return Err(invalid("BOM conflicts with the requested encoding"));
            }
            self.start = length;
            self.select(encoding);
        } else if let Some(encoding) = explicit {
            self.select(encoding);
        }
        self.initial = false;
        Ok(())
    }

    fn detect(&mut self) -> io::Result<()> {
        let lead = self.input[self.start];
        let scalar_bytes = match lead {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => 2,
        };
        self.fill(scalar_bytes)?;
        let probe = &self.input[..self.end.min(scalar_bytes)];
        if std::str::from_utf8(probe).is_ok() {
            self.select(UTF_8);
            return Ok(());
        }
        if self.end >= 2
            && EUC_KR
                .decode_without_bom_handling_and_without_replacement(&self.input[..2])
                .is_some_and(|text| {
                    text.chars()
                        .any(|ch| ('\u{ac00}'..='\u{d7a3}').contains(&ch))
                })
        {
            self.select(EUC_KR);
            return Ok(());
        }
        Err(invalid(
            "cannot identify UTF-8 or Korean legacy text; specify --encoding",
        ))
    }

    fn produce(&mut self) -> io::Result<()> {
        loop {
            self.fill(1)?;
            if self.decoder.is_none() {
                let ascii = self.input[self.start..self.end]
                    .iter()
                    .position(|byte| !byte.is_ascii())
                    .unwrap_or(self.end - self.start);
                if ascii > 0 {
                    self.output[..ascii]
                        .copy_from_slice(&self.input[self.start..self.start + ascii]);
                    self.start += ascii;
                    self.output_end = ascii;
                    return Ok(());
                }
                if self.eof && self.start == self.end {
                    self.finished = true;
                    return Ok(());
                }
                self.detect()?;
            }
            let decoder = self.decoder.as_mut().expect("selected input encoding");
            let (status, read, written) = decoder.decode_to_utf8_without_replacement(
                &self.input[self.start..self.end],
                &mut self.output,
                self.eof,
            );
            self.start += read;
            self.output_end = written;
            match status {
                DecoderResult::Malformed(..) => {
                    return Err(invalid(&format!(
                        "malformed {} input",
                        decoder.encoding().name()
                    )));
                }
                DecoderResult::InputEmpty if self.eof => self.finished = true,
                _ => {}
            }
            if written > 0 || self.finished {
                return Ok(());
            }
        }
    }
}

impl<R: Read> Read for DecodedReader<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        if self.initial {
            self.initialize()?;
        }
        if self.output_start == self.output_end {
            if self.finished {
                return Ok(0);
            }
            self.output_start = 0;
            self.output_end = 0;
            self.produce()?;
        }
        let length = buffer.len().min(self.output_end - self.output_start);
        buffer[..length]
            .copy_from_slice(&self.output[self.output_start..self.output_start + length]);
        self.output_start += length;
        Ok(length)
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("invalid input encoding: {message}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Chunked<'a> {
        bytes: &'a [u8],
        limit: usize,
    }

    impl Read for Chunked<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let length = buffer.len().min(self.limit);
            self.bytes.read(&mut buffer[..length])
        }
    }

    fn decoded(bytes: &[u8], encoding: InputEncoding, chunk: usize) -> io::Result<String> {
        let mut text = String::new();
        let selected = Cell::new(None);
        DecodedReader::new(
            Chunked {
                bytes,
                limit: chunk,
            },
            encoding,
            &selected,
        )
        .read_to_string(&mut text)?;
        Ok(text)
    }

    #[test]
    fn unicode_and_extended_korean_survive_every_small_read_boundary() {
        let text = "뷁 똠 길을 걸었다.\r\n사용자가 검증했다.\n";
        let legacy = EUC_KR.encode(text);
        assert!(!legacy.2);
        let le: Vec<_> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let be: Vec<_> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for (encoding, bytes, bom) in [
            (InputEncoding::Utf8, text.as_bytes(), &b"\xef\xbb\xbf"[..]),
            (InputEncoding::Utf16Le, le.as_slice(), &b"\xff\xfe"[..]),
            (InputEncoding::Utf16Be, be.as_slice(), &b"\xfe\xff"[..]),
            (InputEncoding::EucKr, legacy.0.as_ref(), &b""[..]),
        ] {
            for chunk in 1..=9 {
                assert_eq!(decoded(bytes, encoding, chunk).unwrap(), text);
                let marked = [bom, bytes].concat();
                assert_eq!(decoded(&marked, encoding, chunk).unwrap(), text);
                assert_eq!(decoded(&marked, InputEncoding::Auto, chunk).unwrap(), text);
            }
        }
    }

    #[test]
    fn ascii_does_not_commit_the_encoding_before_later_korean() {
        let text = format!("{}뷁 똠\r\n", "a".repeat(128 * 1024 + 7));
        let encoded = EUC_KR.encode(&text);
        for chunk in [1, 137, INPUT_BYTES, 65_536] {
            assert_eq!(
                decoded(&encoded.0, InputEncoding::Auto, chunk).unwrap(),
                text
            );
        }
        assert_eq!(
            decoded(b"plain ASCII", InputEncoding::Auto, 1).unwrap(),
            "plain ASCII"
        );
    }

    #[test]
    fn ambiguous_unicode_prefers_utf8_and_selected_encodings_are_strict() {
        let ambiguous = "¡".as_bytes();
        assert!(
            EUC_KR
                .decode_without_bom_handling_and_without_replacement(ambiguous)
                .is_some()
        );
        assert_eq!(decoded(ambiguous, InputEncoding::Auto, 1).unwrap(), "¡");
        for (encoding, input) in [
            (InputEncoding::Auto, &b"\xff broken"[..]),
            (InputEncoding::Utf8, &b"valid \xff invalid"[..]),
            (InputEncoding::Utf8, &b"\xea\xb0"[..]),
            (InputEncoding::EucKr, &b"\xb0"[..]),
            (InputEncoding::Utf16Le, &b"a"[..]),
            (InputEncoding::Utf8, &b"\xff\xfe\x00\xac"[..]),
        ] {
            assert_eq!(
                decoded(input, encoding, 1).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
        let mixed = ["가".as_bytes(), &b" \xff"[..]].concat();
        assert!(decoded(&mixed, InputEncoding::Auto, 1).is_err());
    }

    #[test]
    fn an_ascii_match_can_stop_before_an_unread_legacy_suffix() {
        let mut source = io::Cursor::new([vec![b'a'; INPUT_BYTES * 2], vec![0x94, 0xee]].concat());
        let selected = Cell::new(None);
        let mut decoder = DecodedReader::new(&mut source, InputEncoding::Auto, &selected);
        let mut byte = [0];
        decoder.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [b'a']);
        assert_eq!(source.position(), INPUT_BYTES as u64);
    }
}
