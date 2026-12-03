use std::ops::Range;

const TARGET_BLOCK_BYTES: usize = 64 * 1024;

/// Batches paragraphs without reference links, block markup, or delimited content spanning lines.
pub(super) fn independent_blocks(source: &str) -> Option<impl Iterator<Item = Range<usize>> + '_> {
    if source.len() <= TARGET_BLOCK_BYTES || !source.lines().all(is_independent_line) {
        return None;
    }

    let mut offset = 0;
    let mut start = 0;
    Some(source.split_inclusive('\n').filter_map(move |line| {
        offset += line.len();
        if offset == source.len()
            || offset - start >= TARGET_BLOCK_BYTES && ends_independent_sentence(line)
        {
            let block = start..offset;
            start = offset;
            Some(block)
        } else {
            None
        }
    }))
}

pub(in super::super) fn is_independent_line(line: &str) -> bool {
    if line.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
        return true;
    }
    // These constructs can change the parse of earlier lines or open a block.
    if line.starts_with([' ', '\t', '>', '#', '-', '+', '='])
        || line.as_bytes()[0].is_ascii_digit()
        || line.contains([
            '_', '~', '[', ']', '`', '<', '&', '\\', '|', '\r', '\u{feff}',
        ])
    {
        return false;
    }

    let mut remaining = line;
    let mut opening = None;
    while let Some(start) = remaining.find('*') {
        let before = &remaining[..start];
        let run = remaining[start..]
            .bytes()
            .take_while(|byte| *byte == b'*')
            .count();
        remaining = &remaining[start + run..];
        if run > 2 {
            return false;
        }
        match opening.take() {
            Some(open) => {
                if open != run
                    || !before
                        .chars()
                        .next_back()
                        .is_some_and(char::is_alphanumeric)
                {
                    return false;
                }
            }
            None => {
                if !remaining.starts_with(char::is_alphanumeric) {
                    return false;
                }
                opening = Some(run);
            }
        }
    }
    opening.is_none()
}

pub(in super::super) fn ends_independent_sentence(line: &str) -> bool {
    if line.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
        return true;
    }
    let trimmed = line.trim_end();
    let before_stop = trimmed.trim_end_matches(super::super::sentence::STOPS);
    before_stop.len() < trimmed.len()
        && before_stop
            .trim_end_matches('*')
            .chars()
            .next_back()
            .is_some_and(super::super::sentence::is_hangul)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balanced_emphasis_before_sentence_stop_can_end_a_block() {
        let line = "🙂 **사용자**의 입력을\t\t검증**했다**.\n";
        let source = line.repeat(2_600);
        let blocks = independent_blocks(&source).unwrap().collect::<Vec<_>>();
        assert!(blocks.len() > 1);
        assert!(
            blocks
                .iter()
                .all(|range| source[range.clone()].ends_with(line))
        );
        assert_eq!(blocks.last().unwrap().end, source.len());
    }
}
