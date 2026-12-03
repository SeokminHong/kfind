import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const paths = process.argv.slice(2).map((path) => resolve(path));
assert.equal(paths.length, 2, "usage: node measure.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE");
const engines = [];
for (const path of paths) {
  const { createKfind } = await import(pathToFileURL(resolve(path, "node.js")));
  engines.push(await createKfind());
}

const jobs = [
  { name: "smart", text: "새 길을 걸었다. 다시 걸었다.\n".repeat(2000), query: "v:걷다", policy: {}, scope: "raw" },
  { name: "fuzzy", text: "답이 아니다면 다시 검토한다.\n".repeat(400), query: "adj:아니다", policy: { fuzzy: true }, scope: "raw" },
  { name: "fuzzy-precise", text: "/// 🙂 답이 아니**다면** 고친다.\n\n".repeat(400), query: "adj:아니다",
    policy: { fuzzy: true, precise: true }, scope: "comments" },
];

const shape = (result) => ({
  progress: result.progress,
  matches: result.matches.map(({ recoveries, atoms, ...match }) => ({
    ...match, atoms: atoms.map(({ origins, ...atom }) => atom),
  })),
});
const reports = {};
try {
  for (const { name, text, query, policy, scope } of jobs) {
    const matchers = engines.map((engine) => engine.compile(query, policy));
    try {
      const inputs = [
        [matchers[0], { scope }],
        [matchers[1], { scope }],
        [matchers[1], { scope, details: true }],
      ];
      const [baseline, candidate, detailed] = inputs.map(([matcher, options]) => matcher.search(text, options));
      assert.deepEqual(shape(candidate), shape(baseline), name);
      assert.deepEqual(shape(detailed), shape(baseline), name);
      assert(detailed.matches.every((match) => match.atoms.some((atom) => atom.origins?.length)));
      assert(candidate.matches.every((match) => match.atoms.every((atom) => atom.origins === undefined)));
      if (policy.fuzzy) assert(detailed.matches.every((match) => match.recoveries?.length));
      const times = [];
      for (const all of [false, true]) {
        const samples = [[], [], []];
        for (let step = 0; step <= 5; step += 1) {
          for (const index of [step % 3, (step + 1) % 3, (step + 2) % 3]) {
            const [matcher, options] = inputs[index];
            const start = performance.now();
            matcher.search(text, all ? options : { ...options, limit: 1 });
            if (step > 0) samples[index].push(performance.now() - start);
          }
        }
        times.push(samples);
      }
      reports[name] = { textHash: createHash("sha256").update(text).digest("hex"), matches: baseline.matches.length, times };
    } finally {
      matchers.forEach((matcher) => matcher.free());
    }
  }
} finally {
  engines.forEach((engine) => engine.free());
}
console.log(JSON.stringify(reports, null, 2));
