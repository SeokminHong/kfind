import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

const [fixturePath, tracePath] = process.argv.slice(2);
if (!fixturePath || !tracePath) {
  throw new Error("usage: node replay-alternatives.mjs CASES.jsonl TRACE.json");
}
const fixture = readFileSync(fixturePath);
const cases = fixture.toString().split("\n").filter((line) => line.trim()).map(JSON.parse);
const trace = JSON.parse(readFileSync(tracePath, "utf8"));
assert.equal(createHash("sha256").update(fixture).digest("hex"), trace.fixture_sha256);
assert.equal(cases.length, trace.results.length);

for (const [index, row] of trace.results.entries()) {
  const { id, query, pos, text } = cases[index];
  assert.equal(row.id, id);
  const byWindow = new Map();
  for (const event of row.recovery_trace) {
    if (event.stage !== "Verified") continue;
    const { start, end } = event.raw_candidate;
    if (start !== event.raw_window.start || end !== event.raw_window.end) continue;
    const key = JSON.stringify([start, end]);
    if (!byWindow.has(key)) byWindow.set(key, new Set());
    byWindow.get(key).add(event.analysis_input);
  }
  for (const [key, alternatives] of byWindow) {
    if (alternatives.size < 2) continue;
    const [start, end] = JSON.parse(key);
    const raw = Buffer.from(text);
    for (const analysis of alternatives) {
      const repaired = Buffer.from(analysis);
      const replay = Buffer.concat([raw.subarray(0, start), repaired, raw.subarray(end)]);
      console.log(JSON.stringify({
        id: JSON.stringify([id, start, end, analysis]),
        query, pos, text: replay.toString(), expected: true,
        gold_byte_start: start,
        gold_byte_end: start + repaired.length,
      }));
    }
  }
}
