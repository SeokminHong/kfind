import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

const paths = process.argv.slice(2);
assert.equal(paths.length, 5, "usage: node quality-summary.mjs FIXED_BASELINE FIXED_CANDIDATE KEY_BASELINE KEY_CANDIDATE NATURAL_PAIR");
const [fixedBaseline, fixedCandidate, keysBaseline, keysCandidate, natural] = paths.map((path) =>
  JSON.parse(readFileSync(path, "utf8")),
);
const hash = (value) => createHash("sha256").update(JSON.stringify(value)).digest("hex");
const compact = ({ rows }) => rows.map(({
  adapter, dataset, hit_digest, quality, structural_verification_incomplete_queries, observations_failed,
}) => ({ adapter, dataset: dataset.name, inputSha256: dataset.input_sha256, queries: dataset.queries,
  hit_digest, quality, structural_verification_incomplete_queries, observations_failed }));
const fixed = compact(fixedCandidate);
assert.deepEqual(fixed, compact(fixedBaseline));
assert.deepEqual(keysBaseline, keysCandidate);
const [naturalBaseline, naturalCandidate] = natural.engines;
assert.deepEqual(naturalBaseline, naturalCandidate);

console.log(JSON.stringify({
  fixed: fixed.map(({ quality: { raw, contract_adjusted, reviewed_cases }, ...row }) =>
    ({ ...row, quality: { raw, contract_adjusted, reviewed_cases } })),
  dubeolsik: {
    cases: keysCandidate.evidence.length,
    fixtureSha256: keysCandidate.fixture,
    evidenceSha256: hash(keysCandidate.evidence),
    quality: keysCandidate.quality,
  },
  natural: {
    cases: Object.fromEntries(Object.entries(naturalCandidate.rows).map(([key, rows]) => [key, rows.length])),
    evidenceSha256: hash(naturalCandidate.rows),
    quality: naturalCandidate.results,
  },
}, null, 2));
