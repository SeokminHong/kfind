const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');

const [wasm, fullPos, component, predicates, frames, ...options] = process.argv.slice(2);
const checkOutput = options.includes('--verify-output-levels');
const measure = options.includes('--measure-search');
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
            const start = measure ? process.hrtime.bigint() : 0n;
            const results = frameResource
                ? matcher.findAll(text, frameResource, precision)
                : matcher.findAllWithSyntax(text, precision);
            if (measure) {
                const searchNs = Number(process.hrtime.bigint() - start);
                process.stderr.write(JSON.stringify({ id, searchNs }) + '\n');
            }
            const actual = results.map(hit => [hit.start, hit.end]);
            const smartMatches = smart.findAll(text);
            const expected = smartMatches.map(hit => [hit.start, hit.end]);
            if (!precision) {
                assert.deepEqual(actual, expected, id);
            } else {
                assert(actual.every(span => expected.some(([from, to]) => from === span[0] && to === span[1])), id);
            }
            if (checkOutput) {
                const summarize = ({ start, end, disposition, unavailable, partialSpan }) => ({
                    start, end, disposition, ...(unavailable === undefined ? {} : { unavailable }),
                    ...(partialSpan === undefined ? {} : { partialSpan }),
                });
                assert.deepEqual(
                    frameResource
                        ? matcher.findAllSummary(text, frameResource, precision)
                        : matcher.findAllSyntaxSummary(text, precision),
                    results.map(summarize),
                    id,
                );
                if (precision) {
                    const kept = new Set(results.map(hit => `${hit.start}:${hit.end}`));
                    assert.deepEqual(
                        frameResource
                            ? matcher.findAllPrecision(text, frameResource)
                            : matcher.findAllSyntaxPrecision(text),
                        smartMatches.filter(hit => kept.has(`${hit.start}:${hit.end}`)),
                        id,
                    );
                }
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
