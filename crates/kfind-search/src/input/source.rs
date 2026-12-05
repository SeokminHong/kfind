use std::borrow::Cow;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard};

pub(super) const SOURCE_CHUNK_BYTES: usize = 64 * 1024;
// One decoded chunk can arrive while the previous chunk still has an open suffix.
const STAGING_LIMIT: usize = 2 * SOURCE_CHUNK_BYTES;

/// Decoded source bytes for one output record.
#[derive(Clone, Debug)]
pub struct RecordSource(Storage, Option<&'static str>);

#[derive(Clone, Debug)]
enum Storage {
    Memory(Arc<Vec<u8>>),
    Temporary {
        file: Arc<Mutex<File>>,
        start: u64,
        len: usize,
    },
}

#[cfg(test)]
impl PartialEq for RecordSource {
    fn eq(&self, other: &Self) -> bool {
        self.read(0..self.len()).unwrap() == other.read(0..other.len()).unwrap()
    }
}

#[cfg(test)]
impl Eq for RecordSource {}

impl From<Vec<u8>> for RecordSource {
    fn from(bytes: Vec<u8>) -> Self {
        Self(Storage::Memory(Arc::new(bytes)), None)
    }
}

#[derive(Default)]
pub(super) struct SourceStore {
    file: Option<Arc<Mutex<File>>>,
    inline: Vec<u8>,
    file_start: usize,
    start: usize,
    end: usize,
    input_encoding: Option<&'static str>,
}

impl SourceStore {
    pub(in crate::input) fn set_encoding(&mut self, encoding: Option<&'static str>) {
        self.input_encoding = Some(encoding.unwrap_or("undetermined-ascii"));
    }

    #[cfg(test)]
    pub(super) fn capture(&mut self, bytes: &[u8]) -> io::Result<RecordSource> {
        if bytes.len() <= SOURCE_CHUNK_BYTES {
            return Ok(RecordSource::from(bytes.to_vec()).with_encoding(self.input_encoding));
        }
        let start = self.end;
        self.append_file(bytes)?;
        let record = self.range(start..self.end);
        self.start = self.end;
        Ok(record)
    }

    pub(super) fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        let required = self.inline.len().saturating_add(bytes.len());
        if self.file.is_none() && required <= STAGING_LIMIT {
            if required > self.inline.capacity() {
                let next = required.max(self.inline.capacity() * 2).min(STAGING_LIMIT);
                self.inline.reserve_exact(next - self.inline.len());
            }
            self.inline.extend_from_slice(bytes);
            self.end += bytes.len();
            Ok(())
        } else {
            self.append_file(bytes)
        }
    }

    fn append_file(&mut self, bytes: &[u8]) -> io::Result<()> {
        if let Some(file) = &self.file {
            let mut file = lock(file)?;
            file.seek(SeekFrom::Start((self.end - self.file_start) as u64))?;
            file.write_all(bytes)?;
        } else {
            let mut file = tempfile::tempfile()?;
            file.write_all(&self.inline)?;
            file.write_all(bytes)?;
            self.file_start = self.start;
            self.file = Some(Arc::new(Mutex::new(file)));
            self.inline = Vec::new();
        }
        self.end += bytes.len();
        Ok(())
    }

    pub(super) fn range(&self, range: Range<usize>) -> RecordSource {
        assert!(range.start >= self.start && range.end <= self.end);
        if let Some(file) = &self.file {
            RecordSource(
                Storage::Temporary {
                    file: Arc::clone(file),
                    start: (range.start - self.file_start) as u64,
                    len: range.len(),
                },
                self.input_encoding,
            )
        } else {
            RecordSource::from(
                self.inline[range.start - self.start..range.end - self.start].to_vec(),
            )
            .with_encoding(self.input_encoding)
        }
    }

    pub(super) fn line_endings(
        &self,
        range: Range<usize>,
        mut next: impl FnMut(usize) -> bool,
    ) -> io::Result<bool> {
        assert!(range.start >= self.start && range.end <= self.end);
        let mut position = range.start;
        if let Some(file) = &self.file {
            let mut buffer = [0; SOURCE_CHUNK_BYTES];
            while position < range.end {
                let count = (range.end - position).min(buffer.len());
                read_at(
                    file,
                    (position - self.file_start) as u64,
                    &mut buffer[..count],
                )?;
                for offset in memchr::memchr_iter(b'\n', &buffer[..count]) {
                    if !next(position + offset + 1) {
                        return Ok(false);
                    }
                }
                position += count;
            }
        } else {
            for offset in memchr::memchr_iter(
                b'\n',
                &self.inline[range.start - self.start..range.end - self.start],
            ) {
                if !next(position + offset + 1) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    pub(super) fn release_before(&mut self, position: usize) -> io::Result<()> {
        assert!((self.start..=self.end).contains(&position));
        if let Some(file) = &self.file {
            let remaining = self.end - position;
            if remaining < SOURCE_CHUNK_BYTES && position - self.file_start >= STAGING_LIMIT {
                self.inline.resize(remaining, 0);
                if remaining != 0 {
                    read_at(file, (position - self.file_start) as u64, &mut self.inline)?;
                }
                self.file = None;
            }
        } else {
            self.inline.drain(..position - self.start);
        }
        self.start = position;
        Ok(())
    }
}

/// Shared backing file for independently readable record ranges.
#[derive(Clone, Debug)]
pub struct RecordFile(Arc<Mutex<File>>);

impl From<File> for RecordFile {
    fn from(file: File) -> Self {
        Self(Arc::new(Mutex::new(file)))
    }
}

impl RecordFile {
    /// References a range already written to this file.
    #[must_use]
    pub fn range(&self, start: u64, len: usize) -> RecordSource {
        RecordSource(
            Storage::Temporary {
                file: Arc::clone(&self.0),
                start,
                len,
            },
            None,
        )
    }
}

impl RecordSource {
    /// Encoding selected while the source record was decoded.
    #[must_use]
    pub fn input_encoding(&self) -> Option<&'static str> {
        self.1
    }

    fn with_encoding(mut self, encoding: Option<&'static str>) -> Self {
        self.1 = encoding;
        self
    }

    #[must_use]
    pub fn len(&self) -> usize {
        match &self.0 {
            Storage::Memory(bytes) => bytes.len(),
            Storage::Temporary { len, .. } => *len,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        match &self.0 {
            Storage::Memory(bytes) => bytes.capacity() + size_of::<Vec<u8>>(),
            Storage::Temporary { .. } => size_of::<Mutex<File>>(),
        }
    }

    pub fn read(&self, range: Range<usize>) -> io::Result<Cow<'_, [u8]>> {
        self.check(&range)?;
        match &self.0 {
            Storage::Memory(bytes) => Ok(Cow::Borrowed(&bytes[range])),
            Storage::Temporary { file, start, .. } => {
                let mut bytes = vec![0; range.len()];
                read_at(file, *start + range.start as u64, &mut bytes)?;
                Ok(Cow::Owned(bytes))
            }
        }
    }

    pub(super) fn read_into(&self, at: usize, buffer: &mut [u8]) -> io::Result<()> {
        let range = at..at + buffer.len();
        self.check(&range)?;
        match &self.0 {
            Storage::Memory(bytes) => {
                buffer.copy_from_slice(&bytes[range]);
                Ok(())
            }
            Storage::Temporary { file, start, .. } => read_at(file, *start + at as u64, buffer),
        }
    }

    pub fn visit(
        &self,
        range: Range<usize>,
        mut visit: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.check(&range)?;
        match &self.0 {
            Storage::Memory(bytes) => visit(&bytes[range]),
            Storage::Temporary { file, start, .. } => {
                let mut buffer = [0; SOURCE_CHUNK_BYTES];
                let mut position = range.start;
                while position < range.end {
                    let count = (range.end - position).min(buffer.len());
                    read_at(file, *start + position as u64, &mut buffer[..count])?;
                    visit(&buffer[..count])?;
                    position += count;
                }
                Ok(())
            }
        }
    }

    fn check(&self, range: &Range<usize>) -> io::Result<()> {
        if range.start > range.end || range.end > self.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid source range",
            ));
        }
        Ok(())
    }
}

