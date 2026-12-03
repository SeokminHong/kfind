import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { resolve } from "node:path";

const [baseline, candidate] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate, "usage: node measure.mjs BASELINE_BINARY CANDIDATE_BINARY");
const results = {};
for (const [name, count] of [["below-limit", 20000], ["above-limit", 65537]]) {
  const input = `${"a ".repeat(count - 1)}a\n\na\n`;
  const samples = [[], []];
  let baselineOutput;
  for (let iteration = 0; iteration <= 5; iteration += 1) {
    for (const index of iteration % 2 ? [1, 0] : [0, 1]) {
      const binary = [baseline, candidate][index];
      const start = performance.now();
      const result = spawnSync("/usr/bin/time", ["-l", binary, "--literal", "--raw", "--json", "--", "a", "-"], {
        input,
        encoding: "utf8",
        maxBuffer: 32 * 1024 ** 2,
      });
      const elapsed = performance.now() - start;
      assert.equal(result.status, name === "above-limit" ? 2 : 0, result.stderr);
      if (name === "below-limit") {
        if (baselineOutput === undefined) baselineOutput = result.stdout;
        assert.equal(result.stdout, baselineOutput);
      } else if (index === 0) {
        assert.equal(result.stdout, "");
        assert.match(result.stderr, /limit 65536/);
      } else {
        assert.match(result.stderr, /: limited/);
        const records = result.stdout.trim().split("\n").map((line) => JSON.parse(line));
        assert.deepEqual(records.map(({ line, spans }) => [line, spans.length]), [[1, 65536], [3, 1]]);
      }
      const rss = Number(result.stderr.match(/(\d+)\s+maximum resident set size/)[1]);
      if (iteration > 0) samples[index].push({ elapsed, rss });
    }
  }
  results[name] = { bytes: Buffer.byteLength(input), sha256: createHash("sha256").update(input).digest("hex"), samples };
}
console.log(JSON.stringify(results));
