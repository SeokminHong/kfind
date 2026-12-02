const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');

const [jobsPath, sourcePath, goldPath, observedPath, timingPath] = process.argv.slice(2);
const read = path => readFileSync(path, 'utf8').trimEnd().split('\n').map(JSON.parse);
const jobs = read(jobsPath);
const sources = new Map(read(sourcePath).map(row => [row.index, row.source]));
const gold = new Map(read(goldPath).map(row => [row.id, row.gold]));
const observed = new Map(read(observedPath).map(row => [row.id, row.results]));
const timings = new Map(timingPath ? read(timingPath).map(row => [row.id, row.searchNs]) : []);

for (const { id, query, pos, text } of jobs.filter(job => job.id.endsWith(':NFC:false'))) {
    const task = Number(id.split(':')[0].split('/').at(-1));
    const source = sources.get(task);
    assert.equal(source.map(sentence => sentence.text).join('\n').normalize('NFC'), text, id);
    const precision = observed.get(id.replace(/false$/, 'true'));
    for (const hit of observed.get(id)) {
        const { start, end, alternatives = [], unavailable, disposition } = hit;
        let offset = 0;
        const sentence = source.find(({ text }) => {
            const length = text.normalize('NFC').length;
            if (start >= offset && end <= offset + length) return true;
            offset += length + 1;
            return false;
        });
        assert(sentence, `${id}: ${start}..${end}`);
        const normalized = sentence.text.normalize('NFC');
        const label = gold.get(id).find(([from, to]) => from === start && to === end)?.[2];
        const known = alternatives.filter(alternative => alternative.predicate !== null);
        console.log(JSON.stringify({
            id, query, pos, source: sentence.id, sentence: normalized,
            sentenceBytes: Buffer.byteLength(normalized),
            sentenceScalars: Array.from(normalized).length,
            sourceStart: start - offset,
            sourceEnd: end - offset,
            span: [start, end],
            surface: text.slice(start, end),
            label: label ?? 'unjudged',
            taskSearchNs: timings.get(id),
            unavailable,
            pathsObserved: alternatives.length > 0,
            queryIdentities: known.filter(alternative => alternative.supportsQueryOrigin)
                .map(alternative => alternative.predicate),
            rivalIdentities: known.filter(alternative => alternative.supportsQueryOrigin === false)
                .map(alternative => alternative.predicate),
            alternatives,
            disposition,
            retained: precision.some(other => other.start === start && other.end === end),
        }));
    }
}
