import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const directories = process.argv.slice(2);
assert.equal(directories.length, 2, "usage: node measure.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE");
const digest = (text) => createHash("sha256").update(text).digest("hex");
const source = "🙂 사용자가 **새 입력을** 검증했다.\n\n".repeat(1_200);
const query = "n:사용자 v:검증하다";
const matches = [];
const timings = {};
for (const path of directories) {
  const { createKfind } = await import(pathToFileURL(resolve(path, "node.js")));
  const engine = await createKfind();
  const matcher = await engine.compile(query);
  matches.push({ engine, matcher });
}
try {
  const { matcher } = matches[1];
  const detailed = matcher.search(source, { details: true });
  const basic = matcher.search(source);
  const raw = matcher.search(source, { scope: "raw", details: true });
  assert.equal(basic.matches.length, 1_200);
  assert.deepEqual(detailed.progress, basic.progress);
  for (const [index, hit] of detailed.matches.entries()) {
    assert.deepEqual(hit.fragments, basic.matches[index].fragments);
    assert.deepEqual(hit.alternatives, [raw.matches[index]]);
    assert.equal(hit.fragments.map(({ start, end }) => source.slice(start, end)).join(""),
      "사용자가 새 입력을 검증했다");
  }
  assert.deepEqual(matcher.searchFirst(source, { details: true }).matches, detailed.matches.slice(0, 1));
  assert.deepEqual(matcher.search(source, { details: true, limit: 16 }).matches, detailed.matches.slice(0, 16));
  for (const [label, options] of [
    ["basic", {}], ["details", { details: true }], ["first", { details: true, limit: 1 }],
  ]) {
    const samples = [[], []];
    for (let round = 0; round <= 5; round += 1) {
      for (const index of round % 2 ? [1, 0] : [0, 1]) {
        const start = performance.now();
        const output = matches[index].matcher.search(source, options);
        const elapsed = performance.now() - start;
        assert.equal(output.matches.length, options.limit ?? 1_200);
        const geometry = output.matches.map(({ start, end }) => ({ start, end }));
        assert.deepEqual(geometry, basic.matches.slice(0, options.limit).map(({ start, end }) => ({ start, end })));
        if (round > 0) samples[index].push(elapsed);
      }
    }
    timings[label] = samples;
  }
} finally {
  for (const { engine, matcher } of matches) {
    matcher.free();
    engine.free();
  }
}
console.log(JSON.stringify({ query, bytes: Buffer.byteLength(source), inputSha256: digest(source), timings }, null, 2));
