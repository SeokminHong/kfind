use std::io;

pub(super) const DEFAULT_WORK_BYTES: usize = 64 * 1024 * 1024;
pub(super) const MAX_QUEUED_BYTES: usize = 4 * 1024 * 1024;

// Space for a produced batch and its converted record, the decoded input
// chunks, the source staging area, and the writer's direct read buffer.
const BASE_WORKER_BYTES: usize = 896 * 1024;
const MIN_PARSER_BYTES: usize = 128 * 1024;

#[derive(Clone, Copy)]
pub(super) struct WorkAllocation {
    pub(super) workers: usize,
    pub(super) queued_bytes: usize,
    pub(super) workspace: crate::input::Workspace,
}

impl WorkAllocation {
    pub(super) fn new(
        limit: usize,
        requested_workers: usize,
        concurrent_stdin: bool,
        captures_records: bool,
    ) -> io::Result<Self> {
        let stdin_slots = usize::from(concurrent_stdin);
        let queued_bytes = if captures_records {
            MAX_QUEUED_BYTES.min(limit / 8)
        } else {
            0
        };
        let searchable_bytes = limit - queued_bytes;
        let slots = searchable_bytes / (BASE_WORKER_BYTES + MIN_PARSER_BYTES);
        let workers = requested_workers.min(slots.saturating_sub(stdin_slots));
        if workers == 0 {
            return Err(io::Error::other(
                "search workspace cannot hold the input and output buffers",
            ));
        }
        Ok(Self {
            workers,
            queued_bytes,
            workspace: crate::input::Workspace::partition(
                searchable_bytes / (workers + stdin_slots) - BASE_WORKER_BYTES,
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorted_input_and_queue_share_the_worker_reservation() {
        let limit = 4 * 1024 * 1024;
        let allocation = WorkAllocation::new(limit, 8, true, true).unwrap();
        assert_eq!(allocation.workers, 2);
        assert!(
            allocation.queued_bytes
                + (allocation.workers + 1)
                    * (BASE_WORKER_BYTES
                        + allocation.workspace.decoder
                        + allocation.workspace.parser)
                <= limit
        );
        assert!(WorkAllocation::new(BASE_WORKER_BYTES, 8, false, false).is_err());
    }
}
