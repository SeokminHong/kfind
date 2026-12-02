const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const { readFileSync } = require('node:fs');

const [source, ...previous] = process.argv.slice(2);
assert(source && previous.length, 'usage: contextual-marked-nominalization.cjs CONLLU PREVIOUS_TSV...');
const raw = readFileSync(source, 'utf8');
const sha256 = value => createHash('sha256').update(value).digest('hex');
assert.equal(sha256(raw), '6f99de7e21b8119022831afda52643dd8ff60ea386f2679c938dd7f652725d94');

const documentOf = id => id.replace(/-s\d+$/, '');
const familyOf = lemma => lemma.replace(/(?:시키다|하다|되다)$/, '');
const seenFamilies = new Set();
const seenDocuments = new Set();
for (const file of previous) {
    for (const line of readFileSync(file, 'utf8').trimEnd().split('\n')) {
        const [id, query] = line.split('\t');
        if (!/-s\d+$/.test(id) || !query?.endsWith('다')) continue;
        seenDocuments.add(documentOf(id));
        seenFamilies.add(familyOf(query));
    }
}

const positive = new Map();
const negative = new Map();
const add = (table, key, value) => {
    if (!table.has(key)) table.set(key, []);
    table.get(key).push(value);
};
for (const sentence of raw.split('\n\n')) {
    const id = sentence.match(/^# sent_id = (.+)$/m)?.[1];
    const text = sentence.match(/^# text = (.+)$/m)?.[1];
    if (!id || !text || seenDocuments.has(documentOf(id))) continue;
    const tokens = sentence.split('\n').filter(line => /^\d+\t/.test(line)).map(line => line.split('\t'));
    let end = 0;
    for (const token of tokens) {
        const [number, word, lemma, , xpos, , head, , , misc] = token;
        const start = text.indexOf(word, end);
        if (start < 0 || text.slice(end, start).trim()) break;
        end = start + word.length;
        const tags = xpos.split('+');
        const analysis = (misc.match(/(?:^|\|)OrigLemma=([^|]+)/)?.[1] ?? lemma).split('+');
        if (analysis.length !== tags.length) continue;
        const last = tags.length - 1;
        if (!['jcs', 'jco', 'jca'].includes(tags[last]) || !word.endsWith(analysis[last])) continue;
        const stem = word.slice(0, -analysis[last].length);
        if (!/^[가-힣]+$/.test(stem)) continue;
        const parent = tokens.find(token => token[0] === head);
        const entry = { id, word, start, end, text };
        if (tags.length === 3 && ['pvg', 'paa'].includes(tags[0]) && tags[1] === 'etn'
            && /^[가-힣]+$/.test(analysis[0])) {
            const query = analysis[0] + '다';
            if (seenFamilies.has(familyOf(query))) continue;
            const hasInternalCase = tokens.some(token => token[6] === number
                && /^(?:nsubj|obj)(?::|$)/.test(token[7])
                && /(?:^|\+)j(?:co|cs)$/.test(token[4]));
            if (!hasInternalCase || !parent || !/^(?:paa|pvg)(?:\+|$)/.test(parent[4])) continue;
            add(positive, stem, {
                ...entry, query, pos: tags[0] === 'paa' ? 'adjective' : 'verb',
            });
        }
        if (tags.length === 2 && tags[0] === 'ncn' && tokens.some(token => token[6] === number
            && (/(?:^|\+)etm$/.test(token[4]) || /^(?:mma|mmd)$/.test(token[4])))) {
            add(negative, stem, entry);
        }
    }
}

console.log('id\tquery\tpos\tmarked');
for (const [stem, positives] of positive) {
    const negatives = negative.get(stem) ?? [];
    if (negatives.length === 0) continue;
    const [{ query, pos }] = positives;
    assert(positives.every(other => other.query === query && other.pos === pos));
    const sentences = new Map();
    for (const [rows, open, close] of [[positives, '‹', '›'], [negatives, '⟪', '⟫']]) {
        for (const row of rows) add(sentences, row.id, { ...row, open, close });
    }
    for (const [id, rows] of sentences) {
        const text = rows[0].text;
        let marked = '';
        let end = 0;
        for (const row of rows.sort((a, b) => a.start - b.start)) {
            assert(row.start >= end && row.text === text);
            marked += text.slice(end, row.start) + row.open + row.word + row.close;
            end = row.end;
        }
        marked += text.slice(end);
        console.log([`marked-nominalization-pos/${id}`, query, pos, marked].join('\t'));
        console.log([`marked-nominalization-auto/${id}`, query, '', marked].join('\t'));
    }
}
