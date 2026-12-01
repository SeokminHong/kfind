import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';

function digest(text) {
    return createHash('sha256').update(text).digest('hex');
}

function generate() {
    const cases = [
        ['short-noun', 'n:안', '관리자는 자료함 안을 확인했다. 문서는 아직 안 가져왔다.'],
        ['short-verb', 'v:가다', '지수는 먼저 도서관에 간다. 민수는 주방에서 깨를 간다.'],
        ['stem-competition', 'v:걷다', '출근길에 공원을 걸었다. 현관에 우산을 걸었다.'],
        ['clause', 'v:택하다', '어느 방법을 택하는가에 따라 결과가 달라진다. 다른 방법을 택했다.'],
        ['auxiliary', 'v:읽다', '내가 줄 책을 읽어는 보았니? 먼저 받은 편지도 읽었다.'],
        ['compound-query', 'n:결과 v:확인하다', '작업 결과를 확인한다. 결과는 내일 정리한다.'],
    ];
    const filler = '현재 보고서의 버전과 승인 상태는 목록에서 확인합니다.\n';
    return cases.flatMap(([id, query, line]) =>
        [4 * 1024, 128 * 1024].flatMap(size => ['sparse', 'dense'].map(density => {
            const block = density === 'dense' ? `${line}\n` : filler;
            const copies = Math.floor((size - Buffer.byteLength(line)) / Buffer.byteLength(block));
            return {id: `${id}/${size}/${density}`, query, text: block.repeat(copies) + line};
        })));
}

function byteOffsets(text) {
    const offsets = new Map();
    let scalarOffset = 0;
    let byteOffset = 0;
    for (const scalar of text) {
        offsets.set(scalarOffset, byteOffset);
        scalarOffset += scalar.length;
        byteOffset += Buffer.byteLength(scalar);
    }
    offsets.set(scalarOffset, byteOffset);
    return offsets;
}

async function measure([fixture, wasm, fullPos, component, enrichedPredicates]) {
    assert.ok(fixture && wasm && fullPos && component && enrichedPredicates);
    const workloads = JSON.parse(readFileSync(fixture, 'utf8'));
    const {Kfind} = await import(pathToFileURL(resolve(wasm, 'kfind.js')));
    const start = performance.now();
    const engine = Kfind.withResources({
        fullPos: readFileSync(fullPos),
        component: readFileSync(component),
        enrichedPredicates: readFileSync(enrichedPredicates, 'utf8'),
    });
    const initialization_ms = performance.now() - start;
    const observations = [];
    try {
        for (const {id, query, text} of workloads) {
            const beforeCompile = performance.now();
            const matcher = engine.compile(query, {boundary: 'smart', normalization: 'canonical'});
            const compile_ms = performance.now() - beforeCompile;
            try {
                const beforeFirst = performance.now();
                const first = matcher.findAt(text, 0);
                const first_hit_ms = performance.now() - beforeFirst;
                const beforeFull = performance.now();
                const found = matcher.findAll(text);
                const first_full_ms = performance.now() - beforeFull;
                assert.deepEqual(first, found[0] ?? null, id);
                const full_ms = [];
                for (let run = 0; run < 21; run++) {
                    const start = performance.now();
                    const repeated = matcher.findAll(text);
                    full_ms.push(performance.now() - start);
                    assert.deepEqual(repeated, found, id);
                }
                const offsets = byteOffsets(text);
                const ranges = found.map(({start, end}) => [offsets.get(start), offsets.get(end)]);
                assert.ok(ranges.every(pair => pair.every(Number.isInteger)), id);
                observations.push({
                    id, bytes: Buffer.byteLength(text), text_sha256: digest(text), compile_ms,
                    first_hit_ms, first_full_ms, full_ms, hits: ranges.length,
                    ranges_sha256: digest(JSON.stringify(ranges)),
                });
            } finally {
                matcher.free();
            }
        }
    } finally {
        engine.free();
    }
    return {initialization_ms, observations};
}

const args = process.argv.slice(2);
console.log(JSON.stringify(args[0] === '--generate' ? generate() : await measure(args)));
