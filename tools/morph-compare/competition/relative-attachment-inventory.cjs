const { readFileSync } = require('node:fs');
const [file, mode = 'nominal', output = 'tsv'] = process.argv.slice(2);
for (const block of readFileSync(file, 'utf8').trimEnd().split('\n\n')) {
    const id = block.match(/^# sent_id = (.+)$/m)?.[1];
    const text = block.match(/^# text = (.+)$/m)?.[1];
    if (!id || !text) continue;
    const tokens = block.split('\n').map(line => line.split('\t')).filter(([id]) => /^\d+$/.test(id));
    let cursor = 0;
    const offsets = new Map();
    for (const [number, surface] of tokens) {
        const start = text.indexOf(surface, cursor);
        if (start < 0 || text.slice(cursor, start).trim()) break;
        cursor = start + surface.length;
        offsets.set(number, [start, cursor]);
    }
    const emit = (left, predicate, head) => {
        if (output === 'jobs') {
            if (offsets.size !== tokens.length || text.slice(cursor).trim()) return;
            const query = tokens.find(([i]) => i === predicate)[1];
            const jobId = `${mode}/${id}/${left}:${predicate}:${head}`;
            const range = offsets.get(predicate);
            console.log(JSON.stringify({
                id: jobId, query, pos: 'literal', text, expected: {
                    target: range, left: offsets.get(left)[0], head: offsets.get(head),
                },
            }));
        } else {
            console.log([id, left, predicate, head, text].join('\t'));
        }
    };
    for (const token of tokens) {
        const [i, , , , xpos, , head] = token;
        if (!/(?:ETM|etm)$/.test(xpos) || Number(head) !== Number(i) + 1) continue;
        const noun = tokens.find(([j]) => j === head);
        if (!noun || !/(?:JKB|jca)$/.test(noun[4])) continue;
        for (const [j, , , , tags, , governor] of tokens) {
            if (!/(?:JKO|JKS|jco|jcs)$/.test(tags) || governor !== i) continue;
            if (mode === 'adverb') {
                if (Number(j) + 2 !== Number(i)) continue;
                const adverb = tokens.find(([m, , , , tags, , n]) =>
                    n === i && Number(m) === Number(j) + 1 && /^(?:MAG|mag)$/.test(tags));
                if (adverb) emit(j, i, head);
                continue;
            }
            if (Number(j) + 1 !== Number(i)) continue;
            const mod = tokens.find(([m, , , , tags, , n]) =>
                n === j && Number(m) + 1 === Number(j)
                    && /(?:JKG|MM|jcm|mmd)$/.test(tags));
            if (mod) emit(mod[0], i, head);
        }
    }
}
