const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');

const [input, wasm, fullPos, component, predicates, frames, mode, query] = process.argv.slice(2);
const text = readFileSync(input, 'utf8');
assert.equal(typeof global.gc, 'function', 'run with node --expose-gc');
let memory;
const standardInstance = WebAssembly.Instance;
// Measure the packaged module's memory without adding a public binding export.
WebAssembly.Instance = new Proxy(standardInstance, {
    construct(target, args, receiver) {
        const instance = Reflect.construct(target, args, receiver);
        memory = instance.exports.memory;
        return instance;
    },
});
let bindings;
try {
    bindings = require(resolve(wasm, 'kfind.js'));
} finally {
    WebAssembly.Instance = standardInstance;
}
assert(memory instanceof WebAssembly.Memory);
const engine = bindings.Kfind.withResources({
    fullPos: readFileSync(fullPos),
    component: readFileSync(component),
    enrichedPredicates: readFileSync(predicates, 'utf8'),
});
const options = { normalization: 'canonical' };
const matcher = mode === 'smart' ? engine.compile(query, options) : engine.compileContextual(query, options);
const resource = mode === 'smart' || mode === 'syntax'
    ? undefined : new bindings.PredicateFrameResource(readFileSync(frames));
const run = {
    smart: () => matcher.findAll(text),
    syntax: () => matcher.findAllWithSyntax(text),
    evidence: () => matcher.findAll(text, resource, false),
    precision: () => matcher.findAll(text, resource, true),
    summary: () => matcher.findAllSummary(text, resource, true),
    'match-only': () => matcher.findAllPrecision(text, resource),
}[mode];
assert.equal(typeof run, 'function');
const memorySnapshot = () => {
    global.gc();
    const { rss, heapUsed } = process.memoryUsage();
    return { rss, heapUsed, wasm: memory.buffer.byteLength };
};
const ready = memorySnapshot();
const results = run();
const retained = memorySnapshot();
const serialization = [];
let serializedBytes = 0;
for (let index = 0; index < 6; index++) {
    const start = performance.now();
    const serialized = JSON.stringify(results);
    const elapsed = performance.now() - start;
    serializedBytes = Buffer.byteLength(serialized);
    if (index) serialization.push(elapsed);
}
console.log(JSON.stringify({ mode, count: results.length, serializedBytes, serialization, ready, retained }));
matcher.free();
resource?.free();
engine.free();
