import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const [archive, resources, ...binaries] = process.argv.slice(2);
assert(archive && resources && binaries.length > 0,
  "usage: node canonical.mjs ARCHIVE RESOURCE_DIR BASELINE [CANDIDATE]");
const unpacked = spawnSync("tar", ["-xOzf", archive, "fixtures/canonical.jsonl"], {
  encoding: "utf8", maxBuffer: 4_000_000,
});
assert.equal(unpacked.status, 0, unpacked.stderr);
const cases = unpacked.stdout.trimEnd().split("\n").map((line) => JSON.parse(line));
const indices = cases.map((_, index) => index);
const workload = JSON.stringify({
  documents: cases.map(({ text }) => ({ text })),
  queries: cases.map(({ query, pos }, document) => ({ query, pos, document })),
  schedule: [...indices, ...indices],
});
const digest = (input) => createHash("sha256").update(input).digest("hex");
const resourcePaths = {
  KFIND_FULL_POS_LEXICON: "lexicon.bin",
  KFIND_COMPONENT_RESOURCE: "morphology-component-compact.kfc",
  KFIND_ENRICHED_PREDICATES: "predicates.enriched.tsv",
  KFIND_PREDICATE_FRAMES: "krdict.kfpf",
};
const env = Object.fromEntries(Object.entries(resourcePaths)
  .map(([name, path]) => [name, resolve(resources, path)]));
const report = {
  fixtureSha256: digest(unpacked.stdout),
  resourceSha256: Object.fromEntries(Object.values(env)
    .map((path) => [path.split("/").at(-1), digest(readFileSync(path))])),
  cases: cases.length,
  profiles: {},
};
const percentile = (samples, fraction) => {
  const sorted = [...samples].sort((left, right) => left - right);
  return sorted[Math.ceil(sorted.length * fraction) - 1];
};
const quality = (rows) => {
  const counts = { tp: 0, fp: 0, tn: 0, fn: 0, incomplete: 0 };
  for (const row of rows) {
    const { expected, gold_byte_start: start, gold_byte_end: end } = cases[row.query];
    const exact = row.hits.filter(([, from, to]) => from === start && to === end).length;
    counts.tp += expected && exact > 0 ? 1 : 0;
    counts.fp += row.hits.length - exact;
    counts.tn += !expected && row.hits.length === 0 ? 1 : 0;
    counts.fn += expected && exact === 0 ? 1 : 0;
    counts.incomplete += Number(row.structural_verification_incomplete);
  }
  return counts;
};
const times = (rows, field) => Object.fromEntries([0.5, 0.95, 0.99].map((p) =>
  [`p${p * 100}`, percentile(rows.map((row) => row[field]), p)]));
for (const [profile, flags] of [["smart", ["off", "off"]], ["advanced", ["exploratory", "frame"]]]) {
  const runs = binaries.map(() => []);
  for (let round = 0; round <= 5; round += 1) {
    const order = [...binaries.keys()];
    if (round % 2) order.reverse();
    for (const index of order) {
      const binary = binaries[index];
      const trial = spawnSync("/usr/bin/time", ["-l", resolve(binary), "inflection",
        "smart", "explicit", ...flags], { encoding: "utf8", input: workload,
        env: { ...process.env, ...env }, maxBuffer: 8_000_000 });
      assert.equal(trial.status, 0, trial.stderr);
      const output = JSON.parse(trial.stdout);
      const first = output.samples.slice(0, cases.length);
      const prepared = output.samples.slice(cases.length);
      const resultHash = digest(JSON.stringify(first.map(({ hits, structural_verification_incomplete }) =>
        [hits, structural_verification_incomplete])));
      if (round === 0) {
        const verification = {};
        for (const row of first) {
          const label = row.verification ?? (row.structural_verification_incomplete ? "incomplete" : "complete");
          verification[label] = (verification[label] ?? 0) + 1;
        }
        runs[index].push({ quality: quality(first), resultHash, verification });
      } else {
        assert.equal(runs[index][0].resultHash, resultHash);
        const slowest = [...prepared].sort((a, b) => b.search_ns - a.search_ns).slice(0, 10)
          .map(({ query, search_ns }) => ({ id: cases[query].id, query: cases[query].query, search_ns }));
        runs[index].push({
          initial: times(first, "compile_ns"),
          firstSearch: times(first, "search_ns"),
          oneShot: times(first, "total_ns"),
          prepared: times(prepared, "search_ns"),
          stages: output.stages_ns,
          serializationNs: output.serialization_ns,
          rssBytes: Number(trial.stderr.match(/(\d+)\s+maximum resident set size/)[1]),
          slowest,
        });
      }
    }
  }
  report.profiles[profile] = runs;
}
console.log(JSON.stringify(report, null, 2));
