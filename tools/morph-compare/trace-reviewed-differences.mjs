import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const [audit, wasmDirectory, fullPos, component, predicates, ...extra] = process.argv.slice(2);
if (!audit || !wasmDirectory || !fullPos || !component || !predicates || extra.length) {
    throw new Error('usage: node trace-reviewed-differences.mjs AUDIT.tsv WASM_DIR FULL_POS COMPONENT PREDICATES');
}
const expectedHeader = '검사\t사례 ID\t질의\t품사\t경계\t기대 종류\t검사 범위\t전체 반환\t추가 반환\t유형\t근거\t보고서 절\t원문';
const [header, ...rows] = readFileSync(audit, 'utf8').trimEnd().split(/\r?\n/u);
assert.equal(header, expectedHeader);

const { Kfind } = await import(pathToFileURL(resolve(wasmDirectory, 'kfind.js')));
const engine = Kfind.withResources({
    fullPos: readFileSync(fullPos),
    component: readFileSync(component),
    enrichedPredicates: readFileSync(predicates, 'utf8'),
});
try {
    for (const row of rows) {
        const fields = row.split('\t');
        assert.equal(fields.length, 13);
        const [fixture, id, query, pos, policy, expectation, target, recorded, added, kind, reason, section, text] = fields;
        const results = {};
        const recordedBoundary = policy.toLowerCase();
        const boundaries = kind === '1' ? ['smart', 'token', 'any'] : [recordedBoundary];
        for (const boundary of boundaries) {
            const matcher = engine.compile(query, { pos, boundary, normalization: 'canonical' });
            try {
                results[boundary] = {};
                for (const form of ['NFC', 'NFD']) {
                    const source = text.normalize(form);
                    const byteOffset = at => Buffer.byteLength(source.slice(0, at));
                    const range = ({ start, end }) => [byteOffset(start), byteOffset(end)];
                    const { matches, structuralVerificationIncomplete } =
                        matcher.findAllWithDiagnostics(source);
                    results[boundary][form] = {
                        structuralVerificationIncomplete,
                        matches: matches.map(match => ({
                            span: range(match),
                            surface: source.slice(match.start, match.end),
                            atoms: match.atoms.map(({ core, token, origins }) => ({
                                core: range(core), token: range(token), origins,
                            })),
                        })),
                    };
                }
            } finally {
                matcher.free();
            }
        }
        const nfc = results[recordedBoundary].NFC.matches;
        const actual = nfc.map(({ span }) => span.join('..')).join(', ');
        console.log(JSON.stringify({
            fixture, id, query, pos, policy, expectation, target, recorded, added, kind,
            reason, section, text, reproduced: actual === recorded, results,
        }));
    }
} finally {
    engine.free();
}
