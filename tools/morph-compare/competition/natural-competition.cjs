const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const { readFileSync } = require('node:fs');
const { basename, join } = require('node:path');

const [mode, split, earlierJobs, gsdTrain, gsdDev, kaistTrain, kaistDev, ...earlierFixtures] =
    process.argv.slice(2);
assert(['audit', 'jobs', 'gold', 'reviewed-gold'].includes(mode));
assert(['development', 'heldout'].includes(split));
const hash = input => createHash('sha256').update(input).digest('hex');
const read = path => readFileSync(path, 'utf8').trimEnd();
const old = read(earlierJobs).split('\n').map(JSON.parse);
const excludedLemmas = new Set(old.map(({ query }) => query));
const excludedText = new Set(old.flatMap(({ text }) => text.normalize('NFC').split('\n')));
const excludedIds = new Set();
for (const fixture of earlierFixtures) {
    if (basename(fixture) === 'natural-competition-reviewed.tsv') continue;
    const text = read(fixture);
    for (const [id] of text.matchAll(/\b(?:[a-z]+|[A-Z\d_]+)-s\d+\b/g)) {
        excludedIds.add(id);
    }
    for (const line of text.split('\n')) {
        const last = line.split('\t').at(-1);
        if (last?.includes(' ')) excludedText.add(last.normalize('NFC'));
    }
}
const documentOf = id => id.replace(/-s\d+$/, '');
const excludedDocuments = new Set([...excludedIds].map(documentOf));
const partition = stem => Number.parseInt(hash(`natural-competition/family/${stem}`)[0], 16) < 8
    ? 'development' : 'heldout';

