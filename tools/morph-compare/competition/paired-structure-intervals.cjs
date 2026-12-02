const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');

const [baseline, candidate] = process.argv.slice(2);
const groups = ['kaist-source-reserve', 'kaist-source-reserve-2', 'kaist-source-reserve-3', 'gsd-source-reserve'];
const columns = ['edge_tp', 'edge_fp', 'edge_fn', 'role_tp', 'role_fn'];

function scores(file) {
    const [header, ...lines] = readFileSync(file, 'utf8').trimEnd().split('\n');
    const keys = header.split('\t');
    const fields = columns.map(key => keys.indexOf(key));
    assert(fields.every(index => index >= 0), file);
    const values = new Map();
    for (const line of lines) {
        const cells = line.split('\t');
        if (cells[1] !== 'NFC') continue;
        assert(!values.has(cells[0]), cells[0]);
        values.set(cells[0], fields.map(index => Number(cells[index])));
    }
    return values;
}

const pairs = groups.map(group => {
    const before = scores(join(baseline, `local-structure-${group}.tsv`));
    const after = scores(join(candidate, `${group}.tsv`));
    assert.deepEqual(new Set(before.keys()), new Set(after.keys()), group);
    return [...after].map(([id, values]) => [before.get(id), values]);
});

const rate = ([tp, fp, fn, roles, missing]) => [
    200 * tp / (2 * tp + fp + fn),
    100 * roles / (roles + missing),
];
let state = 0x7c19ef52;
function pick(count) {
    state ^= state << 13;
    state ^= state >>> 17;
    state ^= state << 5;
    return Math.floor((state >>> 0) / 2 ** 32 * count);
}

function deltas(resample) {
    const totals = [columns.map(() => 0), columns.map(() => 0)];
    for (const group of pairs) {
        for (const observed of group) {
            const pair = resample ? group[pick(group.length)] : observed;
            for (const [side, values] of pair.entries()) {
                for (const [index, value] of values.entries()) totals[side][index] += value;
            }
        }
    }
    const [before, after] = totals.map(rate);
    return after.map((value, index) => value - before[index]);
}

const iterations = 10000;
const draws = Array.from({ length: iterations }, () => deltas(true));
const intervals = deltas(false).map((delta, column) => {
    const sorted = draws.map(row => row[column]).sort((a, b) => a - b);
    return {
        delta,
        lower: sorted[Math.ceil(.025 * iterations) - 1],
        upper: sorted[Math.ceil(.975 * iterations) - 1],
    };
});
console.log(JSON.stringify({ sentences: pairs.flat().length, iterations, edgeF1: intervals[0], roleRecall: intervals[1] }));
