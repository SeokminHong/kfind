import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const paths = process.argv.slice(2).map((path) => resolve(path));
assert.equal(paths.length, 3, "usage: node measure.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE DATA_DIR");
const [baseline, candidate, resources] = paths;
const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");
const fullPos = readFileSync(resolve(resources, "lexicon.bin"));
const component = readFileSync(resolve(resources, "morphology-component-compact.kfc"));
const enriched = readFileSync(resolve(resources, "predicates.enriched.tsv"));
const engines = await Promise.all([baseline, candidate].map(async (path) => {
  const { Kfind } = await import(pathToFileURL(resolve(path, "node/kfind.js")));
  return Kfind.withResources({ fullPos, component, enrichedPredicates: enriched.toString("utf8") });
}));

const wrong = "답이 아닙니다. 고친다. ";
const yes = "🙂 답이 아니다면 고친다. ";
const plain = "🙂 길을 걸었다. ";
const workloads = [
  ["smart-dense", plain.repeat(16_000), "v:걷다", {}],
  ["smart-sparse-middle", "오늘 일했다. ".repeat(16_000) + plain, "v:걷다", {}],
  ["fuzzy-precise-group", yes.repeat(256) + wrong.repeat(4_000),
    "adj:아니다 (v:고치다 | v:걷다)", { fuzzy: true, precise: true }],
];
const report = {};
try {
  for (const [name, source, query, options] of workloads) {
    const matchers = engines.map((engine) => engine.compileSearch(query, options));
    const [before, after] = matchers;
    const scope = { scope: "raw" };
    try {
      const expected = before.search(source, scope).matches;
      assert(expected.length > 0, name);
      assert.deepEqual(after.search(source, scope).matches, expected, name);
      const first = after.searchFirst(source, scope);
      assert.deepEqual(first.matches, expected.slice(0, 1), name);
      assert.equal(first.progress.enumeration, "limited", name);
      const visited = [];
      const progress = after.visitMatches(source, (match) => {
        visited.push(match);
        return visited.length < 8;
      }, scope);
      assert.deepEqual(visited, expected.slice(0, 8), name);
      assert.equal(progress.enumeration, expected.length >= 8 ? "stopped" : "complete");

      const operations = {
        first: [() => before.search(source, { ...scope, limit: 1 }), () => after.searchFirst(source, scope)],
        full: [() => before.search(source, scope), () => after.search(source, scope)],
      };
      const samples = {};
      for (const [key, operation] of Object.entries(operations)) {
        const measurements = [[], []];
        for (let run = 0; run <= 15; run += 1) {
          for (const index of run % 2 === 0 ? [0, 1] : [1, 0]) {
            const start = performance.now();
            operation[index]();
            const elapsedMs = performance.now() - start;
            if (run > 0) measurements[index].push(elapsedMs);
          }
        }
        samples[key] = measurements;
      }
      report[name] = { input: hash(source), bytes: Buffer.byteLength(source), count: expected.length, samples };
    } finally {
      matchers.forEach((matcher) => matcher.free());
    }
  }
} finally {
  engines.forEach((engine) => engine.free());
}
console.log(JSON.stringify(report, null, 2));
