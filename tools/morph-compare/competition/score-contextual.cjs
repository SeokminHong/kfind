const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');

const [jobsPath, nativePath, wasmPath, goldPath] = process.argv.slice(2);
const read = path => readFileSync(path, 'utf8').trimEnd().split('\n').map(JSON.parse);
const jobs = read(jobsPath);
const native = read(nativePath);
const wasm = read(wasmPath);
const gold = new Map(goldPath ? read(goldPath).map(row => [row.id, row.gold]) : []);
const metrics = new Map();
const reasons = Object.create(null);
assert.equal(jobs.length, native.length);
assert.equal(jobs.length, wasm.length);
for (const [index, job] of jobs.entries()) {
    const raw = Buffer.from(job.text);
    const unit = position => raw.subarray(0, position).toString('utf8').length;
    const pair = span => span.map(unit);
    assert.equal(native[index].id, job.id);
    assert.equal(wasm[index].id, job.id);
    const hits = native[index].results.map(({ start, end, alternatives, partialSpan, construction, ...rest }) => ({
        start: unit(start),
        end: unit(end),
        ...rest,
        ...(partialSpan && { partialSpan: pair(partialSpan) }),
        ...(construction && { construction: {
            ...construction,
            anchor: pair(construction.anchor),
            analyzed: pair(construction.analyzed),
        } }),
        ...(alternatives && {
            alternatives: alternatives.map(alt => ({
                ...alt,
                subjects: alt.subjects.map(pair),
                objects: alt.objects.map(pair),
                relativeClauses: alt.relativeClauses.map(clause => ({
                    ...clause, span: pair(clause.span), head: pair(clause.head),
                })),
                ...(alt.compoundPredicates && {
                    compoundPredicates: alt.compoundPredicates.map(compound => ({
                        ...compound,
                        host: pair(compound.host), auxiliary: pair(compound.auxiliary),
                    })),
                }),
                ...(alt.clauseArguments && {
                    clauseArguments: alt.clauseArguments.map(argument => ({
                        ...argument, predicate: pair(argument.predicate),
                    })),
                }),
            })),
        }),
    }));
    assert.deepEqual(hits, wasm[index].results, job.id);

    const [groupId, normalization] = job.id.split(/:(?=NFC:|NFD:|true$|false$)/);
    if (!job.precision) {
        for (const hit of hits.filter(hit => hit.unavailable)) {
            const category = normalization + '/' + hit.unavailable.split(' {')[0];
            reasons[category] = (reasons[category] ?? 0) + 1;
        }
    }
    const expected = gold.get(job.id) ?? (normalization === 'NFC' ? gold.get(groupId) : undefined);
    if (!expected) continue;
    const bucket = [groupId.includes('/') ? groupId.split('/')[0] : 'reserve',
        normalization, job.precision ? 'precision' : 'evidence'].join('/');
    const value = metrics.get(bucket) ?? {
        tp: 0, fp: 0, tn: 0, fn: 0, allowed: 0, unjudged: 0,
        hits: 0, identities: 0, queryIdentities: 0, competingIdentities: 0, frameSupport: 0,
    };
    metrics.set(bucket, value);
    for (const [start, end, label] of expected) {
        const found = hits.some(hit => hit.start === start && hit.end === end);
        if (label === 'relevant') value[found ? 'tp' : 'fn']++;
        else if (label === 'negative') value[found ? 'fp' : 'tn']++;
        else if (label === 'allowed' && found) value.allowed++;
    }
    value.unjudged += hits.filter(hit => !expected.some(([a, b]) => hit.start === a && hit.end === b)).length;
    for (const hit of hits) {
        value.hits++;
        const alternatives = hit.alternatives ?? [];
        value.identities += alternatives.some(alt => alt.predicate !== null);
        value.queryIdentities += alternatives.some(alt => alt.supportsQueryOrigin);
        value.competingIdentities += alternatives.some(alt => alt.supportsQueryOrigin === false);
        value.frameSupport += alternatives.some(alt => alt.frameSupport === 'ObservedCasesSupported');
    }
}
console.log(JSON.stringify({ parity: jobs.length, unavailable: reasons, metrics: Object.fromEntries(metrics) }, null, 2));
