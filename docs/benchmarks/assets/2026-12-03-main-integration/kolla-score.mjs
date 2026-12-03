import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [packageDirectory, corpusPath] = process.argv.slice(2);
assert(packageDirectory && corpusPath, "usage: node kolla-score.mjs PACKAGE_DIR KOLLA_M2");
const { createKfind } = await import(pathToFileURL(resolve(packageDirectory, "node.js")));
const bytes = readFileSync(corpusPath);
const corpusHash = createHash("sha256").update(bytes).digest("hex");
assert.equal(corpusHash, "d848bac8095bf4280e9c8f6bb7ef2733434cf0eb2c2977d34fd4a0eb6c061ed4");
const blocks = bytes.toString("utf8").trimEnd().split("\n\n");
const holdout = readFileSync(new URL("../../2026-12-03-kolla-noun-holdout.md", import.meta.url), "utf8");
const nouns = [...holdout.matchAll(/^(\d+) (\d+) ([가-힣]+)$/gm)].map(([, record, index, lemma]) => [Number(record), Number(index), `n:${lemma}`]);
assert.equal(nouns.length, 47);
// Token indices identify the published predicate queries in multi-error records.
const predicates = [
  [794, 7, "v:부르다"], [1022, 10, "v:다니다"], [1122, 3, "adj:많다"], [1156, 3, "v:따르다"],
  [1165, 9, "v:입학하다"], [1179, 5, "adj:빠르다"], [1301, 3, "v:듣다"], [1354, 5, "v:듣다"],
  [1355, 10, "v:찾다"], [1357, 3, "adj:노랗다"], [1358, 1, "v:자라다"], [1362, 2, "v:태어나다"],
  [1392, 4, "v:굶다"], [1402, 2, "v:원하다"],
];

function caseAt(record, index, query) {
  const [sentence, ...annotations] = blocks[record - 1].split("\n");
  assert(sentence.startsWith("S "));
  const text = sentence.slice(2);
  const tokens = text.split(" ");
  const votes = new Map();
  for (const annotation of annotations) {
    const [bounds, category, corrected, , , rater] = annotation.slice(2).split("|||");
    const [start, end] = bounds.split(" ").map(Number);
    if (category !== "R:SPELL" || end - start !== 1 || index !== start
      || !/^[가-힣]+$/.test(corrected) || !/^[가-힣]+$/.test(tokens[start])) continue;
    const key = `${start} ${corrected}`;
    if (!votes.has(key)) votes.set(key, new Set());
    votes.get(key).add(rater);
  }
  const consensus = [...votes].filter(([, raters]) => raters.has("0") && raters.has("1"));
  assert.equal(consensus.length, 1, `${record}: ${query}`);
  const [target, corrected] = consensus[0][0].split(" ");
  const tokenIndex = Number(target);
  const start = tokens.slice(0, tokenIndex).reduce((offset, token) => offset + token.length + 1, 0);
  const raw = tokens[tokenIndex];
  return { record, query, start, raw, corrected, text };
}

const engine = await createKfind();
try {
  const groups = {};
  for (const [category, cases] of [["noun", nouns], ["predicate", predicates]]) {
    const rows = [];
    for (const entry of cases) {
      const { record, query, start, raw, corrected, text } = caseAt(...entry);
      const cleanText = text.slice(0, start) + corrected + text.slice(start + raw.length);
      for (const [kind, source, target] of [["observed", text, raw], ["corrected", cleanText, corrected]]) {
        const end = start + target.length;
        const outcomes = {};
        for (const [mode, policy] of Object.entries({ smart: {}, fuzzy: { fuzzy: true }, frames: { precise: true }, both: { fuzzy: true, precise: true } })) {
          const found = engine.search(source, query, { ...policy, scope: "raw" });
          outcomes[mode] = {
            exact: found.matches.some((match) => match.start === start && match.end === end),
            spans: found.matches.map((match) => [match.start, match.end, source.slice(match.start, match.end), match.recovered ?? false]),
            verification: found.progress.verification,
          };
        }
        rows.push({ record, query, kind, target, start, end, outcomes });
      }
    }
    groups[category] = rows;
  }
  console.log(JSON.stringify({ corpusHash, offsetUnit: "utf16", groups }, null, 2));
} finally {
  engine.free();
}
