const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');

const [wasm, assets, predicates, jobs, gold, evidence, metadata, cohort, conllu] = process.argv.slice(2);
const read = path => readFileSync(path, 'utf8').trimEnd().split('\n').map(JSON.parse);
const byId = rows => new Map(rows.map(row => [row.id, row]));
const labels = byId(read(gold));
const observed = byId(read(evidence));
const sources = new Map(read(metadata).map(row => [row.index, row]));
const corpus = new Map();
if (conllu) {
    for (const block of readFileSync(conllu, 'utf8').trimEnd().split('\n\n')) {
        const id = block.match(/^# sent_id = (.+)$/m)?.[1];
        const text = block.match(/^# text = (.+)$/m)?.[1]?.normalize('NFC');
        if (!id || !text) continue;
        const tokens = [];
        let cursor = 0;
        for (const line of block.split('\n')) {
            const [index, surface, analysis, , tags, , head, relation] = line.split('\t');
            if (!/^\d+$/.test(index)) continue;
            const start = text.indexOf(surface, cursor);
            if (start < 0 || text.slice(cursor, start).trim()) {
                tokens.length = 0;
                break;
            }
            cursor = start + surface.length;
            tokens.push({ surface, analysis, tags: tags.split('+'), start, end: cursor, head, relation });
        }
        if (tokens.length && !text.slice(cursor).trim()) corpus.set(id, { text, tokens });
    }
}
const { Kfind } = require(resolve(wasm, 'kfind.js'));
const engine = Kfind.withResources({
    fullPos: readFileSync(assets + '/full-pos.bin'),
    component: readFileSync(assets + '/morphology-component-compact.kfc'),
    enrichedPredicates: readFileSync(predicates, 'utf8'),
});
try {
    for (const job of read(jobs)) {
        if (!job.id.endsWith(':NFC:false') || job.id.includes('-auto/')) continue;
        const index = Number(job.id.split('/').at(-1).split(':')[0]);
        const source = sources.get(index);
        const sentences = source.source ?? [source.positive, source.rival];
        assert.equal(sentences.map(sentence => sentence.text).join('\n').normalize('NFC'), job.text);
        const matcher = engine.compile(job.query, { pos: job.pos, normalization: 'canonical' });
        try {
            const matched = matcher.findAll(job.text);
            const hits = observed.get(job.id).results;
            assert.deepEqual(matched.map(h => [h.start, h.end]), hits.map(h => [h.start, h.end]), job.id);
            for (const [i, hit] of hits.entries()) {
                const label = labels.get(job.id).gold.find(([start, end]) => start === hit.start && end === hit.end)?.[2];
                if (label !== 'negative') continue;
                let offset = 0;
                const sentence = sentences.find(({ text }) => {
                    const length = text.normalize('NFC').length;
                    if (hit.start >= offset && hit.end <= offset + length) return true;
                    offset += length + 1;
                    return false;
                });
                assert(sentence, job.id);
                const original = corpus.get(sentence.id);
                const span = [hit.start - offset, hit.end - offset];
                if (original) assert.equal(original.text, sentence.text.normalize('NFC'), sentence.id);
                const annotation = sentence.token ?? original?.tokens.find(token =>
                    token.start <= span[0] && span[1] <= token.end);
                const precise = observed.get(job.id.replace(/false$/, 'true')).results;
                console.log(JSON.stringify({ cohort, index, id: job.id, query: job.query, pos: job.pos,
                    annotation, sourceId: sentence.id, category: source.category,
                    sentence: sentence.text, span,
                    surface: job.text.slice(hit.start, hit.end), match: matched[i], evidence: hit,
                    retained: precise.some(other => other.start === hit.start && other.end === hit.end),
                }));
            }
        } finally {
            matcher.free();
        }
    }
} finally {
    engine.free();
}
