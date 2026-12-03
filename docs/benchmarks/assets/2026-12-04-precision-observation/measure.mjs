import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const packages = process.argv.slice(2).map((directory) => resolve(directory));
assert.equal(packages.length, 2, "usage: node measure.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE");
const warmup = Number(process.env.KFIND_OBSERVATION_WARMUP ?? 1);
assert(Number.isSafeInteger(warmup) && warmup > 0);
const digest = (data) => createHash("sha256").update(data).digest("hex");
const resources = ["full-pos.bin", "morphology-component-compact.kfc",
  "predicates.enriched.tsv", "krdict.kfpf"];
const hashes = packages.map((directory) => Object.fromEntries(resources.map((name) =>
  [name, digest(readFileSync(resolve(directory, "assets", name)))])));
assert.deepEqual(hashes[0], hashes[1]);
const standard = "🙂 사용자가 입력을 보냈다. 다시 보냈다.\n".repeat(1200);
const noisy = "🙂 답이 아니다면 고친다. 답이 아니라면 고친다.\n".repeat(900);
const workloads = [
  ["smart", standard, "v:보내다", {}],
  ["precise", standard, "v:보내다", { precise: true }],
  ["compound", standard, "n:사용자 v:보내다", { precise: true }],
  ["fuzzy-precise", noisy, "adj:아니다", { fuzzy: true, precise: true }],
];
const semantic = ({ matches, progress }) => ({
  matches: matches.map(({ precision, recoveries, atoms, ...match }) => ({
    ...match,
    atoms: atoms.map(({ origins, ...atom }) => atom),
  })),
  progress,
});
const engines = await Promise.all(packages.map(async (directory) => {
  const { createKfind } = await import(pathToFileURL(resolve(directory, "node.js")));
  return createKfind();
}));
const report = {
  warmup,
  resources: hashes[0],
  wasm: packages.map((directory) => digest(readFileSync(resolve(directory, "node/kfind_bg.wasm")))),
  workloads: {},
};
try {
  for (const [name, text, query, options] of workloads) {
    const matchers = engines.map((engine) => engine.compile(query, options));
    try {
      const source = { scope: "raw" };
      let expected;
      const durations = {};
      for (const details of [false, true]) {
        const label = details ? "detailed" : "basic";
        durations[label] = matchers.map(() => []);
        for (let round = 0; round < warmup + 5; round += 1) {
          for (const index of round % 2 === 0 ? [0, 1] : [1, 0]) {
            const started = performance.now();
            const result = matchers[index].search(text, { ...source, details });
            const elapsed = performance.now() - started;
            expected ??= semantic(result);
            assert.deepEqual(semantic(result), expected, `${name} ${label} version ${index}`);
            if (round >= warmup) durations[label][index].push(elapsed);
          }
        }
      }
      assert(expected.matches.length > 0, name);
      report.workloads[name] = { query, options, count: expected.matches.length,
        verification: expected.progress.verification, inputBytes: Buffer.byteLength(text),
        inputSha256: digest(text), returnSha256: digest(JSON.stringify(expected)), durations };
    } finally {
      matchers.forEach((matcher) => matcher.free());
    }
  }
} finally {
  engines.forEach((engine) => engine.free());
}
console.log(JSON.stringify(report, null, 2));
