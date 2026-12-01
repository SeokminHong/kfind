const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');

const [mode, path] = process.argv.slice(2);
assert(['jobs', 'gold'].includes(mode), 'usage: contextual-reserve.cjs jobs|gold FILE');
const lines = readFileSync(path, 'utf8').trimEnd().split('\n');
assert.equal(lines.shift(), 'id\tquery\tpos\tmarked');
for (const line of lines) {
    const [id, query, pos, marked] = line.split('\t');
    for (const normalization of ['NFC', 'NFD']) {
        let text = '';
        let previous = 0;
        const normalized = marked.normalize(normalization);
        const gold = [];
        for (const found of normalized.matchAll(/‹([^‹›]+)›|⟪([^⟪⟫]+)⟫/gu)) {
            const [markup, relevant, negative] = found;
            text += normalized.slice(previous, found.index);
            const from = text.length;
            text += relevant ?? negative;
            gold.push([from, text.length, relevant ? 'relevant' : 'negative']);
            previous = found.index + markup.length;
        }
        text += normalized.slice(previous);
        assert(!/[‹›⟪⟫]/u.test(text), id);
        for (const precision of [false, true]) {
            const key = id + ':' + normalization + ':' + precision;
            console.log(JSON.stringify(mode === 'gold'
                ? { id: key, gold }
                : { id: key, query, pos: pos || undefined, text, precision }));
        }
    }
}
