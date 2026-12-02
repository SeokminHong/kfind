const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const { readFileSync } = require('node:fs');

const [mode, input, ...sources] = process.argv.slice(2);
assert(['source', 'jobs', 'gold'].includes(mode));
const read = path => readFileSync(path, 'utf8').trimEnd();

if (mode === 'source') {
    const families = new Map(read(input).split('\n').slice(1).map(line => {
        const [surface, query, pos, group] = line.split('\t');
        assert(surface && query && pos && group);
        return [surface, { query, pos, group }];
    }));
    assert(sources.length > 0);
    const digests = new Set([
        '0e549204078481f9abe35b5978a07376202ee69b037380b2a22f3eab93d1ca9d',
        'eb0d8532c0234934e058db0d31f2b01f093128715d6ae51f534a448434a48f01',
    ]);
    for (const file of sources) {
        const raw = readFileSync(file, 'utf8');
        assert(digests.has(createHash('sha256').update(raw).digest('hex')), file);
        for (const block of raw.split('\n\n')) {
            const meta = block.match(/^## (klue-dp[^\t\n]+)\t([^\n]+)$/m);
            if (!meta) continue;
            const [, source, text] = meta;
            const words = block.split('\n').filter(line => /^\d+\t/.test(line))
                .map(line => line.split('\t'));
            let end = 0;
            for (const [index, word] of words.entries()) {
                const [, surface, lemma, tags, , relation] = word;
                const start = text.indexOf(surface, end);
                if (start < 0 || text.slice(end, start).trim()) break;
                end = start + surface.length;
                const family = families.get(surface);
                if (!family) continue;
                const stem = family.query.slice(0, -1);
                const positive = lemma.split(' ')[0] === stem && /^(?:VV|VA)\+ETM$/.test(tags);
                const closedTail = words.length === index + 2
                    && words[index + 1][3].split('+').includes('EF');
                const nominal = /^NN[GBPC](?:\+|$)/.test(tags)
                    && (tags.split('+').some(tag => tag === 'JKO' || tag === 'JKS')
                        || words[index - 1]?.[3] === 'MM');
                if (positive || closedTail && (tags === 'MAG' || nominal)) {
                    console.log(JSON.stringify({
                        source, ...family, surface, start, end, lemma, tags, relation, text, positive,
                    }));
                }
            }
        }
    }
} else {
    for (const line of read(input).split('\n')) {
        const row = JSON.parse(line);
        for (const form of ['NFC', 'NFD']) {
            const text = row.text.normalize(form);
            const coordinate = at => row.text.slice(0, at).normalize(form).length;
            for (const explicit of [true, false]) for (const precision of [false, true]) {
                const id = `${row.group}-${explicit ? 'pos' : 'auto'}/${row.source}-${row.start}:${form}:${precision}`;
                console.log(JSON.stringify(mode === 'jobs'
                    ? { id, query: row.query, ...(explicit && { pos: row.pos }), text, precision }
                    : { id, gold: [[coordinate(row.start), coordinate(row.end),
                        row.positive ? 'relevant' : 'negative']] }));
            }
        }
    }
}
