const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');

const [mode, source, ...development] = process.argv.slice(2);
assert(['jobs', 'raw-gold', 'reviewed-gold', 'audit'].includes(mode));
const read = file => readFileSync(file, 'utf8').trimEnd().split('\n').map(JSON.parse);
const familyOf = lemma => lemma.replace(/(?<=^.{2,})(?:시키다|하다|되다)$/, '');
const excludedFamilies = new Set(development.flatMap(file => read(file).map(row => familyOf(row.query))));
const excludedTexts = new Set(development.flatMap(file => read(file).flatMap(row => row.text.normalize('NFC').split('\n'))));
const sourceReview = new Map([
    ['8582897', 'ambiguous'],
    ['9926922', 'positive'],
    ['1158609', 'positive'],
    ['4525764', 'positive'],
    ['9765116', 'positive'],
]);
const seenTexts = new Set();
for (const item of read(source)) {
    const { id, category, query, pos, start, end, text } = item;
    const group = sourceReview.get(id) ?? item.group;
    if (excludedFamilies.has(familyOf(query)) || excludedTexts.has(text) || seenTexts.has(text)) continue;
    seenTexts.add(text);
    if (mode === 'audit') {
        console.log(JSON.stringify({ ...item, group }));
        continue;
    }
    const raw = group === 'ambiguous' ? 'allowed' : group === 'negative' ? 'negative' : 'relevant';
    for (const normalization of ['NFC', 'NFD']) {
        const position = at => text.slice(0, at).normalize(normalization).length;
        for (const explicit of [true, false]) {
            const allowAuto = !explicit && raw === 'negative'
                && (category === 'frame' || (category === 'particle' && query !== '지'));
            const label = mode === 'reviewed-gold' && allowAuto ? 'allowed' : raw;
            for (const precision of [false, true]) {
                const key = `${category}-${explicit ? 'pos' : 'auto'}/${id}:${normalization}:${precision}`;
                console.log(JSON.stringify(mode === 'jobs'
                    ? { id: key, query, ...(explicit && { pos }), text: text.normalize(normalization), precision }
                    : { id: key, gold: [[position(start), position(end), label]] }));
            }
        }
    }
}
