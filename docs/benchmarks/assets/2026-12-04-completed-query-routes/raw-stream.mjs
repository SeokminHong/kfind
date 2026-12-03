import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { resolve } from "node:path";

const [directory, baseline, candidate] = process.argv.slice(2);
assert(directory && baseline && candidate, "usage: node raw-stream.mjs RESOURCES BASELINE CANDIDATE");

const query = "(n:길 v:걷다) | (lit:길을 v:걷다)";
const input = "길을 걸었다.\n길도 걸었다.\n".repeat(2_000);
const digest = (value) => createHash("sha256").update(value).digest("hex");
const samples = [[], []];
let results;
for (let round = 0; round <= 5; round += 1) {
  const observed = [];
  for (const index of round % 2 === 0 ? [0, 1] : [1, 0]) {
    const executable = [baseline, candidate][index];
    const start = performance.now();
    const run = spawnSync(resolve(executable), ["--raw", "--json", "--data-dir", resolve(directory), "--", query, "-"], {
      input, encoding: "utf8", maxBuffer: 8_000_000,
    });
    samples[index].push(performance.now() - start);
    assert.equal(run.status, 0, run.stderr);
    const records = run.stdout.trimEnd().split("\n").map(JSON.parse);
    const primary = records.map(({ alternate_analyses, ...record }) => record);
    observed[index] = {
      primarySha256: digest(JSON.stringify(primary)),
      records: records.length,
      alternateAnalyses: records.reduce((sum, record) => sum + (record.alternate_analyses?.length ?? 0), 0),
    };
  }
  assert.equal(observed[0].primarySha256, observed[1].primarySha256);
  if (results) assert.deepEqual(observed, results);
  results = observed;
}
assert.equal(results[0].records, 4_000);
assert.equal(results[0].alternateAnalyses, 0);
assert.equal(results[1].alternateAnalyses, 2_000);
console.log(JSON.stringify({ inputBytes: Buffer.byteLength(input), inputSha256: digest(input), query, samples, results }, null, 2));
