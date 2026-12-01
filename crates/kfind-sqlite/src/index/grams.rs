use std::collections::HashSet;

/// Unicode scalars of the exact original text, without any normalization.
pub(super) fn terms(text: &str) -> String {
    let mut unique = HashSet::new();
    for (start, _) in text.char_indices() {
        let suffix = &text[start..];
        for end in suffix
            .char_indices()
            .map(|(index, _)| index)
            .skip(1)
            .chain([suffix.len()])
            .take(3)
        {
            unique.insert(&suffix[..end]);
        }
    }
    let mut ordered = unique.into_iter().collect::<Vec<_>>();
    ordered.sort_unstable();
    let mut output = String::new();
    for gram in ordered {
        if !output.is_empty() {
            output.push(' ');
        }
        write_term(gram, &mut output);
    }
    output
}

pub(super) fn probe(anchor: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(anchor).ok()?;
    let end = text
        .char_indices()
        .nth(3)
        .map_or(text.len(), |(index, _)| index);
    let mut term = String::new();
    write_term(&text[..end], &mut term);
    Some(term)
}

fn write_term(gram: &str, output: &mut String) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    // The ASCII tokenizer receives one alphanumeric token per gram.
    output.push('g');
    for byte in gram.bytes() {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 15)]));
    }
}
