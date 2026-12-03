use kfind_morph::hangul::{compose_syllable, decompose_syllable};

pub(super) fn observed_stem(stem: &str) -> Option<String> {
    let (offset, last) = stem.char_indices().next_back()?;
    let mut syllable = decompose_syllable(last)?;
    syllable.jongseong = reduced_final(syllable.jongseong)?;
    let mut observed = stem[..offset].to_owned();
    observed.push(compose_syllable(syllable)?);
    Some(observed)
}

pub(super) fn has_aspirating_final(stem: &str) -> bool {
    stem.chars()
        .next_back()
        .and_then(decompose_syllable)
        .and_then(|syllable| reduced_final(syllable.jongseong))
        .is_some()
}

fn reduced_final(final_index: u8) -> Option<u8> {
    match final_index {
        27 => Some(0), // ㅎ → no final
        6 => Some(4),  // ㄶ → ㄴ
        15 => Some(8), // ㅀ → ㄹ
        _ => None,
    }
}

pub(super) fn standard_ending(observed: char) -> Option<char> {
    let mut syllable = decompose_syllable(observed)?;
    syllable.choseong = match syllable.choseong {
        15 => 0,  // ㅋ → ㄱ
        16 => 3,  // ㅌ → ㄷ
        14 => 12, // ㅊ → ㅈ
        _ => return None,
    };
    compose_syllable(syllable)
}
