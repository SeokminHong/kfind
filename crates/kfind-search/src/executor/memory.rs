use std::io;

pub(super) const DEFAULT_WORK_BYTES: usize = 256 * 1024 * 1024;
pub(super) const MAX_QUEUED_BYTES: usize = 4 * 1024 * 1024;

// Space for a produced batch and its converted record, the decoded input
// chunks, the source staging area, and the writer's direct read buffer.
const BASE_WORKER_BYTES: usize = 896 * 1024;
const MIN_PARSER_BYTES: usize = 128 * 1024;
// Keep at least 2.25 MiB each for canonical and recovery data when
// the run can provide this region to a compound verification worker.
const COMPOUND_WORKING_REGION: usize = 12 * 1024 * 1024;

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
        compound_candidates: bool,
    ) -> io::Result<Self> {
        let stdin_slots = usize::from(concurrent_stdin);
        let queued_bytes = if captures_records {
            MAX_QUEUED_BYTES.min(limit / 8)
        } else {
            0
        };
        let searchable_bytes = limit - queued_bytes;
        let minimum = if compound_candidates {
            // A smaller injected run still gets one useful worker and can
            // report pressure through the ordinary verification status.
            (searchable_bytes / (stdin_slots + 1)).clamp(
                BASE_WORKER_BYTES + MIN_PARSER_BYTES,
                BASE_WORKER_BYTES + COMPOUND_WORKING_REGION,
            )
        } else {
            BASE_WORKER_BYTES + MIN_PARSER_BYTES
        };
        let slots = searchable_bytes / minimum;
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
        let allocation = WorkAllocation::new(limit, 8, true, true, false).unwrap();
        assert_eq!(allocation.workers, 2);
        assert!(
            allocation.queued_bytes
                + (allocation.workers + 1)
                    * (BASE_WORKER_BYTES
                        + allocation.workspace.decoder
                        + allocation.workspace.parser)
                <= limit
        );
        assert!(WorkAllocation::new(BASE_WORKER_BYTES, 8, false, false, false).is_err());
    }

    #[test]
    fn compound_concurrency_scales_with_workspace() {
        let constrained = WorkAllocation::new(64 * 1024 * 1024, 8, false, true, true).unwrap();
        assert_eq!(constrained.workers, 4);
        assert!(constrained.workspace.parser >= COMPOUND_WORKING_REGION * 3 / 4);
        let default = WorkAllocation::new(DEFAULT_WORK_BYTES, 8, false, true, true).unwrap();
        assert_eq!(default.workers, 8);
    }
}
