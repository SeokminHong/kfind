const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');

const [wasm, fullPos, component, predicates, evidence, targets] = process.argv.slice(2);
const { Kfind } = require(resolve(wasm, 'kfind.js'));
const read = path => readFileSync(path, 'utf8').trimEnd().split('\n');
const ordinals = new Map(read(targets).map(row => {
    const [id, target] = row.split('\t');
    return [id, Number(target)];
}));
const engine = Kfind.withResources({
    fullPos: readFileSync(fullPos),
    component: readFileSync(component),
    enrichedPredicates: readFileSync(predicates, 'utf8'),
});
const finePos = new Map([['VV', 'verb'], ['VA', 'adjective'], ['VX', 'verb']]);
const results = Object.create(null);
for (const row of read(evidence).map(JSON.parse)) {
    const token = [...row.text.matchAll(/[\p{L}\p{N}\p{M}_]+/gu)][ordinals.get(row.id) - 1];
    if (!token) throw new Error(row.id);
    const target = [token.index, token.index + token[0].length];
    const relevant = match => match.start === target[0] && match.end === target[1];
    const methods = [['smart', null], ...Object.entries(row.methods).map(([key, value]) => [key, value.selected])];
    const expanded = [];
    for (const query of [row.gold, row.competitor]) {
        const [pos, lemma] = query.split(':');
        const matcher = engine.compile(lemma, { boundary: 'smart', pos: finePos.get(pos) });
        const matches = matcher.findAll(row.text);
        matcher.free();
        if (matches.some(match => !relevant(match))) {
            throw new Error(`${row.id}: another returned range requires a search annotation`);
        }
        const search = {};
        for (const [method, selected] of methods) {
            // A frame preference applies only to the same attested target span.
            const retained = selected === null || selected === query
                ? matches
                : matches.filter(match => !relevant(match));
            const observed = retained.some(relevant);
            const label = query === row.gold
                ? (observed ? 'tp' : 'fn')
                : (observed ? 'fp' : 'tn');
            const key = row.split + ' ' + method;
            results[key] ??= { tp: 0, fp: 0, tn: 0, fn: 0 };
            results[key][label]++;
            search[method] = retained;
        }
        expanded.push({query, search});
    }
    console.log(JSON.stringify({id: row.id, split: row.split, target, observed: expanded}));
}
engine.free();
console.error(JSON.stringify(results));
