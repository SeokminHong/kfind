const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');

const [wasm, fullPos, component, predicates, candidateFile] = process.argv.slice(2);
const { Kfind } = require(resolve(wasm, 'kfind.js'));
const engine = Kfind.withResources({
    fullPos: readFileSync(fullPos),
    component: readFileSync(component),
    enrichedPredicates: readFileSync(predicates, 'utf8'),
});
const kind = new Map([['VV', 'verb'], ['VA', 'adjective']]);
const totals = Object.create(null);
for (const line of readFileSync(candidateFile, 'utf8').trim().split('\n')) {
    const row = JSON.parse(line);
    const matched = Object.create(null);
    for (const identity of new Set([row.gold, ...row.candidates.all])) {
        const [pos, lemma] = identity.split(':');
        const plan = engine.compile(lemma, { pos: kind.get(pos), boundary: 'smart', normalization: 'canonical' });
        matched[identity] = plan.findAll(row.text);
        plan.free();
    }
    const atTarget = identity => matched[identity].some(hit => hit.start === row.start && hit.end === row.end);
    for (const [method, values] of [...Object.entries(row.candidates), ['gold-query', [row.gold]]]) {
        totals[method] ??= { correct: 0, additional: 0, total: 0 };
        const retained = values.filter(atTarget);
        totals[method].correct += Number(retained.includes(row.gold));
        totals[method].additional += retained.filter(value => value !== row.gold).length;
        totals[method].total++;
    }
    console.log(JSON.stringify({ id: row.id, start: row.start, end: row.end, matched }));
}
engine.free();
console.error(JSON.stringify(totals));
