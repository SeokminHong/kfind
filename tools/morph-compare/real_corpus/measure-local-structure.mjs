import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const [wasm, provenance, fullPos, component, predicates] = process.argv.slice(2);
const { tasks } = JSON.parse(readFileSync(provenance, 'utf8'));
const caseIds = ['quoted-beam-directive', 'line-separated-directive', 'look-directive'];
const [falseQuote, separatedQuote, normalQuote] = caseIds.map(id => tasks.find(task => task.id === id).text);
const filler = '회의록에는 목록과 작성 순서가 기록되어 있다.\n';
const { Kfind } = await import(pathToFileURL(resolve(wasm, 'kfind.js')));
const initializationStart = performance.now();
const engine = Kfind.withResources({
    fullPos: readFileSync(fullPos),
    component: readFileSync(component),
    enrichedPredicates: readFileSync(predicates, 'utf8'),
});
const initializationMs = performance.now() - initializationStart;
const matcher = engine.compile('보다', { boundary: 'smart', normalization: 'canonical' });
const workloads = [];
for (const [size, block] of [[4096, filler], [131072, `${falseQuote}\n${separatedQuote}\n`]]) {
    const times = Math.floor((size - Buffer.byteLength(normalQuote)) / Buffer.byteLength(block));
    const input = block.repeat(times) + normalQuote;
    const start = performance.now();
    const first = matcher.findAt(input, 0);
    const firstMs = performance.now() - start;
    const allStart = performance.now();
    const all = matcher.findAll(input);
    const allMs = performance.now() - allStart;
    assert.deepEqual(first, all[0] ?? null);
    workloads.push({ size, bytes: Buffer.byteLength(input), sha: createHash('sha256').update(input).digest('hex'), times, hits: all.length, firstMs, allMs });
}
console.log(JSON.stringify({ initializationMs, rssKiB: process.resourceUsage().maxRSS, workloads }));
matcher.free();
engine.free();
