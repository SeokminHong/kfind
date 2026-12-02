const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');

const [jobsPath, resultsPath] = process.argv.slice(2);
const read = path => readFileSync(path, 'utf8').trimEnd().split('\n').map(JSON.parse);
const jobs = read(jobsPath);
const outcomes = read(resultsPath);
const counts = new Map();
assert.equal(outcomes.length, jobs.length);

for (const [index, { id, text, expected }] of jobs.entries()) {
    assert.equal(outcomes[index].id, id);
    const group = id.split('/')[0];
    if (!counts.has(group)) {
        counts.set(group, { total: 0, matched: 0, partial: 0, head: 0, coversLeft: 0, exactLeft: 0 });
    }
    const count = counts.get(group);
    count.total++;
    const utf8 = offset => Buffer.byteLength(text.slice(0, offset));
    const [start, end] = expected.target.map(utf8);
    const [headStart, headEnd] = expected.head.map(utf8);
    const hit = outcomes[index].results.find(hit => hit.start === start && hit.end === end);
    if (!hit) continue;
    count.matched++;
    count.partial += Boolean(hit.partialSpan);
    const clauses = (hit.alternatives ?? []).flatMap(alt => alt.relativeClauses).filter(clause =>
        clause.head[0] === headStart && clause.head[1] === headEnd);
    count.head += clauses.length > 0;
    count.coversLeft += clauses.some(clause => clause.span[0] <= utf8(expected.left));
    count.exactLeft += clauses.some(clause => clause.span[0] === utf8(expected.left));
}
console.log(JSON.stringify(Object.fromEntries(counts), null, 2));
