use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crossbeam_channel::{Receiver, Sender, bounded};

use super::{FileMessage, SearchRecord};

use crate::record_memory;

const QUEUED_RECORD_BYTES: usize = 4 * 1024 * 1024;

pub(super) struct FileChannels {
    slots: usize,
    used_bytes: Arc<AtomicUsize>,
}

impl FileChannels {
    pub(super) fn new(slots: usize) -> Self {
        Self {
            slots,
            used_bytes: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub(super) fn file(&self) -> (FileSender, Receiver<FileMessage>) {
        let (sender, receiver) = bounded(self.slots);
        (
            FileSender {
                sender,
                used_bytes: Arc::clone(&self.used_bytes),
            },
            receiver,
        )
    }
}

pub(super) struct FileSender {
    sender: Sender<FileMessage>,
    used_bytes: Arc<AtomicUsize>,
}

impl FileSender {
    pub(super) fn send(&self, cancelled: &AtomicBool, message: FileMessage) -> bool {
        !cancelled.load(Ordering::Acquire) && self.sender.send(message).is_ok()
    }

    pub(super) fn record(&self, cancelled: &AtomicBool, record: SearchRecord) -> bool {
        let bytes = record_memory::retained_bytes(&record);
        if let Some(credit) = QueuedBytes::reserve(&self.used_bytes, bytes) {
            return self.send(cancelled, FileMessage::Record(record, credit));
        }

        // A writer can be waiting on an earlier file even when later files
        // hold every byte of queue credit. The direct channel preserves order
        // and allows that writer to proceed without waiting for credit.
        let (sender, receiver) = bounded(0);
        self.send(cancelled, FileMessage::Direct(receiver)) && sender.send(record).is_ok()
    }
}

pub(super) struct QueuedBytes {
    used: Arc<AtomicUsize>,
    bytes: usize,
}

impl QueuedBytes {
    fn reserve(used: &Arc<AtomicUsize>, bytes: usize) -> Option<Self> {
        let mut current = used.load(Ordering::Relaxed);
        loop {
            let next = current
                .checked_add(bytes)
                .filter(|&total| total <= QUEUED_RECORD_BYTES)?;
            match used.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => {
                    return Some(Self {
                        used: Arc::clone(used),
                        bytes,
                    });
                }
                Err(observed) => current = observed,
            }
        }
    }
}

impl Drop for QueuedBytes {
    fn drop(&mut self) {
        self.used.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SearchLine, SearchLineKind};

    #[test]
    fn a_record_with_large_match_storage_waits_for_direct_delivery() {
        let channels = FileChannels::new(2);
        let cancelled = AtomicBool::new(false);
        let (worker, output) = channels.file();
        let record = SearchRecord::Line(SearchLine {
            kind: SearchLineKind::Match,
            line_number: Some(1),
            absolute_byte_offset: 0,
            source: vec![b'a'].into(),
            matches: Vec::with_capacity(
                QUEUED_RECORD_BYTES / size_of::<kfind_query::PhraseMatch>() + 1,
            ),
            query_atom_indices: Vec::new(),
            atom_fragments: Vec::new(),
            evidence: Vec::new(),
        });
        std::thread::scope(|scope| {
            scope.spawn(|| assert!(worker.record(&cancelled, record)));
            let FileMessage::Direct(receiver) = output.recv().unwrap() else {
                panic!("match storage exceeds the budget even though the source is small");
            };
            assert!(receiver.recv().is_ok());
        });
        assert_eq!(channels.used_bytes.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_full_later_queue_can_yield_directly_to_the_active_file() {
        let channels = FileChannels::new(2);
        let cancelled = AtomicBool::new(false);
        let (active, active_receiver) = channels.file();
        let (later, later_receiver) = channels.file();
        let record = |size| {
            SearchRecord::Line(SearchLine {
                kind: SearchLineKind::Match,
                line_number: Some(1),
                absolute_byte_offset: 0,
                source: vec![b'a'; size].into(),
                matches: Vec::new(),
                query_atom_indices: Vec::new(),
                atom_fragments: Vec::new(),
                evidence: Vec::new(),
            })
        };
        let source_bytes = QUEUED_RECORD_BYTES - size_of::<SearchRecord>() - size_of::<Vec<u8>>();
        assert!(later.record(&cancelled, record(source_bytes)));
        assert_eq!(
            channels.used_bytes.load(Ordering::Relaxed),
            QUEUED_RECORD_BYTES
        );

        std::thread::scope(|scope| {
            scope.spawn(|| assert!(active.record(&cancelled, record(1))));
            let FileMessage::Direct(receiver) = active_receiver.recv().unwrap() else {
                panic!("the active file must be able to send without queue credit");
            };
            assert_eq!(receiver.recv().unwrap(), record(1));
        });
        drop(later);
        drop(later_receiver);
        assert_eq!(channels.used_bytes.load(Ordering::Relaxed), 0);
    }
}
