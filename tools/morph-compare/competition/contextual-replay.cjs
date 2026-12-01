const fs = require('node:fs');
const assert = require('node:assert/strict');
const [mode, priorEvidence, priorTargets, scopedEvidence, scopedTargets] = process.argv.slice(2);
assert(['jobs', 'gold'].includes(mode), 'usage: contextual-replay.cjs jobs|gold PRIOR_RESULTS PRIOR_TARGETS SCOPE_RESULTS SCOPE_TARGETS');
const cases = [];
const read = path => fs.readFileSync(path, 'utf8').trimEnd().split('\n');
for (const [folder, input, targets] of [
    ['earlier-competition-on-final', priorEvidence, priorTargets],
    ['scope-final-gated', scopedEvidence, scopedTargets],
]) {
    const ordinals = new Map(read(targets).map(line => {
        const [id, ordinal] = line.split('\t');
        return [id, Number(ordinal)];
    }));
    for (const row of read(input).map(JSON.parse)) {
        const token = [...row.text.matchAll(/[\p{L}\p{N}\p{M}_]+/gu)][ordinals.get(row.id) - 1];
        assert(token, row.id);
        for (const [query, label] of [[row.gold, 'relevant'], [row.competitor, 'negative']]) {
            const [tag, lemma] = query.split(':');
            const task = {
                id: folder + '/' + row.id + '/' + query, query: lemma,
                pos: tag === 'VA' ? 'adjective' : 'verb', text: row.text,
            };
            cases.push({ task, gold: [[token.index, token.index + token[0].length, label]] });
        }
    }
}
for (const name of ['interrogative-clause-search', 'vowel-topic-search', 'negative-auxiliary-search']) {
    for (const row of read('tools/morph-compare/real_corpus/' + name + '.tsv').slice(1)) {
        const [id, , , query, part, , , , doc] = row.split('\t');
        const [pos, tagged] = part.split('|');
        const marked = doc.replaceAll('\\n', '\n');
        const gold = [];
        let text = '';
        let previous = 0;
        for (const found of marked.matchAll(/‹([^‹›⟦⟧⟪⟫]+)›|⟦([^‹›⟦⟧⟪⟫]+)⟧|⟪([^‹›⟦⟧⟪⟫]+)⟫/gu)) {
            const [markup, relevant, grammatical, crossing] = found;
            text += marked.slice(previous, found.index);
            const start = text.length;
            text += relevant ?? grammatical ?? crossing;
            gold.push([start, text.length, relevant ? 'relevant' : grammatical ? 'allowed' : 'negative']);
            previous = found.index + markup.length;
        }
        text += marked.slice(previous);
        cases.push({ task: { id: name + '/' + id, query: tagged ?? query, pos: tagged ? undefined : pos, text }, gold });
    }
}
assert.equal(cases.length, 207);
for (const {task, gold} of cases) {
    if (mode === 'gold') {
        console.log(JSON.stringify({id: task.id, gold}));
    } else {
        console.log(JSON.stringify(task));
    }
}
