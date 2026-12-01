const FIXTURE: &str = include_str!("../../../../data/fixtures/morphology_cases.tsv");

pub fn documents(rows: i64, lines: usize) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let source = FIXTURE
        .lines()
        .skip(1)
        .filter_map(|row| row.split('\t').nth(2))
        .filter(|text| seen.insert(*text))
        .collect::<Vec<_>>();
    (0..rows)
        .map(|id| {
            let row = usize::try_from(id).unwrap();
            let mut body = (0..lines)
                .map(|line| source[(row + line * 127) % source.len()])
                .collect::<Vec<_>>()
                .join("\n");
            if id % 257 == 0 {
                body.push_str("\n검색인수검증. 🦀 길을 걸었다. 그는 의사야. %_");
            }
            body
        })
        .collect()
}
