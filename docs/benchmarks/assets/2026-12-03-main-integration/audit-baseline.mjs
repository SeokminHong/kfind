import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const packages = process.argv.slice(2).map((path) => resolve(path));
assert.equal(packages.length, 2, "usage: node audit-baseline.mjs AUDIT_PACKAGE MAIN_PACKAGE");
const resources = ["full-pos.bin", "predicates.enriched.tsv", "morphology-component-compact.kfc"];
const assets = packages.map((path) => resources.map((asset) => readFileSync(resolve(path, "assets", asset))));
for (let index = 0; index < 2; index += 1) assert(assets[0][index].equals(assets[1][index]), resources[index]);
const componentAssets = assets.map((version) => version[2]);
const byteDifferences = [];
assert.equal(componentAssets[0].length, componentAssets[1].length);
for (let index = 0; index < componentAssets[0].length; index += 1) {
  if (componentAssets[0][index] !== componentAssets[1][index]) byteDifferences.push(index);
}
assert.deepEqual(byteDifferences, [48, 50], "component format and source data must match");
const engines = await Promise.all(packages.map(async (path, index) => {
  const { Kfind } = await import(pathToFileURL(resolve(path, "node/kfind.js")));
  const [fullPos, enriched, component] = assets[index];
  return Kfind.withResources({ fullPos, component, enrichedPredicates: enriched.toString("utf8") });
}));
const digest = (text) => createHash("sha256").update(text).digest("hex");
const dense = "사용자가 ".repeat(24).trimEnd() + ".\n";
const workloads = [
  ["smart-single", "v:검증하다", "사용자가 입력을 검증했다.\n".repeat(10000), {}],
  ["smart-compound", "n:사용자 v:검증하다", "사용자가 입력을 검증했다.\n".repeat(10000), {}],
  ["fuzzy-precise", "n:사용자 ".repeat(24).trimEnd(), dense.repeat(280), { fuzzy: true, precise: true }],
];
const report = { resources: assets.map((versions) => versions.map(digest)), workloads: {} };
try {
  for (const [name, query, source, options] of workloads) {
    const scope = { scope: "raw" };
    const matchers = engines.map((engine) => engine.compileSearch(query, options));
    try {
      const results = matchers.map((matcher) => matcher.search(source, scope));
      const signatures = results.map((result) => digest(JSON.stringify(result.matches.map((match) =>
        [match.start, match.end, match.queryAtomIndices, match.atoms.map(({ core, token }) => [core, token])]))));
      const data = {};
      for (const [phase, operation] of [
        ["compile", (index) => engines[index].compileSearch(query, options).free()],
        ["first", (index) => matchers[index].search(source, { ...scope, limit: 1 })],
        ["all", (index) => matchers[index].search(source, scope)],
      ]) {
        const samples = [[], []];
        for (let round = 0; round <= 5; round += 1) {
          for (const index of round % 2 ? [1, 0] : [0, 1]) {
            const start = performance.now();
            operation(index);
            if (round > 0) samples[index].push(performance.now() - start);
          }
        }
        data[phase] = samples;
      }
      report.workloads[name] = { bytes: Buffer.byteLength(source), hash: digest(source),
        counts: results.map(({ matches }) => matches.length), signatures, data };
    } finally {
      matchers.forEach((matcher) => matcher.free());
    }
  }
} finally {
  engines.forEach((engine) => engine.free());
}
console.log(JSON.stringify(report, null, 2));
