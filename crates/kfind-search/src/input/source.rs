use std::borrow::Cow;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard};

const INLINE_LIMIT: usize = 64 * 1024;

/// Decoded source bytes for one output record.
#[derive(Clone, Debug)]
pub struct RecordSource(Storage);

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
        Self(Storage::Memory(Arc::new(bytes)))
    }
}

#[derive(Default)]
pub(super) struct SourceStore {
    file: Option<Arc<Mutex<File>>>,
    end: u64,
}

impl SourceStore {
    pub(super) fn capture(&mut self, bytes: &[u8]) -> io::Result<RecordSource> {
        if bytes.len() <= INLINE_LIMIT {
            return Ok(bytes.to_vec().into());
        }
        if self.file.is_none() {
            self.file = Some(Arc::new(Mutex::new(tempfile::tempfile()?)));
        }
        let file = self.file.as_ref().expect("initialized source store");
        let start = self.end;
        {
            let mut file = lock(file)?;
            file.seek(SeekFrom::Start(start))?;
            file.write_all(bytes)?;
        }
        self.end += bytes.len() as u64;
        Ok(RecordSource(Storage::Temporary {
            file: Arc::clone(file),
            start,
            len: bytes.len(),
        }))
    }
}

impl RecordSource {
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

    pub fn visit(
        &self,
        range: Range<usize>,
        mut visit: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.check(&range)?;
        match &self.0 {
            Storage::Memory(bytes) => visit(&bytes[range]),
            Storage::Temporary { file, start, .. } => {
                let mut buffer = [0; INLINE_LIMIT];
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