fn lock(file: &Mutex<File>) -> io::Result<MutexGuard<'_, File>> {
    file.lock()
        .map_err(|_| io::Error::other("source storage lock is poisoned"))
}

fn read_at(file: &Mutex<File>, start: u64, buffer: &mut [u8]) -> io::Result<()> {
    let mut file = lock(file)?;
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoded_ranges_survive_spill_and_release_while_the_reader_advances() {
        let mut store = SourceStore::default();
        let prefix = vec![b'a'; STAGING_LIMIT];
        store.append(&prefix).unwrap();
        let inline = store.range(STAGING_LIMIT - 1..STAGING_LIMIT);
        store.append(b"bc").unwrap();
        let spilled = store.range(STAGING_LIMIT - 1..STAGING_LIMIT + 1);
        store.release_before(STAGING_LIMIT + 1).unwrap();
        store.append(b"d").unwrap();

        assert_eq!(inline.read(0..1).unwrap(), &b"a"[..]);
        assert_eq!(spilled.read(0..2).unwrap(), &b"ab"[..]);
        assert_eq!(
            store
                .range(STAGING_LIMIT + 1..STAGING_LIMIT + 3)
                .read(0..2)
                .unwrap(),
            &b"cd"[..]
        );
        assert!(store.file.is_none());
    }
}
