use std::ops::Range;

const TARGET_BLOCK_BYTES: usize = 64 * 1024;

pub(in super::super) fn independent_prefix(source: &str, plain: bool) -> usize {
    let mut cut = 0;
    let mut end = 0;
    for line in source.split_inclusive('\n') {
        let Some(line) = line.strip_suffix('\n') else {
            break;
        };
        let body = line.strip_suffix('\r').unwrap_or(line);
        if !is_independent_line(body) {
            break;
        }
        if plain {
            // An unhinted prefix can be followed by Markdown. These physical
            // lines would have the same searchable text and boundaries there.
            let sentence = body
                .trim_end()
                .trim_end_matches(super::super::sentence::STOPS);
            if body.starts_with("//")
                || body.starts_with("/*")
                || body.contains(['*', '\t'])
                || sentence.contains(super::super::sentence::STOPS)
                || !sentence.is_empty() && !ends_independent_sentence(body)
            {
                break;
            }
        }
        end += line.len() + 1;
        if ends_independent_sentence(body) {
            cut = end;
        }
    }
    cut
}

/// Batches paragraphs without reference links, block markup, or delimited content spanning lines.
pub(in super::super) fn independent_blocks(
    source: &str,
) -> Option<impl Iterator<Item = Range<usize>> + '_> {
    blocks(source, is_independent_line)
}

pub(super) fn blocks_with_references(
    source: &str,
) -> Option<(impl Iterator<Item = Range<usize>> + '_, &str)> {
    let (content, definitions) = source.rsplit_once("\n\n")?;
    if definitions.is_empty() || !definitions.lines().all(is_reference_definition) {
        return None;
    }
    Some((blocks(content, is_independent_reference_line)?, definitions))
}

fn blocks(
    source: &str,
    independent_line: impl Fn(&str) -> bool,
) -> Option<impl Iterator<Item = Range<usize>> + '_> {
    if source.len() <= TARGET_BLOCK_BYTES || !source.lines().all(independent_line) {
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

fn is_reference_definition(line: &str) -> bool {
    let Some((label, destination)) = line
        .strip_prefix('[')
        .and_then(|line| line.split_once("]:"))
    else {
        return false;
    };
    let destination = destination.trim_matches([' ', '\t']);
    simple_label(label) && !destination.is_empty() && !destination.chars().any(char::is_whitespace)
}

fn simple_label(label: &str) -> bool {
    !label.is_empty()
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn is_independent_reference_line(mut line: &str) -> bool {
    while let Some((before, reference)) = line.split_once('[') {
        let Some((text, rest)) = reference.split_once("][") else {
            return false;
        };
        let Some((label, after)) = rest.split_once(']') else {
            return false;
        };
        // Each bracket pair and emphasis run must close within this physical line.
        if !is_independent_line(before)
            || !is_independent_line(text)
            || text.is_empty()
            || text.contains('[')
            || !simple_label(label)
        {
            return false;
        }
        line = after.trim_start_matches([' ', '\t']);
    }
    is_independent_line(line)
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
            .is_some_and(super::super::sentence::is_sentence_word)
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
