const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');

const [core, contextual, fullPos, component, predicates] = process.argv.slice(2);
const bindings = [core, contextual].map(directory => require(resolve(directory, 'kfind.js')));
const resources = {
    fullPos: readFileSync(fullPos),
    component: readFileSync(component),
    enrichedPredicates: readFileSync(predicates, 'utf8'),
};
const engines = bindings.map(({ Kfind }) => Kfind.withResources(resources));
try {
    let compared = 0;
    for (const line of readFileSync(0, 'utf8').trimEnd().split('\n')) {
        const { id, query, pos, text } = JSON.parse(line);
        const results = engines.map(engine => {
            const matcher = engine.compile(query, { pos, normalization: 'canonical' });
            try {
                return matcher.findAll(text);
            } finally {
                matcher.free();
            }
        });
        assert.deepEqual(results[0], results[1], id);
        compared++;
    }
    console.log(JSON.stringify({ compared }));
} finally {
    engines.forEach(engine => engine.free());
}
