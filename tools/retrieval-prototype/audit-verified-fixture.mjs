import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { pathToFileURL } from "node:url";
import { accepts } from "./conformance.mjs";

const [modulePath, fixturePath, resultsPath] = process.argv.slice(2);
if (!modulePath || !fixturePath || !resultsPath) {
  throw new Error("usage: node audit-verified-fixture.mjs MODULE CASES.jsonl RESULTS.json");
}
const { default: { Kfind } } = await import(pathToFileURL(modulePath).href);
const [fullPos, enrichedPredicates, component, fixture, output] = await Promise.all([
  readFile(process.env.KFIND_FULL_POS_LEXICON),
  readFile(process.env.KFIND_ENRICHED_PREDICATES, "utf8"),
  readFile(process.env.KFIND_COMPONENT_RESOURCE),
  readFile(fixturePath),
  readFile(resultsPath, "utf8").then(JSON.parse),
]);
const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");
assert.equal(sha256(fixture), output.fixture_sha256);
assert.equal(sha256(fullPos), output.lexicon_artifact_sha256);
assert.equal(sha256(enrichedPredicates), output.enriched_artifact_sha256);
assert.equal(sha256(component), output.component_artifact_sha256);
assert.equal(output.query_mode, "explicit-pos");
assert.equal(output.boundary, "smart");
const cases = fixture.toString().split("\n").filter((line) => line.trim()).map(JSON.parse);
assert.equal(cases.length, output.results.length);

const engine = Kfind.withResources({ fullPos, enrichedPredicates, component });
try {
  const plans = new Map();
  const missing = [];
  let matchedRows = 0;
  let matchedSpans = 0;
  for (const [index, row] of cases.entries()) {
    const result = output.results[index];
    assert.equal(result.id, row.id);
    if (result.spans.length === 0) continue;
    matchedRows += 1;
    matchedSpans += result.spans.length;
    const key = JSON.stringify([row.query, row.pos]);
    if (!plans.has(key)) {
      const matcher = engine.compile(row.query, { pos: row.pos });
      try {
        plans.set(key, matcher.candidatePlan());
      } finally {
        matcher.free();
      }
    }
    if (!accepts(plans.get(key), row.text)) missing.push(row.id);
  }
  console.log(JSON.stringify({ cases: cases.length, matchedRows, matchedSpans, missing }));
  if (missing.length > 0) process.exitCode = 1;
} finally {
  engine.free();
}
