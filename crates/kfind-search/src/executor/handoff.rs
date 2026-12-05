use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crossbeam_channel::{Receiver, Sender, bounded};

use super::memory::WorkAllocation;
use super::{FileMessage, SearchRecord};

use crate::record_memory;

pub(super) struct FileChannels {
    slots: usize,
    workspace: crate::input::Workspace,
    pool: Arc<QueuePool>,
}

struct QueuePool {
    limit: usize,
    used: AtomicUsize,
}

impl FileChannels {
    pub(super) fn new(slots: usize, allocation: WorkAllocation) -> Self {
        Self {
            slots,
            workspace: allocation.workspace,
            pool: Arc::new(QueuePool {
                limit: allocation.queued_bytes,
                used: AtomicUsize::new(0),
            }),
        }
    }

    pub(super) fn workspace(&self) -> crate::input::Workspace {
        self.workspace
    }

    pub(super) fn file(&self) -> (FileSender, Receiver<FileMessage>) {
        let (sender, receiver) = bounded(self.slots);
        (
            FileSender {
                sender,
                pool: Arc::clone(&self.pool),
            },
            receiver,
        )
    }
}

pub(super) struct FileSender {
    sender: Sender<FileMessage>,
    pool: Arc<QueuePool>,
}

impl FileSender {
    pub(super) fn send(&self, cancelled: &AtomicBool, message: FileMessage) -> bool {
        !cancelled.load(Ordering::Acquire) && self.sender.send(message).is_ok()
    }

    pub(super) fn record(&self, cancelled: &AtomicBool, record: SearchRecord) -> bool {
        let bytes = record_memory::retained_bytes(&record);
        if let Some(credit) = QueuedBytes::reserve(&self.pool, bytes) {
            return self.send(cancelled, FileMessage::Record(record, credit));
        }

        // A writer can be waiting on an earlier file even when later files
        // hold every byte of queue credit. The direct channel preserves order
        // and allows that writer to proceed without waiting for credit.
        let (worker_slot, released) = bounded(0);
        if !self.send(cancelled, FileMessage::Direct(record, worker_slot)) {
            return false;
        }
        // The writer releases the producer's slot after the callback, even
        // when cancellation closes a file stream before reading the record.
        let _ = released.recv();
        !cancelled.load(Ordering::Acquire)
    }
}

pub(super) struct QueuedBytes {
    pool: Arc<QueuePool>,
    bytes: usize,
}

impl QueuedBytes {
    fn reserve(pool: &Arc<QueuePool>, bytes: usize) -> Option<Self> {
        let mut current = pool.used.load(Ordering::Relaxed);
        loop {
            let next = current
                .checked_add(bytes)
                .filter(|&total| total <= pool.limit)?;
            match pool.used.compare_exchange_weak(
                current,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    return Some(Self {
                        pool: Arc::clone(pool),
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
        self.pool.used.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executor::memory::{DEFAULT_WORK_BYTES, MAX_QUEUED_BYTES};
    use crate::{SearchLine, SearchLineKind};

    #[test]
    fn a_record_with_large_match_storage_waits_for_direct_delivery() {
        let allocation = WorkAllocation::new(DEFAULT_WORK_BYTES, 2, false, true, false).unwrap();
        let channels = FileChannels::new(2, allocation);
        let cancelled = AtomicBool::new(false);
        let (worker, output) = channels.file();
        let record = SearchRecord::Line(SearchLine {
            kind: SearchLineKind::Match,
            line_number: Some(1),
            absolute_byte_offset: 0,
            source: vec![b'a'].into(),
            matches: Vec::with_capacity(
                MAX_QUEUED_BYTES / size_of::<kfind_query::PhraseMatch>() + 1,
            ),
            query_atom_indices: Vec::new(),
            atom_fragments: Vec::new(),
            evidence: Vec::new(),
        });
        std::thread::scope(|scope| {
            scope.spawn(|| assert!(worker.record(&cancelled, record)));
            let FileMessage::Direct(record, slot) = output.recv().unwrap() else {
                panic!("match storage exceeds the budget even though the source is small");
            };
            assert!(record_memory::retained_bytes(&record) > MAX_QUEUED_BYTES);
            drop(record);
            drop(slot);
        });
        assert_eq!(channels.pool.used.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn cancelled_direct_consumer_releases_the_worker_slot() {
        let allocation = WorkAllocation::new(DEFAULT_WORK_BYTES, 1, false, false, false).unwrap();
        let channels = FileChannels::new(1, allocation);
        let cancelled = AtomicBool::new(false);
        let (worker, output) = channels.file();
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| worker.record(&cancelled, SearchRecord::ContextBreak));
            let message = output.recv().unwrap();
            assert!(matches!(message, FileMessage::Direct(_, _)));
            cancelled.store(true, Ordering::Release);
            drop(message);
            assert!(!waiting.join().unwrap());
        });
    }

    #[test]
    fn a_full_later_queue_can_yield_directly_to_the_active_file() {
        let allocation = WorkAllocation::new(2 * 1024 * 1024, 2, false, true, false).unwrap();
        let channels = FileChannels::new(2, allocation);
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
        let source_bytes =
            allocation.queued_bytes - size_of::<SearchRecord>() - size_of::<Vec<u8>>();
        assert!(later.record(&cancelled, record(source_bytes)));
        assert_eq!(
            channels.pool.used.load(Ordering::Relaxed),
            allocation.queued_bytes
        );

        std::thread::scope(|scope| {
            let (finished, done) = bounded(1);
            scope.spawn(move || {
                assert!(active.record(&cancelled, record(1)));
                finished.send(()).unwrap();
            });
            let FileMessage::Direct(direct, slot) = active_receiver.recv().unwrap() else {
                panic!("the active file must be able to send without queue credit");
            };
            assert_eq!(direct, record(1));
            assert_eq!(done.try_recv(), Err(crossbeam_channel::TryRecvError::Empty));
            drop(direct);
            drop(slot);
            done.recv().unwrap();
        });
        drop(later);
        drop(later_receiver);
        assert_eq!(channels.pool.used.load(Ordering::Relaxed), 0);
    }
}
