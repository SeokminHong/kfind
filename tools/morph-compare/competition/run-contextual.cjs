const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');

const [wasm, fullPos, component, predicates, frames] = process.argv.slice(2);
const { Kfind, PredicateFrameResource } = require(resolve(wasm, 'kfind.js'));
const engine = Kfind.withResources({
    fullPos: readFileSync(fullPos),
    component: readFileSync(component),
    enrichedPredicates: readFileSync(predicates, 'utf8'),
});
const frameResource = frames === '-' ? undefined : new PredicateFrameResource(readFileSync(frames));
try {
    for (const line of readFileSync(0, 'utf8').trimEnd().split('\n')) {
        const { id, query, pos, text, precision } = JSON.parse(line);
        const options = { pos, normalization: 'canonical' };
        const matcher = engine.compileContextual(query, options);
        const smart = engine.compile(query, options);
        try {
            const results = frameResource
                ? matcher.findAll(text, frameResource, precision)
                : matcher.findAllWithSyntax(text);
            const actual = results.map(hit => [hit.start, hit.end]);
            const expected = smart.findAll(text).map(hit => [hit.start, hit.end]);
            if (!precision) {
                assert.deepEqual(actual, expected, id);
            } else {
                assert(actual.every(span => expected.some(([from, to]) => from === span[0] && to === span[1])), id);
            }
            console.log(JSON.stringify({ id, results }));
        } finally {
            smart.free();
            matcher.free();
        }
    }
} finally {
    frameResource?.free();
    engine.free();
}
