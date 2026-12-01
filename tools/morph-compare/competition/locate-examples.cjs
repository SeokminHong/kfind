const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');

const [wasm, fullPos, component, predicates, examples] = process.argv.slice(2);
const { Kfind } = require(resolve(wasm, 'kfind.js'));
const engine = Kfind.withResources({
    fullPos: readFileSync(fullPos),
    component: readFileSync(component),
    enrichedPredicates: readFileSync(predicates, 'utf8'),
});
const matchers = new Map();
let total = 0;
let located = 0;
for (const line of readFileSync(examples, 'utf8').trimEnd().split('\n')) {
    const row = JSON.parse(line);
    total++;
    let matcher = matchers.get(row.identity);
    if (!matcher) {
        const [pos, lemma] = row.identity.split(':');
        const partOfSpeech = {VV: 'verb', VA: 'adjective', NNG: 'noun'}[pos];
        if (!partOfSpeech) throw new Error(`Unsupported part of speech: ${pos}`);
        matcher = engine.compile(lemma, { boundary: 'smart', pos: partOfSpeech });
        matchers.set(row.identity, matcher);
    }
    const words = [...row.text.matchAll(/[\p{L}\p{N}\p{M}_]+/gu)];
    const matches = matcher.findAll(row.text);
    const candidates = words.flatMap((word, index) =>
        matches.some(match => word.index === match.start && word.index + word[0].length === match.end) ? [index + 1] : []);
    if (candidates.length !== 1) continue;
    located++;
    console.log(JSON.stringify({ ...row, ordinal: candidates[0] }));
}
for (const matcher of matchers.values()) matcher.free();
engine.free();
console.error(JSON.stringify({ total, located }));
