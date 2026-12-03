import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const [runner, fixture, incomplete, resources] = process.argv.slice(2);
const ids = new Set(JSON.parse(readFileSync(incomplete, "utf8")).incomplete.map(({ id }) => id));
const rows = readFileSync(fixture, "utf8").trimEnd().split("\n")
  .map((line) => JSON.parse(line)).filter(({ id }) => ids.has(id));
assert.equal(rows.length, ids.size);
const env = {
  ...process.env,
  KFIND_FULL_POS_LEXICON: resolve(resources, "lexicon.bin"),
  KFIND_COMPONENT_RESOURCE: resolve(resources, "morphology-component-compact.kfc"),
  KFIND_ENRICHED_PREDICATES: resolve(resources, "predicates.enriched.tsv"),
  KFIND_PREDICATE_FRAMES: resolve(resources, "krdict.kfpf"),
};
const result = rows.map(({ id, text, query, pos }) => {
  const input = JSON.stringify({ documents: [{ text }], queries: [{ query, pos, document: 0 }], schedule: [0] });
  const output = spawnSync(resolve(runner), ["inflection", "smart", "explicit", "exploratory", "frame"], {
    env, input, encoding: "utf8",
  });
  assert.equal(output.status, 0, output.stderr);
  const [sample] = JSON.parse(output.stdout).samples;
  assert.equal(sample.verification, "verification-limit", id);
  const causes = output.stderr.trim().split("\n").filter((line) => line.startsWith("kfind-audit-limit "))
    .map((line) => line.slice("kfind-audit-limit ".length));
  assert(causes.length > 0, id);
  return { id, query, causes };
});
console.log(JSON.stringify(result, null, 2));
