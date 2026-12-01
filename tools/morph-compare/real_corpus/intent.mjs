import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';

const [wasm, fullPos, component, enrichedPredicates, fixture, profile, workload] = process.argv.slice(2);
const profiles = {
    embedded: [],
    'embedded-component': ['component'],
    'full-pos': ['fullPos'],
    'full-enriched': ['fullPos', 'enrichedPredicates'],
    'full-component': ['fullPos', 'component'],
    deployed: ['fullPos', 'enrichedPredicates', 'component'],
};
assert.ok(Object.hasOwn(profiles, profile), 'WASM FULL_POS COMPONENT PREDICATES FIXTURE PROFILE');
assert.ok(workload === undefined || workload === '--sizes', 'optional workload must be --sizes');
const {Kfind} = await import(pathToFileURL(resolve(wasm, 'kfind.js')));

const columns = ['작업', '장르', '대조', '질의', '품사', '표제어', '의도', '판정 근거', '문서'];
const [header, ...lines] = readFileSync(fixture, 'utf8').trimEnd().split('\n');
assert.deepEqual(header.split('\t'), columns);
const ids = new Set();
const spanKey = ({start, end}) => `${start}:${end}`;
const tasks = lines.map((row, index) => {
    const values = row.split('\t');
    assert.equal(values.length, columns.length, `row ${index + 2}`);
    assert.ok(values.every(Boolean), `empty field on row ${index + 2}`);
    const [id, genre, contrast, query, part, lemma, intent, evidence, document] = values;
    const [pos, taggedQuery] = part.split('|');
    assert.ok(!ids.has(id), `duplicate task ${id}`);
    ids.add(id);
    const marked = document.replaceAll('\\n', '\n');
    const spans = [];
    let text = '';
    let offset = 0;
    for (const match of marked.matchAll(/‹([^‹›⟦⟧⟪⟫]+)›|⟦([^‹›⟦⟧⟪⟫]+)⟧|⟪([^‹›⟦⟧⟪⟫]+)⟫/gu)) {
        text += marked.slice(offset, match.index);
        const start = Buffer.byteLength(text);
        const [markup, relevant, grammatical, crossing] = match;
        const surface = relevant ?? grammatical ?? crossing;
        text += surface;
        offset = match.index + markup.length;
        spans.push({
            start,
            end: Buffer.byteLength(text),
            surface,
            label: relevant ? 'relevant' : grammatical ? 'valid-competitor' : 'boundary-contrast',
        });
    }
    text += marked.slice(offset);
    assert.doesNotMatch(text, /[‹›⟦⟧⟪⟫]/u, `unbalanced markup in ${id}`);
    assert.ok(spans.length > 0, `task ${id} needs a judged location`);
    return {id, genre, contrast, query, pos, taggedQuery, lemma, intent, evidence, text, spans};
});

const paths = {fullPos, component, enrichedPredicates};
const start = performance.now();
const resources = Object.fromEntries(profiles[profile].map(name =>
    [name, readFileSync(paths[name], name === 'enrichedPredicates' ? 'utf8' : undefined)]));
const engine = Kfind.withResources(resources);
const initializationMs = performance.now() - start;
const rssBytes = process.memoryUsage().rss;

const policies = [['literal', {literal: true}]];
for (const boundary of ['smart', 'token', 'any']) {
    for (const pos of ['auto', 'explicit']) {
        policies.push([`${boundary}/${pos}`, {boundary, pos}]);
    }
}

const diagnosticsFirst = process.env.KFIND_INTENT_DIAGNOSTICS_FIRST === '1';
function measureSearch(matcher, text) {
    const order = diagnosticsFirst ? ['with', 'plain'] : ['plain', 'with'];
    const observations = {};
    for (const mode of order) {
        const before = performance.now();
        const result = mode === 'with' ? matcher.findAllWithDiagnostics(text) : matcher.findAll(text);
        observations[mode] = {result, ms: performance.now() - before};
    }
    const diagnostics = observations.with.result;
    const found = observations.plain.result;
    assert.deepEqual(found, diagnostics.matches);
    return {
        found, diagnostics, searchMs: observations.plain.ms, diagnosticMs: observations.with.ms,
    };
}