const kaistTags = new Map(Object.entries({
    pvg: 'VV', paa: 'VA', px: 'VX', ncn: 'NNG', ncpa: 'NNG', ncps: 'NNG',
    nq: 'NNP', nbn: 'NNB', nbu: 'NNB', mag: 'MAG', maj: 'MAJ', mmd: 'MM', mma: 'MM',
    npd: 'NP', npp: 'NP', ep: 'EP', ef: 'EF', etn: 'ETN', etm: 'ETM',
    ecs: 'EC', ecc: 'EC', ecx: 'EC', jcs: 'JKS', jco: 'JKO', jca: 'JKB', jcm: 'JKG',
    jxt: 'JX', jxc: 'JX', jct: 'JC',
    xsv: 'XSV', xsm: 'XSA',
}));
const positions = { VV: 'verb', VA: 'adjective' };
const surfaces = new Map();
for (const [path, digest, corpus] of [
    [gsdTrain, '0bd96ceae934d1089ece599b8904b43b0074df75e41a8e07e4b72264337b39f8', 'GSD-train'],
    [gsdDev, '8f7c4e24bbf6db2b0df8007068eb2d56d5ad8a5539360589d0f15a8c17034566', 'GSD-dev'],
    [kaistTrain, '6f99de7e21b8119022831afda52643dd8ff60ea386f2679c938dd7f652725d94', 'KAIST-train'],
    [kaistDev, 'a1ce2dceee65683c2df3b0cce96c83d01e5ff67756060b998fe01d8bc8ca4faa', 'KAIST-dev'],
]) {
    const raw = readFileSync(path, 'utf8');
    assert.equal(hash(raw), digest, corpus);
    if (split === 'heldout' && !corpus.startsWith('KAIST')) continue;
    if (split === 'development' && corpus === 'KAIST-dev') continue;
    for (const block of raw.trimEnd().split('\n\n')) {
        const id = block.match(/^# sent_id = (.+)$/m)?.[1];
        const text = block.match(/^# text = (.+)$/m)?.[1]?.normalize('NFC');
        if (!id || !text || excludedIds.has(id) || excludedText.has(text)) continue;
        const document = documentOf(id);
        if (corpus.startsWith('KAIST')
            && (split === 'heldout') === excludedDocuments.has(document)) continue;
        const sentence = { id, text, corpus, document, tokens: [] };
        let cursor = 0;
        for (const line of block.split('\n')) {
            const [number, surface, analysis, , rawTags, , , relation] = line.split('\t');
            if (!/^\d+$/.test(number)) continue;
            const start = text.indexOf(surface, cursor);
            if (start < 0 || text.slice(cursor, start).trim()) {
                sentence.tokens.length = 0;
                break;
            }
            cursor = start + surface.length;
            if (!/^[가-힣]+$/.test(surface)) continue;
            let parts = analysis.split('+');
            let tags = rawTags.split('+').map(tag => kaistTags.get(tag) ?? tag);
            if (parts.length === tags.length && ['XSV', 'XSA'].includes(tags[1])) {
                const [root, suffix, ...rest] = parts;
                parts = [root + suffix, ...rest];
                tags = [tags[1] === 'XSV' ? 'VV' : 'VA', ...tags.slice(2)];
            }
            const [stem] = parts;
            const primary = tags[0];
            const predicate = positions[primary] !== undefined && tags.length > 1
                && tags.slice(1).every(tag => /^(?:EP|EF|EC|ETM|ETN)$/.test(tag))
                && /^[가-힣]+$/.test(stem)
                && stem[0].normalize('NFD')[0] === surface[0].normalize('NFD')[0];
            sentence.tokens.push({
                start, end: cursor, surface, stem, primary, tags, predicate, relation, rawTags,
            });
        }
        if (!sentence.tokens.length || text.slice(cursor).trim()) continue;
        for (const token of sentence.tokens) {
            if (!surfaces.has(token.surface)) surfaces.set(token.surface, []);
            surfaces.get(token.surface).push({ sentence, token });
        }
    }
}

function readingContrast(positive, rival) {
    if (rival.predicate) {
        if (rival.stem === positive.stem) return null;
        if (rival.primary !== positive.primary) return 'verb-adjective';
        return 'different-lemma';
    }
    if (rival.primary === 'VX') return 'auxiliary';
    if (rival.tags.length === 1 && ['MM', 'MAG', 'MAJ'].includes(rival.primary)) return 'modifier';
    if (!rival.tags.every(tag => /^(?:NNG|NNP|NNB|NP|J[A-Z]+)$/.test(tag))) return null;
    if (rival.primary === 'NNB') return 'dependent-noun';
    if (['NNG', 'NNP', 'NP'].includes(rival.primary)) return 'nominal';
    return null;
}

const seed = 'kfind-natural-competition-r2.18';
const groups = new Map();
for (const [surface, observations] of surfaces) {
    const viable = observations.filter(({ token }) =>
        !(token.predicate || token.primary === 'VX')
        || (!excludedLemmas.has(`${token.stem}다`) && partition(token.stem) === split));
    const ranked = viable.map(observation => ({
        ...observation,
        rank: hash(`${seed}/${observation.sentence.id}/${observation.token.start}`),
    })).sort((a, b) => a.rank.localeCompare(b.rank));
    const emitted = new Set();
    for (const positive of ranked.filter(({ token }) => token.predicate)) {
        const { stem, primary } = positive.token;
        for (const rival of ranked) {
            if (rival.sentence.id === positive.sentence.id || rival.sentence.text === positive.sentence.text) continue;
            const category = readingContrast(positive.token, rival.token);
            const key = `${stem}/${primary}/${category}`;
            if (!category || emitted.has(key)) continue;
            emitted.add(key);
            if (!groups.has(category)) groups.set(category, []);
            groups.get(category).push({ positive, rival, category,
                rank: hash(`${seed}/${surface}/${key}/${positive.rank}/${rival.rank}`) });
        }
    }
}

for (const candidates of groups.values()) candidates.sort((a, b) => a.rank.localeCompare(b.rank));
const chosen = [];
const families = new Map();
const sentences = new Set();
while (chosen.length < 100) {
    const before = chosen.length;
    for (const category of [...groups.keys()].sort()) {
        if (chosen.length === 100) break;
        const candidates = groups.get(category);
        while (candidates.length) {
            const candidate = candidates.shift();
            const { positive, rival } = candidate;
            const family = positive.token.stem;
            if ((families.get(family) ?? 0) >= 4
                || sentences.has(positive.sentence.text) || sentences.has(rival.sentence.text)) continue;
            families.set(family, (families.get(family) ?? 0) + 1);
            sentences.add(positive.sentence.text);
            sentences.add(rival.sentence.text);
            chosen.push(candidate);
            break;
        }
    }
    if (chosen.length === before) break;
}
if (split === 'development') assert.equal(chosen.length, 100);
else assert(chosen.length > 0);

const review = new Map();
if (mode === 'reviewed-gold') {
    const rows = read(join(__dirname, 'natural-competition-reviewed.tsv')).split('\n').slice(1);
    for (const row of rows) {
        const [set, index, side, id, label, reason] = row.split('\t');
        if (set !== split) continue;
        assert(['positive', 'rival'].includes(side) && ['allowed', 'relevant'].includes(label) && reason);
        review.set(`${index}/${side}/${id}`, label);
    }
}
for (const [index, { positive, rival, category }] of chosen.entries()) {
    const query = positive.token.stem + '다';
    const pos = positions[positive.token.primary];
    const first = positive.sentence.text;
    const text = first + '\n' + rival.sentence.text;
    const span = (token, offset) => [token.start + offset, token.end + offset];
    const positiveKey = `${index}/positive/${positive.sentence.id}`;
    const rivalKey = `${index}/rival/${rival.sentence.id}`;
    const sameAuxiliary = mode === 'reviewed-gold' && category === 'auxiliary'
        && rival.token.stem === positive.token.stem;
    const gold = [positive.sentence, rival.sentence].flatMap((sentence, part) =>
        sentence.tokens.flatMap(token => {
            const offset = part === 0 ? 0 : first.length + 1;
            if (token === rival.token) {
                return [[...span(token, offset), review.get(rivalKey) ?? (sameAuxiliary ? 'allowed' : 'negative')]];
            }
            if (token === positive.token && review.has(positiveKey)) {
                return [[...span(token, offset), review.get(positiveKey)]];
            }
            if (token.predicate && token.stem === positive.token.stem
                && token.primary === positive.token.primary) return [[...span(token, offset), 'relevant']];
            return [];
        }));
    review.delete(positiveKey);
    review.delete(rivalKey);
    if (mode === 'audit') {
        const source = ({ sentence: { tokens, ...sentence }, token }) => ({ ...sentence, token });
        console.log(JSON.stringify({ index, query, pos, category, positive: source(positive), rival: source(rival) }));
        continue;
    }
    for (const explicit of [true, false]) for (const precision of [false, true]) {
        const id = `competition-${split}-${explicit ? 'pos' : 'auto'}/${index}:NFC:${precision}`;
        console.log(JSON.stringify(mode === 'jobs'
            ? { id, query, ...(explicit && { pos }), text, precision }
            : { id, gold }));
    }
}
assert.equal(review.size, 0, 'every manual review must reference a selected source');
