import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const [input, wasmDir, lexicon, components, predicates, ...extra] = process.argv.slice(2);
if (!input || !wasmDir || !lexicon || !components || !predicates || extra.length) {
    throw new Error('usage: node replay-pud-negative-corrections.mjs NEGATIVES.jsonl WASM_DIR FULL_POS COMPONENT PREDICATES');
}

const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');
const raw = readFileSync(input);
const originalSha256 = sha256(raw);
assert.equal(originalSha256, '482e55d417516e8db503dbd421725fcc7affc6c6afcf5b5d42cec3bbd4d35d54',
    'unexpected fixed UD negatives SHA-256');
const correctionTable = readFileSync(new URL('./pud-negative-input-corrections.tsv', import.meta.url));
const [header, ...entries] = correctionTable.toString('utf8').trimEnd().split(/\r?\n/u);
assert.equal(header, 'case_id\ttext');
const cases = raw.toString('utf8').trimEnd().split('\n').map(JSON.parse);
const byId = new Map(cases.map(row => [row.id, row]));
const sentenceId = id => id.split(':', 2).join(':');
const corrections = new Map();
for (const entry of entries) {
    const [id, text, ...rest] = entry.split('\t');
    const original = byId.get(id);
    assert.ok(id.startsWith('pud:') && original && text && !rest.length, `invalid PUD correction: ${id}`);
    const key = sentenceId(id);
    const previous = corrections.get(key);
    if (previous) {
        assert.equal(text, previous.corrected, `conflicting corrected texts for ${key}`);
        assert.equal(original.text, previous.original, `conflicting original texts for ${key}`);
    } else {
        corrections.set(key, { original: original.text, corrected: text });
    }
}

const { Kfind } = await import(pathToFileURL(`${wasmDir}/kfind.js`));
const fullPos = readFileSync(lexicon);
const component = readFileSync(components);
const enrichedPredicates = readFileSync(predicates, 'utf8');
const engine = Kfind.withResources({ fullPos, component, enrichedPredicates });
const spans = (matcher, text) => matcher.findAll(text).map(({ start, end }) => ({
    byte_start: Buffer.byteLength(text.slice(0, start)),
    byte_end: Buffer.byteLength(text.slice(0, end)),
    surface: text.slice(start, end),
}));

const results = [];
try {
    for (const { id, query, pos, text } of cases) {
        const correction = corrections.get(sentenceId(id));
        if (!correction) continue;
        assert.equal(text, correction.original, `conflicting original text for ${id}`);
        const modes = {};
        for (const boundary of ['smart', 'any', 'token']) {
            const matcher = engine.compile(query, { pos, boundary, normalization: 'canonical' });
            try {
                const forms = {};
                for (const form of ['NFC', 'NFD']) {
                    forms[form] = {
                        original: spans(matcher, text.normalize(form)),
                        corrected: spans(matcher, correction.corrected.normalize(form)),
                    };
                }
                modes[boundary] = forms;
            } finally {
                matcher.free();
            }
        }
        results.push({ id, query, pos, original: text, corrected: correction.corrected, modes });
    }
} finally {
    engine.free();
}

console.log(JSON.stringify({
    original_sha256: originalSha256,
    correction_table_sha256: sha256(correctionTable),
    wasm_sha256: sha256(readFileSync(`${wasmDir}/kfind_bg.wasm`)),
    full_pos_sha256: sha256(fullPos),
    component_sha256: sha256(component),
    predicates_sha256: sha256(enrichedPredicates),
    sentences: corrections.size,
    queries: results.length,
    results,
}));
