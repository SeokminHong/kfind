const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');

const [file, mode, ...priorFixtures] = process.argv.slice(2);
assert(['jobs', 'gold', 'reviewed-gold', 'audit'].includes(mode), 'expected jobs, gold, reviewed-gold or audit');
const data = readFileSync(file, 'utf8');
assert.equal(createHash('sha256').update(data).digest('hex'),
    '0bd96ceae934d1089ece599b8904b43b0074df75e41a8e07e4b72264337b39f8');

const excluded = new Set(priorFixtures.flatMap(path =>
    readFileSync(path, 'utf8').trimEnd().split('\n').flatMap(line => {
        const match = line.match(/(?:train-s\d+|test-s\d+|dev-s\d+)/);
        return match ? [match[0]] : [];
    })));
const inventory = new Map();
const surfaces = new Map();
const append = (index, key, item) => {
    if (!index.has(key)) index.set(key, []);
    index.get(key).push(item);
};

for (const block of data.trimEnd().split('\n\n')) {
    const id = block.match(/^# sent_id = (.+)$/m)?.[1];
    const text = block.match(/^# text = (.+)$/m)?.[1];
    if (!id || !text || excluded.has(id) || Number(id.split('s').at(-1)) < 2500) continue;
    const sentence = { id, text, words: [] };
    let cursor = 0;
    for (const line of block.split('\n')) {
        const [index, surface, lemma, , pos] = line.split('\t');
        if (!/^\d+$/.test(index)) continue;
        const start = text.indexOf(surface, cursor);
        if (start < 0 || text.slice(cursor, start).trim()) {
            sentence.words.length = 0;
            break;
        }
        cursor = start + surface.length;
        const [stem] = lemma.split('+');
        const [first] = pos.split('+');
        const key = /^(VV|VA)(?:\+(?:EP|EF|EC|ETM|ETN))+$/.test(pos) && /^[가-힣]+$/.test(stem)
            ? `${first === 'VV' ? 'verb' : 'adjective'}:${stem}다`
            : null;
        sentence.words.push({ key, surface, start, end: cursor, first });
    }
    if (!sentence.words.length || text.slice(cursor).trim()) continue;
    for (const word of sentence.words) {
        const item = { sentence, word };
        if (word.key) append(inventory, word.key, item);
        append(surfaces, word.surface, item);
    }
}

const tasks = [];
const differentReading = (word, key) => word.key !== key &&
    (word.key !== null || ['NNG', 'NNP', 'MAG', 'MM'].includes(word.first));
for (const [key, positive] of [...inventory].sort(([a], [b]) => a.localeCompare(b, 'ko'))) {
    const [pos, query] = key.split(':');
    const groups = [];
    const seen = new Set();
    for (const item of positive) {
        if (seen.has(item.sentence.id)) continue;
        seen.add(item.sentence.id);
        groups.push(item);
    }
    if (groups.length < 2) continue;
    const withRival = groups.find(({ word, sentence }) => surfaces.get(word.surface).some(candidate =>
        candidate.sentence !== sentence && differentReading(candidate.word, key)));
    const first = withRival ?? groups[0];
    const second = groups.find(item => item.sentence !== first.sentence);
    const rival = surfaces.get(first.word.surface).find(candidate =>
        candidate.sentence !== first.sentence && candidate.sentence !== second.sentence
        && differentReading(candidate.word, key));
    const sources = [first.sentence, ...(rival ? [rival.sentence] : []), second.sentence];
    tasks.push({ query, pos, sources, rival });
}

// Fix the set before executing any matcher. Rivals are selected by independent
// UD lemma/POS labels and identical surface, then by source order.
tasks.sort((a, b) => Number(Boolean(b.rival)) - Number(Boolean(a.rival)));
assert(tasks.length >= 100, 'GSD must supply at least 100 distinct annotated queries');
const chosen = tasks.slice(0, 100);
if (mode === 'audit') {
    for (const [index, task] of chosen.entries()) {
        const target = `${task.pos}:${task.query}`;
        console.log(JSON.stringify({
            index, query: task.query, pos: task.pos,
            source: task.sources.map(({ id, text, words }) => ({
                id, text, relevant: words.filter(word => word.key === target).map(word => word.surface),
            })),
            rival: task.rival?.word,
        }));
    }
} else {
    const reviews = new Map();
    if (mode === 'reviewed-gold') {
        for (const line of readFileSync(join(__dirname, 'gsd-contextual-multiple-reviewed.tsv'), 'utf8')
            .trimEnd().split('\n').slice(1)) {
            const [index, source, surface, label] = line.split('\t');
            reviews.set(`${index}:${source}:${surface}`, label);
        }
    }
    for (const [index, { query, pos, sources, rival }] of chosen.entries()) {
        const nfc = sources.map(source => source.text).join('\n');
        const found = [];
        let base = 0;
        for (const sentence of sources) {
            for (const word of sentence.words) {
                const reviewKey = `${index}:${sentence.id}:${word.surface}`;
                const label = reviews.get(reviewKey)
                    ?? (word.key === `${pos}:${query}` ? 'relevant' : word === rival?.word ? 'negative' : null);
                if (label) found.push([base + word.start, base + word.end, label]);
                reviews.delete(reviewKey);
            }
            base += sentence.text.length + 1;
        }
        for (const form of ['NFC', 'NFD']) {
            const text = nfc.normalize(form);
            const at = offset => nfc.slice(0, offset).normalize(form).length;
            for (const precision of [false, true]) {
                const id = `gsd-context/${index}:${form}:${precision}`;
                const result = mode === 'jobs'
                    ? { id, query, pos, text, precision }
                    : { id, gold: found.map(([start, end, label]) => [at(start), at(end), label]) };
                console.log(JSON.stringify(result));
            }
        }
    }
    assert.equal(reviews.size, 0, 'every contract review must match a source token');
}
