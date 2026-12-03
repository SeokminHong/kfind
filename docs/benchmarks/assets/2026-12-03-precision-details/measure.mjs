import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const packages = process.argv.slice(2);
assert.equal(packages.length, 2, "usage: node measure.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE");
const engines = await Promise.all(packages.map(async (path) => {
  const { createKfind } = await import(pathToFileURL(resolve(path, "node.js")));
  return createKfind();
}));
const source = "🙂 **책**을 보냈다. 편지를 보냈다.\n".repeat(240);
const scope = { scope: "text" };
const matchers = engines.map((engine) => engine.compile("v:보내다", { precise: true }));
try {
  const standard = matchers[0].search(source, scope);
  assert(standard.matches.length > 0);
  assert.deepEqual(matchers[1].search(source, scope), standard);
  const detailed = matchers[1].search(source, { ...scope, details: true });
  const spelling = (ranges) => ranges.map(({ start, end }) => source.slice(start, end)).join("");
  const observed = detailed.matches[0].precision.flatMap(({ alternatives }) => alternatives)
    .flatMap((item) => item.objects).map(spelling);
  assert(observed.includes("책을"));
  assert.deepEqual(detailed.matches.map(({ start, end, fragments }) => [start, end, fragments]),
    standard.matches.map(({ start, end, fragments }) => [start, end, fragments]));
  const samples = [[], [], []];
  for (let iteration = 0; iteration <= 5; iteration += 1) {
    const order = iteration % 2 ? [1, 2, 0] : [0, 2, 1];
    for (const index of order) {
      const start = performance.now();
      matchers[Math.min(1, index)].search(source, { ...scope, details: index === 2 });
      if (iteration > 0) samples[index].push(performance.now() - start);
    }
  }
  console.log(JSON.stringify({ bytes: Buffer.byteLength(source),
    sha256: createHash("sha256").update(source).digest("hex"), matches: standard.matches.length, observed, samples }));
} finally {
  matchers.forEach((matcher) => matcher.free());
  engines.forEach((engine) => engine.free());
}
