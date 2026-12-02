const { createHash } = require('node:crypto');
const { readFileSync } = require('node:fs');
const assert = require('node:assert/strict');

const [test, train] = process.argv.slice(2);
assert(test && train, 'usage: contextual-review-inventory.cjs TEST_TSV TRAIN_TSV');
const hash = value => createHash('sha256').update(value).digest('hex');
const documents = new Map();
for (const [file, digest] of [
    [test, '8ac9f64052f11dbf6ae0acb5e038f03d90a76f0eda7820cfb3a92d02edfcebda'],
    [train, 'e03b7d14e9e41be8d464a28057cd25d7396c53e67aa7fd5f7e552c59b0ee2940'],
]) {
    const raw = readFileSync(file, 'utf8');
    assert.equal(hash(raw), digest);
    for (const row of raw.trimEnd().split('\n').slice(1)) {
        const [id, text] = row.split('\t');
        if (text?.trim()) documents.set(id, text.normalize('NFC'));
    }
}

const patterns = [
    ['adverb', '늘다', 'verb', 'negative', /(?:^|\s)(?<target>늘) (?=[가-힣]+(?:다|요|지|죠|네|음|군)[.?!…]*\s*$)/du],
    ['adverb', '늘다', 'verb', 'positive', /(?:실력|수|속도|돈|횟수|경험|재산|연기력)[이가] (?<target>느는|늘었다|늘고|늘었[다어요]+|늘면|늘어)(?![가-힣])/du],
    ['adverb', '싣다', 'verb', 'negative', /(?:^|[.?!]\s*)\s*(?<target>실은)(?![가-힣])/du],
    ['adverb', '싣다', 'verb', 'positive', /(?:책|짐|차|의미|메시지|마음|감정)[가-힣]*\s+(?<target>실은|실었다|싣고)(?![가-힣])/du],
    ['adnominal', '치르다', 'verb', 'negative', /(?:^|\s)(?<target>치를) 떨/du],
    ['adnominal', '치르다', 'verb', 'positive', /(?:대가|댓가|시험|행사|잔치)[가-힣]*\s+(?<target>치를) /du],
    ['adnominal', '막다', 'verb', 'negative', /(?:^|\s)(?<target>막을) (?:내리|내려|내렸|올리|올려|올렸|열었)/du],
    ['adnominal', '막다', 'verb', 'positive', /(?:[가-힣]+[를을]) (?<target>막을) (?:수|방법|사람|길)(?![가-힣])/du],
    ['adnominal', '빚다', 'verb', 'negative', /(?:^|\s)(?<target>빚을) (?:갚|졌|지게|진)/du],
    ['adnominal', '빚다', 'verb', 'positive', /(?:송편|만두|도자기|사태|논란)[가-힣]*\s+(?<target>빚을) /du],
    ['adnominal', '담다', 'verb', 'negative', /(?:^|\s)(?<target>담을) (?:쌓|허물|넘|넘었)/du],
    ['adnominal', '담다', 'verb', 'positive', /(?:영화|이야기|마음|장면|진실)[가-힣]*\s+(?<target>담을) /du],
    ['determiner', '다르다', 'adjective', 'ambiguous', /(?:또|전혀|아주) (?<target>다른) (?:영화|장르|이야기|느낌|작품|사람)[가-힣]*/du],
    ['determiner', '다르다', 'adjective', 'positive', /(?:내용|분위기|결말|연기|느낌|시각)[이가] (?<target>다르다|달랐다|다른|다르고)(?![가-힣])/du],
    ['nominalization', '웃다', 'verb', 'negative', /(?:^|\s)(?:[가-힣]+[은는] |억지 |해맑은 |잔잔한 |소소한 )(?<target>웃음[이가을도]?)(?![가-힣])/du],
    ['nominalization', '웃다', 'verb', 'positive', /(?:엄청|결국|많이|크게|계속|웃겨서) (?<target>웃음)(?=[.?!\s]|$)/du],
    ['nominalization', '울다', 'verb', 'negative', /(?:^|\s)(?<target>울음을) (?:터뜨|참|삼|멈추)/du],
    ['nominalization', '울다', 'verb', 'positive', /(?:엄청|결국|많이|계속|보고) (?<target>울음)(?=[.?!\s]|$)/du],
    ['particle', '뿐', 'noun', 'positive', /(?:^|\s)[가-힣]+[을ㄹ일른된할울] (?<target>뿐)(?![가-힣])/du],
    ['particle', '뿐', 'noun', 'negative', /(?:나|너|배우|하나|가족|친구|주인공)(?<target>뿐)(?![가-힣])/du],
    ['particle', '대로', 'noun', 'positive', /(?:하는|되는|한|본|들은|느낀|읽은|말한) (?<target>대로)(?![가-힣])/du],
    ['particle', '대로', 'noun', 'negative', /(?:뜻|말|법|마음|의도|생각|시나리오)(?<target>대로)(?![가-힣])/du],
    ['particle', '지', 'noun', 'positive', /(?:본|온|산|안|지난|만난|헤어진) (?<target>지) (?:[가-힣]+\s+)?(?:\d|몇|한|오래)/du],
    ['particle', '지', 'noun', 'negative', /(?:무엇인|뭔|하는|이는|있는|없는|갈|할|볼|될)(?<target>지)(?![가-힣])/du],
    ['frame', '부르다', 'adjective', 'positive', /(?:배가|배만) (?<target>부른|불렀다|부르다|부르고)(?![가-힣])/du],
    ['frame', '부르다', 'adjective', 'negative', /(?:노래를|이름을|사람을|가수를) (?<target>부른|불렀다|부르다|부르고)(?![가-힣])/du],
    ['frame', '낫다', 'adjective', 'positive', /(?:좀 더|훨씬|그나마|제일|한결) (?<target>나은|나았다|낫다|낫고)(?![가-힣])/du],
    ['frame', '낫다', 'adjective', 'negative', /(?:병이|감기가|몸이|상처가|암이) (?<target>나은|나았다|낫다|낫고)(?![가-힣])/du],
    ['auxiliary', '내다', 'verb', 'main', /(?:돈을|세금을|성적을|결과를|의견을) (?<target>내다|내고|냈다|낸다)(?![가-힣])/du],
    ['auxiliary', '내다', 'verb', 'auxiliary', /(?:이겨|참아|버텨|해|견뎌|막아) (?<target>내다|내고|냈다|낸다)(?![가-힣])/du],
];
for (const [category, query, pos, group, pattern] of patterns) {
    const candidates = [];
    for (const [id, text] of documents) {
        const range = pattern.exec(text)?.indices.groups.target;
        if (!range) continue;
        const [start, end] = range;
        candidates.push({ id, category, query, pos, group, start, end, text,
            rank: hash(`contextual-blind-dec02/${id}/${query}/${group}`) });
    }
    candidates.sort((a, b) => a.rank.localeCompare(b.rank));
    console.error(`${category}/${query}/${group} ${candidates.length}`);
    for (const { rank, ...candidate } of candidates.slice(0, 16)) {
        console.log(JSON.stringify(candidate));
    }
}