const rows = [];
for (const [policy, options] of policies) {
    for (const task of tasks) {
        const beforeCompile = performance.now();
        const {pos, ...engineOptions} = options;
        const explicit = pos === 'explicit';
        let matcher;
        try {
            matcher = engine.compile(explicit && task.taggedQuery ? task.taggedQuery : task.query, {
                ...engineOptions,
                ...(explicit && !task.taggedQuery ? {pos: task.pos} : {}),
            });
        } catch (error) {
            const expected = options.boundary === 'smart' && !resources.component
                && error instanceof Error && error.message ===
                    'failed to compile query: component resource is required for this smart query';
            if (!expected) throw error;
            rows.push({id: task.id, policy, unavailable: error.message});
            continue;
        }
        const compileMs = performance.now() - beforeCompile;
        try {
            const {found, diagnostics, searchMs, diagnosticMs} = measureSearch(matcher, task.text);
            const judged = new Map(task.spans.map(span => [spanKey(span), span.label]));
            const returned = found.map(({start, end, atoms}) => {
                const span = {
                    start: Buffer.byteLength(task.text.slice(0, start)),
                    end: Buffer.byteLength(task.text.slice(0, end)),
                };
                return {
                    ...span,
                    surface: task.text.slice(start, end),
                    label: judged.get(spanKey(span)) ?? 'unreviewed-range',
                    origins: atoms.map(atom => atom.origins),
                };
            });
            const keys = new Set(returned.map(spanKey));
            const expected = task.spans.filter(span => span.label === 'relevant');
            const falseNegatives = expected.filter(span => !keys.has(spanKey(span)));
            rows.push({
                id: task.id, policy, bytes: Buffer.byteLength(task.text), compileMs, searchMs,
                diagnosticMs, returned, falseNegatives,
                span: {
                    tp: expected.length - falseNegatives.length,
                    fp: returned.filter(span => span.label !== 'relevant').length,
                    tn: task.spans.filter(span => span.label !== 'relevant' && !keys.has(spanKey(span))).length,
                    fn: falseNegatives.length,
                },
                relevantDocument: expected.length > 0,
                returnedDocument: returned.length > 0,
                foundRelevantDocument: falseNegatives.length < expected.length,
                structuralVerificationIncomplete: diagnostics.structuralVerificationIncomplete,
            });
        } finally {
            matcher.free();
        }
    }
}
const sizes = [];
if (workload === '--sizes') {
    const filler = '현재 보고서의 버전과 승인 상태는 목록에서 확인합니다.\n';
    for (const id of ['speech', 'spacing', 'phrase']) {
        const {query, text} = tasks.find(task => task.id === id);
        const matcher = engine.compile(query, {boundary: 'smart'});
        try {
            for (const requestedBytes of [4 * 1024, 128 * 1024]) {
                for (const density of ['sparse', 'dense']) {
                    const block = density === 'dense' ? `${text}\n` : filler;
                    const copies = Math.floor((requestedBytes - Buffer.byteLength(text)) /
                        Buffer.byteLength(block));
                    const input = block.repeat(copies) + text;
                    const beforeFirst = performance.now();
                    const first = matcher.findAt(input, 0);
                    const firstMs = performance.now() - beforeFirst;
                    const {found, diagnostics, searchMs, diagnosticMs} = measureSearch(matcher, input);
                    assert.deepEqual(first, found[0] ?? null);
                    sizes.push({
                        id, requestedBytes, bytes: Buffer.byteLength(input), density,
                        hits: found.length, firstMs, allMs: searchMs, diagnosticMs,
                        structuralVerificationIncomplete: diagnostics.structuralVerificationIncomplete,
                    });
                }
            }
        } finally {
            matcher.free();
        }
    }
}
const summary = Object.fromEntries(policies.map(([policy]) => {
    const evaluated = rows.filter(row => row.policy === policy && !row.unavailable);
    const span = {tp: 0, fp: 0, tn: 0, fn: 0};
    const document = {tp: 0, fp: 0, tn: 0, fn: 0};
    const extras = {'valid-competitor': 0, 'boundary-contrast': 0, 'unreviewed-range': 0};
    for (const row of evaluated) {
        for (const key of Object.keys(span)) span[key] += row.span[key];
        const documentClass = row.returnedDocument
            ? (row.relevantDocument ? 'tp' : 'fp')
            : (row.relevantDocument ? 'fn' : 'tn');
        document[documentClass]++;
        for (const returned of row.returned) {
            if (returned.label !== 'relevant') extras[returned.label]++;
        }
    }
    return [policy, {
        evaluated: evaluated.length, unavailable: tasks.length - evaluated.length,
        span, document, extras,
        exact: evaluated.filter(row => row.span.fp === 0 && row.span.fn === 0).length,
        foundRelevantDocuments: evaluated.filter(row => row.foundRelevantDocument).length,
    }];
}));
console.log(JSON.stringify({
    profile, initializationMs, rssBytes, peakRssKiB: process.resourceUsage().maxRSS,
    tasks, rows, sizes, summary,
}));
engine.free();
