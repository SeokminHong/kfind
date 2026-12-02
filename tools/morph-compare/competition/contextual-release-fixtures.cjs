const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');

const [output, fixture, sourcePath, previousPath] = process.argv.slice(2);
assert(['jobs', 'gold'].includes(output) && ['frames', 'nsmc'].includes(fixture),
    'usage: contextual-release-fixtures.cjs jobs|gold frames|nsmc [NSMC_TEST PREVIOUS_MOVIE_JOBS]');

const readLines = path => readFileSync(path, 'utf8').trimEnd().split('\n');
const forms = ['NFC', 'NFD'];

function emit(id, query, pos, text, form, label, start, end) {
    for (const precision of [false, true]) {
        const key = `${id}:${form}:${precision}`;
        const row = output === 'jobs'
            ? { id: key, query, pos, text, precision }
            : { id: key, gold: [[start, end, label]] };
        console.log(JSON.stringify(row));
    }
}

if (fixture === 'frames') {
    for (const name of ['pos-reserve', 'scope-lexical-reserve']) {
        const [header, ...rows] = readLines(join(__dirname, name + '.tsv'));
        assert.equal(header, 'id\tsplit\tordinal\tgold\tcompetitor\targuments\ttext');
        for (const row of rows) {
            const [id, , ordinal, relevant, negative, , raw] = row.split('\t');
            for (const form of forms) {
                const text = raw.normalize(form);
                const token = [...text.matchAll(/[\p{L}\p{N}\p{M}_]+/gu)][Number(ordinal) - 1];
                assert(token, id);
                for (const [tagged, label] of [[relevant, 'relevant'], [negative, 'negative']]) {
                    const [tag, query] = tagged.split(':');
                    assert(['VV', 'VA'].includes(tag), tagged);
                    const pos = tag === 'VV' ? 'verb' : 'adjective';
                    emit(`${name}/${id}/${tagged}`, query, pos, text, form, label,
                        token.index, token.index + token[0].length);
                }
            }
        }
    }
} else {
    const historical = readLines(previousPath).map(JSON.parse);
    const excludedIds = new Set(historical.map(row => row.id.split('/')[1].split(':')[0]));
    const excludedQueries = new Set(historical.map(row => row.query));
    const source = new Map(readLines(sourcePath).slice(1).map(line => {
        const [id, text] = line.split('\t');
        return [id, text];
    }));
    const [header, ...annotations] = readLines(join(__dirname, 'contextual-release-reserve.tsv'));
    assert.equal(header, 'source_id\tquery\tmarker\tlabel');
    for (const row of annotations) {
        const [id, query, marker, label] = row.split('\t');
        assert(!excludedIds.has(id) && !excludedQueries.has(query), row);
        assert(['relevant', 'negative'].includes(label), row);
        const raw = source.get(id);
        assert(raw?.includes(marker), row);
        for (const form of forms) {
            const text = raw.normalize(form);
            const start = text.indexOf(marker.normalize(form));
            const target = label === 'relevant' ? marker[0] : marker.split(' ')[0];
            emit(`nsmc-reserve/${query}/${id}`, query, 'verb', text, form, label,
                start, start + target.normalize(form).length);
        }
    }
}
