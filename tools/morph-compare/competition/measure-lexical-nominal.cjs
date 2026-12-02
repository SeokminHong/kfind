const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');
const { performance } = require('node:perf_hooks');

const [binding, fullPosPath, componentPath, metadata, movieJobs, nsmcTest, mode] = process.argv.slice(2);
if (!nsmcTest || !['quality', 'performance'].includes(mode)) {
    throw new Error('사용법: measure-lexical-nominal.cjs WASM FULL_POS COMPONENT PREDICATES MOVIE_JOBS NSMC_TEST quality|performance');
}
const { Kfind } = require(resolve(binding, 'kfind.js'));
const parsedJobs = readFileSync(movieJobs, 'utf8')
    .trimEnd().split('\n').map(JSON.parse);
const independent = readFileSync(nsmcTest, 'utf8')
    .trimEnd().split('\n').slice(1).flatMap(line => {
        const [id, text] = line.split('\t');
        return [['울다', '울음'], ['얼다', '얼음']].filter(([, noun]) => text.includes(noun))
            .flatMap(([query]) => [undefined, 'verb'].map(pos => ({
                id: `nsmc-test/${id}:${pos ?? 'auto'}`, text, query, pos,
            })));
    });
const comparison = parsedJobs.filter(job => job.id.endsWith(':NFC:false'));
const fullPos = readFileSync(fullPosPath);
const component = readFileSync(componentPath);
const enrichedPredicates = readFileSync(metadata, 'utf8');
const started = performance.now();
const engine = Kfind.withResources({ fullPos, component, enrichedPredicates });
const init = performance.now() - started;

function run(jobs, expand, form) {
    const latencies = [];
    const matches = [];
    const start = performance.now();
    for (const job of jobs) {
        const text = form === 'NFD' ? job.text.normalize('NFD') : job.text;
        const queryStart = performance.now();
        using matcher = engine.compile(job.query, { pos: job.pos ?? undefined, expand, normalization: 'canonical' });
        const diagnostics = mode === 'quality' ? matcher.findAllWithDiagnostics(text) : null;
        const hits = diagnostics?.matches ?? matcher.findAll(text);
        latencies.push(performance.now() - queryStart);
        if (mode === 'quality') {
            matches.push({ id: job.id, query: job.query, incomplete: diagnostics.structuralVerificationIncomplete,
                spans: hits.map(({start, end}) => [
                text.slice(0, start).normalize('NFC').length,
                text.slice(0, end).normalize('NFC').length,
                text.slice(start, end).normalize('NFC'),
            ]) });
        }
    }
    const elapsed = performance.now() - start;
    latencies.sort((a, b) => a - b);
    return { count: jobs.length, throughput: jobs.length / (elapsed / 1000),
        p95: latencies[Math.ceil(latencies.length * 0.95) - 1], matches };
}

try {
    if (mode === 'quality') {
        const jobs = {movie: comparison, independent};
        const quality = {};
        for (const [name, rows] of Object.entries(jobs)) {
            for (const expand of ['inflection', 'derivation']) {
                const nfc = run(rows, expand, 'NFC').matches;
                const nfd = run(rows, expand, 'NFD').matches;
                quality[`${name}/${expand}`] = { nfc, nfd };
            }
        }
        console.log(JSON.stringify(quality));
    } else {
        console.log(JSON.stringify({ init,
            inflection: run(comparison, 'inflection', 'NFC'),
            derivation: run([...comparison, ...independent], 'derivation', 'NFC'),
            maxRSS: process.resourceUsage().maxRSS,
        }));
    }
} finally {
    engine.free();
}
