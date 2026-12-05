const BLOCK_LINES: usize = 256;

#[derive(Default)]
pub(super) struct LineCheckpoints {
    blocks: Vec<usize>,
    count: usize,
}

impl LineCheckpoints {
    pub(super) fn push(&mut self, offset: usize) {
        if self.count.is_multiple_of(BLOCK_LINES) {
            self.blocks.push(offset);
        }
        self.count += 1;
    }
}

pub(super) struct LineOffsets<'a> {
    source: &'a [u8],
    checkpoints: LineCheckpoints,
    block_index: Option<usize>,
    block_offsets: Vec<usize>,
    gap: Option<(usize, usize)>,
}

impl<'a> LineOffsets<'a> {
    pub(super) fn new(source: &'a [u8], checkpoints: LineCheckpoints) -> Self {
        Self {
            source,
            checkpoints,
            block_index: None,
            block_offsets: Vec::new(),
            gap: None,
        }
    }

    pub(super) fn around_gap(source: &'a [u8], packed_cut: usize, omitted: usize) -> Self {
        let mut checkpoints = LineCheckpoints::default();
        let mut offset = 0;
        for line in source.split_inclusive(|&byte| byte == b'\n') {
            checkpoints.push(offset);
            offset += line.len();
        }
        Self {
            gap: Some((packed_cut, omitted)),
            ..Self::new(source, checkpoints)
        }
    }

    pub(super) fn len(&self) -> usize {
        self.checkpoints.count
    }

    pub(super) fn line_at(&mut self, offset: usize) -> usize {
        let offset = self.gap.map_or(offset, |(cut, omitted)| {
            if offset < cut {
                offset
            } else {
                offset.saturating_sub(omitted).max(cut)
            }
        });
        let block = self
            .checkpoints
            .blocks
            .partition_point(|&start| start <= offset)
            - 1;
        let offsets = self.offsets_in(block);
        block * BLOCK_LINES + offsets.partition_point(|&start| start <= offset) - 1
    }

    pub(super) fn offset(&mut self, line: usize) -> usize {
        let offset = if line == self.len() {
            self.source.len()
        } else if line.is_multiple_of(BLOCK_LINES) {
            self.checkpoints.blocks[line / BLOCK_LINES]
        } else {
            self.offsets_in(line / BLOCK_LINES)[line % BLOCK_LINES]
        };
        self.gap.map_or(offset, |(cut, omitted)| {
            if offset < cut {
                offset
            } else {
                offset + omitted
            }
        })
    }

    fn offsets_in(&mut self, block: usize) -> &[usize] {
        if self.block_index != Some(block) {
            let start = self.checkpoints.blocks[block];
            let end = self
                .checkpoints
                .blocks
                .get(block + 1)
                .copied()
                .unwrap_or(self.source.len());
            self.block_offsets.clear();
            let mut next = start;
            for line in self.source[start..end].split_inclusive(|&byte| byte == b'\n') {
                self.block_offsets.push(next);
                next += line.len();
            }
            self.block_index = Some(block);
        }
        &self.block_offsets
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_empty_lines_crlf_and_an_unterminated_line_across_checkpoints() {
        let mut source = "\n한글\r\n".repeat(BLOCK_LINES + 1);
        source.push_str("last");
        let mut checkpoints = LineCheckpoints::default();
        let mut expected = Vec::new();
        let mut offset = 0;
        for line in source.split_inclusive('\n') {
            checkpoints.push(offset);
            expected.push(offset);
            offset += line.len();
        }
        let mut lines = LineOffsets::new(source.as_bytes(), checkpoints);
        assert_eq!(lines.len(), expected.len());
        assert_eq!(lines.offset(lines.len()), source.len());
        for number in (0..expected.len()).rev() {
            let first = expected[number];
            let end = expected.get(number + 1).copied().unwrap_or(source.len());
            assert_eq!(lines.offset(number), first);
            assert_eq!(lines.line_at(first), number);
            assert_eq!(lines.line_at(end - 1), number);
        }
    }
}
