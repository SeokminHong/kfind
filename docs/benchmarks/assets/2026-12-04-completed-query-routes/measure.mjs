import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";

const [baseline, candidate, directory, warmups = "1", workload] = process.argv.slice(2);
const warmup = Number(warmups);
assert(baseline && candidate && directory && Number.isSafeInteger(warmup) && warmup >= 0,
  "usage: node measure.mjs BASELINE CANDIDATE RESOURCE_DIR [WARMUP] [WORKLOAD]");
const resources = {
  fullPos: readFileSync(join(directory, "lexicon.bin")),
  component: readFileSync(join(directory, "morphology-component-compact.kfc")),
  enrichedPredicates: readFileSync(join(directory, "predicates.enriched.tsv"), "utf8"),
};
const require = createRequire(import.meta.url);
const engines = [baseline, candidate].map((path) => require(resolve(path, "kfind.js")).Kfind.withResources(resources));
const source = "🙂 길을 걸었다.\n길도 걸었다.\n".repeat(1000);
const digest = (value) => createHash("sha256").update(value).digest("hex");
const scope = { scope: "raw" };
const results = {};
try {
  for (const [name, query] of [
    ["phrase", "n:길 v:걷다"],
    ["graph", "(n:길 v:걷다) | (lit:길을 v:걷다)"],
  ]) {
    for (const advanced of [false, true]) {
      const matchers = engines.map((engine) => engine.compileSearch(query, {
        fuzzy: advanced, precise: advanced,
      }));
      try {
        for (const details of [false, true]) {
          const label = `${name}-${advanced ? "advanced" : "smart"}-${details ? "details" : "basic"}`;
          if (workload && workload !== label) continue;
          const samples = [[], []];
          const expected = matchers[0].search(source, { ...scope, details });
          assert.equal(expected.matches.length, 2000);
          for (let round = 0; round < warmup + 5; round += 1) {
            for (const index of round % 2 ? [1, 0] : [0, 1]) {
              const start = performance.now();
              const output = matchers[index].search(source, { ...scope, details });
              const ms = performance.now() - start;
              const { matches, progress } = output;
              assert.deepEqual(progress, expected.progress);
              assert.deepEqual(matches.map(({ alternatives, ...match }) => match), expected.matches);
              const routes = matches.flatMap(({ alternatives }) => alternatives ?? []);
              if (index === 1 && name === "graph" && details) {
                assert.equal(routes.length, 1000);
                assert.deepEqual(routes[0].queryAtomIndices, [2, 3]);
              } else {
                assert.equal(routes.length, 0);
              }
              if (round >= warmup) samples[index].push(ms);
            }
          }
          results[label] = { samples, returnHash: digest(JSON.stringify(expected)) };
        }
      } finally {
        matchers.forEach((matcher) => matcher.free());
      }
    }
  }
} finally {
  engines.forEach((engine) => engine.free());
}
assert(Object.keys(results).length > 0, "unknown workload");
console.log(JSON.stringify({ bytes: Buffer.byteLength(source), inputSha256: digest(source), warmup, results }, null, 2));
