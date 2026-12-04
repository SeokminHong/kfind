use std::ops::Range;

use super::RegionBuilder;

#[derive(Default)]
pub(super) struct SentenceText {
    after_word: bool,
    after_stop: bool,
}

pub(super) const STOPS: [char; 6] = ['.', '!', '?', '。', '！', '？'];
const CLOSERS: [char; 11] = ['"', '\'', '”', '’', ')', ']', '}', '」', '』', '〉', '》'];

pub(super) fn is_hangul(ch: char) -> bool {
    matches!(ch, '가'..='힣' | '\u{1100}'..='\u{11FF}')
}

pub(super) fn is_sentence_word(ch: char) -> bool {
    ch.is_ascii_alphabetic() || is_hangul(ch)
}

impl SentenceText {
    /// Finds the last restart within a top-level plain sentence sequence.
    pub(super) fn independent_plain_prefix(source: &str, max: usize) -> usize {
        if !source.starts_with(is_sentence_word) {
            return 0;
        }
        let mut sentence = Self::default();
        let mut after_sentence_space = false;
        let mut boundary = 0;
        for (offset, ch) in source.char_indices() {
            if offset > max || matches!(ch, '\r' | '\n') {
                break;
            }
            if ch.is_whitespace() {
                after_sentence_space |= sentence.after_stop;
            } else {
                if after_sentence_space && is_sentence_word(ch) {
                    boundary = offset;
                }
                after_sentence_space = false;
                // An opening delimiter can change the projection to its right.
                if matches!(ch, '*' | '_' | '~' | '[' | '`' | '<' | '&' | '\\' | '|') {
                    break;
                }
            }
            sentence.observe(ch);
        }
        boundary
    }

    pub(super) fn source(&mut self, region: &mut RegionBuilder<'_>, range: Range<usize>) {
        let text = region.slice(range.clone());
        let mut start = range.start;
        if self.after_stop || text.contains(STOPS) || text.ends_with(CLOSERS) {
            for (offset, ch) in text.char_indices() {
                if ch.is_whitespace() && self.after_stop {
                    let at = range.start + offset;
                    region.source(start..at);
                    start = at + ch.len_utf8();
                    region.sentence_break(at..start);
                }
                self.observe(ch);
            }
        } else if let Some(last) = text.chars().next_back() {
            self.observe(last);
        }
        region.source(start..range.end);
    }

    pub(super) fn replacement(
        &mut self,
        region: &mut RegionBuilder<'_>,
        range: Range<usize>,
        text: &str,
    ) {
        if self.after_stop && text.chars().all(char::is_whitespace) {
            self.line_break(region, range);
            return;
        }
        for ch in text.chars() {
            self.observe(ch);
        }
        region.replacement(range, text);
    }

    pub(super) fn line_break(&mut self, region: &mut RegionBuilder<'_>, range: Range<usize>) {
        let stop = self.after_stop;
        *self = Self::default();
        if stop {
            region.sentence_break(range);
        } else {
            region.space(range);
        }
    }

    fn observe(&mut self, ch: char) {
        if CLOSERS.contains(&ch) {
            return;
        }
        self.after_stop = STOPS.contains(&ch) && (self.after_word || self.after_stop);
        self.after_word = is_sentence_word(ch);
    }
}
