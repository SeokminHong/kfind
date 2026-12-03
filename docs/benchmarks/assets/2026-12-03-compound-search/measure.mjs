import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate && resources, "usage: node measure.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE DATA_DIR");
const sha = (input) => createHash("sha256").update(input).digest("hex");
const fullPos = readFileSync(resolve(resources, "lexicon.bin"));
const component = readFileSync(resolve(resources, "morphology-component-compact.kfc"));
const enriched = readFileSync(resolve(resources, "predicates.enriched.tsv"));
const engines = await Promise.all([baseline, candidate].map(async (path) => {
  const { Kfind } = await import(pathToFileURL(resolve(path, "node/kfind.js")));
  return Kfind.withResources({ fullPos, component, enrichedPredicates: enriched.toString("utf8") });
}));
const syntax = { precise: true };
const recovery = { fuzzy: true };
const both = { ...syntax, ...recovery };
const jobs = [];
for (const size of [1, 2, 4, 8, 16, 24]) {
  const repeat = Array.from({ length: size }, () => "n:사용자").join(" ");
  const phrase = "사용자가 ".repeat(size).trimEnd();
  const dense = `${phrase}.\n`.repeat(280);
  const sparse = `${"모듈을 읽었다.\n".repeat(2_500)}${phrase}.\n`.repeat(2);
  for (const [mode, options] of [["fuzzy", recovery], ["precise", syntax], ["both", both]]) {
    jobs.push([`repeat-${size}-dense-${mode}`, repeat, dense, options]);
    jobs.push([`repeat-${size}-sparse-${mode}`, repeat, sparse, options]);
  }
}
const head = "(n:권한 | n:역할) (v:검증하다 | v:확인하다)";
for (const [mode, options] of [["fuzzy", recovery], ["precise", syntax], ["both", both]]) {
  jobs.push([`group-${mode}`, head, "권한을 검증했다. 역할을 확인했다.\n".repeat(2_000), options]);
  jobs.push([`particle-verb-${mode}`, "j:를 v:검증하다".repeat(4).replaceAll("하다j:", "하다 j:"),
    "문서를 검증했다 ".repeat(4).trimEnd().concat(".\n").repeat(1_300), options]);
}

const report = {};
try {
  for (const [name, query, text, flags] of jobs) {
    const queryOptions = { ...flags, maxGap: 8 };
    const matchers = engines.map((engine) => engine.compileSearch(query, queryOptions));
    const source = { scope: "raw" };
    try {
      const before = matchers[0].search(text, source);
      assert(before.matches.length > 0, name);
      assert.deepEqual(matchers[1].search(text, source), before, name);
      for (const limit of [1, 16]) {
        const options = { ...source, limit };
        assert.deepEqual(matchers[1].search(text, options), matchers[0].search(text, options), name);
      }
      const operations = {
        compilation: (index) => engines[index].compileSearch(query, queryOptions).free(),
        first: (index) => matchers[index].search(text, { ...source, limit: 1 }),
        limited: (index) => matchers[index].search(text, { ...source, limit: 16 }),
        all: (index) => matchers[index].search(text, source),
      };
      const data = {};
      for (const [operation, run] of Object.entries(operations)) {
        const values = [[], []];
        for (let step = 0; step <= 5; step += 1) {
          for (const index of step % 2 ? [1, 0] : [0, 1]) {
            const start = performance.now();
            run(index);
            if (step > 0) values[index].push(performance.now() - start);
          }
        }
        data[operation] = values;
      }
      report[name] = { query, input: sha(text), bytes: Buffer.byteLength(text), matches: before.matches.length, data };
    } finally {
      matchers.forEach((matcher) => matcher.free());
    }
  }
} finally {
  engines.forEach((engine) => engine.free());
}
console.log(JSON.stringify(report, null, 2));
