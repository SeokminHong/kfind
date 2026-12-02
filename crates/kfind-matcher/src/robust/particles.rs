use std::ops::Range;

use crate::MorphMatcher;

pub(super) fn repair_initial_particle<'a>(
    matcher: &'a MorphMatcher,
    token: &str,
    anchor: &Range<usize>,
    mut emit: impl FnMut(Range<usize>, &'a str),
) {
    if anchor.start != 0 || anchor.end == token.len() {
        return;
    }
    let (stem, suffix) = token.split_at(anchor.end);
    if matcher.has_valid_particle_chain(stem, suffix) {
        return;
    }
    let Some(last) = stem.chars().next_back() else {
        return;
    };
    let allomorphs = &matcher.plan().particle_allomorphs;
    for observed in allomorphs
        .iter()
        .filter(|item| suffix.starts_with(item.surface.as_ref()) && !item.condition.accepts(last))
    {
        let raw_end = anchor.end + observed.surface.len();
        for expected in allomorphs.iter().filter(|item| {
            item.rule_id == observed.rule_id
                && item.surface != observed.surface
                && item.condition.accepts(last)
        }) {
            emit(anchor.end..raw_end, &expected.surface);
        }
    }
}
