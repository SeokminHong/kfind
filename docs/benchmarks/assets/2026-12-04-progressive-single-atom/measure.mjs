import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const directories = process.argv.slice(2);
assert.equal(directories.length, 2, "usage: node measure.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE");
const engines = await Promise.all(directories.map(async (directory) => {
  const { createKfind } = await import(pathToFileURL(resolve(directory, "node.js")));
  return createKfind();
}));
const digest = (text) => createHash("sha256").update(text).digest("hex");
const match = "답이 아니다면 고친다.\r\n";
const neutral = "사용자가 문서를 검증했다.\r\n".repeat(8_000);
const workloads = {
  early: match + neutral.repeat(2),
  middle: neutral + match + neutral,
  dense: match.repeat(9_000),
};
const report = {};
const scope = { scope: "raw" };
try {
  const query = "adj:아니다";
  const policy = { fuzzy: true, precise: true };
  const matchers = await Promise.all(engines.map((engine) => engine.compile(query, policy)));
  try {
    for (const [name, text] of Object.entries(workloads)) {
      const expected = matchers[0].search(text, scope);
      assert.deepEqual(matchers[1].search(text, scope), expected, name);
      const timings = {};
      for (const [phase, limit] of [["first", 1], ["limited", 16], ["all", undefined]]) {
        const values = [[], []];
        for (let round = 0; round <= 5; round += 1) {
          for (const index of round % 2 ? [1, 0] : [0, 1]) {
            const start = performance.now();
            const result = matchers[index].search(text, { ...scope, limit });
            const elapsed = performance.now() - start;
            assert.deepEqual(result.matches, expected.matches.slice(0, limit));
            assert.equal(result.progress.verification, expected.progress.verification);
            if (round > 0) values[index].push(elapsed);
          }
        }
        timings[phase] = values;
      }
      report[name] = { query, policy, inputBytes: Buffer.byteLength(text),
        inputSha256: digest(text), returnSha256: digest(JSON.stringify(expected)),
        count: expected.matches.length, timings };
    }
  } finally {
    matchers.forEach((matcher) => matcher.free());
  }
} finally {
  engines.forEach((engine) => engine.free());
}
console.log(JSON.stringify(report, null, 2));
