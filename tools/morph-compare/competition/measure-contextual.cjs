const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');
const [input, wasm, fullPos, component, predicates, frames, mode, query = '먹다'] = process.argv.slice(2);
const text = readFileSync(input, 'utf8');
const start = performance.now();
const { Kfind, PredicateFrameResource } = require(resolve(wasm, 'kfind.js'));
const engine = Kfind.withResources({
    fullPos: readFileSync(fullPos),
    component: readFileSync(component),
    enrichedPredicates: readFileSync(predicates, 'utf8'),
});
const engineMs = performance.now() - start;
const options = { normalization: 'canonical' };
let frameMs = 0;
let firstHitMs = null;
let resource;
let run;
let matcher;
if (mode === 'smart') {
    matcher = engine.compile(query, options);
    const first = performance.now();
    matcher.findAt(text, 0);
    firstHitMs = performance.now() - first;
    run = () => matcher.findAll(text);
} else if (mode === 'syntax') {
    matcher = engine.compileContextual(query, options);
    run = () => matcher.findAllWithSyntax(text);
} else if (mode === 'syntax-precision') {
    matcher = engine.compileContextual(query, options);
    run = () => matcher.findAllSyntaxPrecision(text);
} else {
    const frameStart = performance.now();
    resource = new PredicateFrameResource(readFileSync(frames));
    frameMs = performance.now() - frameStart;
    matcher = engine.compileContextual(query, options);
    if (mode === 'match-only') {
        run = () => matcher.findAllPrecision(text, resource);
    } else if (mode === 'summary') {
        run = () => matcher.findAllSummary(text, resource, true);
    } else {
        run = () => matcher.findAll(text, resource, mode === 'precision');
    }
}
const counts = [];
const delays = [];
for (let repeat = 0; repeat <= 21; repeat++) {
    const before = performance.now();
    counts.push(run().length);
    delays.push(performance.now() - before);
}
console.log(JSON.stringify({engineMs, frameMs, firstHitMs, counts, delays}));
matcher.free();
resource?.free();
engine.free();
