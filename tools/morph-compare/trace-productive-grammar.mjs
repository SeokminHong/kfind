import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import assert from 'node:assert/strict';

const [wasm, lexicon, component, predicates, fixture] = process.argv.slice(2);
assert.equal(process.argv.length, 7, 'WASM_DIR FULL_POS COMPONENT PREDICATES FIXTURE');
const {Kfind} = await import(pathToFileURL(resolve(wasm, 'kfind.js')));
const engine = Kfind.withResources({
    fullPos: readFileSync(lexicon),
    enrichedPredicates: readFileSync(predicates, 'utf8'),
    component: readFileSync(component),
});
const [header, ...rows] = readFileSync(fixture, 'utf8').trimEnd().split('\n');
assert.equal(header, '규칙\t품사\t질의\t문장');

for (const [index, row] of rows.entries()) {
    const fields = row.split('\t');
    assert.equal(fields.length, 4, `fixture row ${index + 2}`);
    const [rule, pos, query, marked] = fields;
    for (const [variant, sentence] of [['원문', marked], ['괄호', `다음 예를 확인했다. (${marked})!`]]) {
        for (const form of ['NFC', 'NFD']) {
            const normalized = sentence.normalize(form);
            let text = '';
            let at = 0;
            const expected = [];
            for (const match of normalized.matchAll(/‹([^›]+)›/gu)) {
                text += normalized.slice(at, match.index);
                const start = Buffer.byteLength(text);
                text += match[1];
                expected.push({start, end: Buffer.byteLength(text)});
                at = match.index + match[0].length;
            }
            text += normalized.slice(at);
            const outcome = {};
            for (const boundary of ['smart', 'token', 'any']) {
                for (const part of [pos, 'auto']) {
                    const matcher = engine.compile(query, {pos: part, boundary, normalization: 'canonical'});
                    try {
                        const result = matcher.findAllWithDiagnostics(text);
                        outcome[`${boundary}/${part}`] = result.matches.map(({start, end, atoms}) => ({
                            start: Buffer.byteLength(text.slice(0, start)),
                            end: Buffer.byteLength(text.slice(0, end)),
                            surface: text.slice(start, end).normalize(),
                            rules: [...new Set(atoms.flatMap(atom => atom.origins.flatMap(origin => origin.rulePath)))],
                            origins: atoms.flatMap(atom => atom.origins),
                        }));
                    } finally {
                        matcher.free();
                    }
                }
            }
            const tagged = outcome[`smart/${pos}`];
            const exact = JSON.stringify(tagged.map(({start,end})=>({start,end}))) === JSON.stringify(expected);
            console.log(JSON.stringify({id:index+2,rule,pos,query,marked,variant,form,expected,exact,outcome}));
        }
    }
}
engine.free();
