const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');

const cases = readFileSync(join(__dirname, 'contextual-direct-quotation.tsv'), 'utf8')
    .trimEnd().split('\n').slice(1).map(line => line.split('\t'));
const [mode, input] = process.argv.slice(2);
const generated = [];
for (const [id, query, text, predicate] of cases) {
    for (const normalization of ['NFC', 'NFD']) {
        const job = {
            id: `${id}:${normalization}:false`,
            query, pos: 'verb', text: text.normalize(normalization),
        };
        generated.push({ job, predicate: predicate === '-' ? null : predicate.normalize(normalization) });
    }
}
if (mode === 'jobs') {
    for (const { job } of generated) console.log(JSON.stringify(job));
} else {
    assert.equal(mode, 'score');
    const results = readFileSync(input, 'utf8').trimEnd().split('\n').map(JSON.parse);
    assert.equal(results.length, generated.length);
    const totals = {};
    for (const [index, { job, predicate }] of generated.entries()) {
        const {id, results: hits} = results[index];
        assert.equal(id, job.id);
        const [, form] = id.split(':');
        const counts = totals[form] ??= {
            spans: 0, candidate: { tp: 0, fp: 0, tn: 0, fn: 0 },
            supported: { tp: 0, fp: 0, tn: 0, fn: 0 },
        };
        assert.equal(hits.length, 1, id);
        counts.spans++;
        const alternatives = hits[0].alternatives ?? [];
        const clauses = alternatives.flatMap(alt => alt.clauseArguments);
        const expected = (evidence) => Boolean(predicate)
            && job.text.slice(...evidence.predicate) === predicate
            && evidence.marker === (id.startsWith('indirect:') ? '다고' : '라고');
        for (const [key, evidence] of [
            ['candidate', clauses],
            ['supported', clauses.filter(clause => clause.frameSupport === 'ObservedCasesSupported')],
        ]) {
            if (predicate) {
                counts[key][evidence.some(expected) ? 'tp' : 'fn']++;
                if (evidence.some(clause => !expected(clause))) counts[key].fp++;
            } else {
                counts[key][evidence.length ? 'fp' : 'tn']++;
            }
        }
    }
    console.log(JSON.stringify(totals));
}
