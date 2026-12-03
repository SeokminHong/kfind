import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [baseline, candidate, wasmPackage, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate && wasmPackage && resources,
  "usage: node measure.mjs BASELINE_CLI CANDIDATE_CLI WASM_PACKAGE DATA_DIR");
const hash = (data) => createHash("sha256").update(data).digest("hex");
const resourceNames = ["lexicon.bin", "morphology-component-compact.kfc", "predicates.enriched.tsv"];
const [fullPos, component, enriched] = resourceNames.map((file) => readFileSync(resolve(resources, file)));
const { Kfind } = await import(pathToFileURL(resolve(wasmPackage, "node/kfind.js")));
const engine = Kfind.withResources({ fullPos, component, enrichedPredicates: enriched.toString("utf8") });
const isolatedEnv = { ...process.env, XDG_CONFIG_HOME: resources };
delete isolatedEnv.KFIND_USER_LEXICON;

const standard = "🙂 걷다. 길을 걸었다. 권한을 확인했다.\n";
const compound = "🙂 답이 아니다면 고친다.\n";
const comments = "// 🙂 **사용자**의 입력을\n// 검증**했다**.\n";
const parityInputs = [
  ["smart", standard + standard.normalize("NFD"), "v:걷다", { scope: "raw" }],
  ["exact", standard, "v:걷다", { scope: "raw", mode: "exact" }],
  ["broad", "🙂 울 아이가 먼저 나왔어요. 울 것 같다. 울타리를 고쳤다.", "pro:우리", { mode: "broad" }],
  ["literal", "**사용자** 링크\n사용자", "**사용자**", { scope: "text", mode: "literal" }],
  ["markdown", "**사용자**의 입력을\n검증**했다**.", "n:사용자 v:검증하다", { scope: "text" }],
  ["comments", comments, "n:사용자 v:검증하다", { scope: "comments" }],
  ["fuzzy", compound + compound.normalize("NFD"), "adj:아니다", { scope: "raw", fuzzy: true }],
  ["precise", "길을 걸었다. 물을 마신 길을 따라간다.", "v:걷다", { scope: "raw", precise: true }],
  ["fuzzy-precise-group", compound, "adj:아니다 (v:걷다 | v:고치다)", { scope: "raw", fuzzy: true, precise: true }],
];

function argumentsFor(query, options, output) {
  const args = ["--data-dir", resources];
  if (options.mode && options.mode !== "smart") args.push(`--${options.mode}`);
  if (options.scope && options.scope !== "auto") args.push(`--${options.scope}`);
  if (options.fuzzy) args.push("--fuzzy");
  if (options.precise) args.push("--precise");
  return [...args, output, "--", query, "-"];
}

function invoke(path, input, query, options, output, measure = false) {
  const args = argumentsFor(query, options, output);
  const start = performance.now();
  const child = spawnSync(measure ? "/usr/bin/time" : path, measure ? ["-l", path, ...args] : args, {
    cwd: resources, input, encoding: "utf8", env: isolatedEnv, maxBuffer: 32 * 1024 * 1024,
  });
  assert([0, 1].includes(child.status), child.stderr || String(child.error));
  const ms = performance.now() - start;
  return {
    stdout: child.stdout, status: child.status, ms,
    rssKiB: measure ? Number(child.stderr.match(/(\d+)\s+maximum resident set size/)[1]) / 1024 : null,
  };
}

function nativeAtoms(output) {
  return output.trim().split("\n").filter(Boolean).flatMap((line) => {
    const record = JSON.parse(line);
    const at = record.absolute_byte_offset;
    const range = ({ start, end }) => [at + start, at + end];
    return record.spans.map((span) => ({
      core: range(span.core), token: range(span.token),
      coreFragments: span.core_fragments?.map(range) ?? [],
      tokenFragments: span.token_fragments?.map(range) ?? [],
      origins: span.origins.map((origin) => [origin.analysis_index, origin.rules]),
    }));
  });
}

function wasmAtoms(source, matches) {
  const offset = (index) => Buffer.byteLength(source.slice(0, index));
  const range = ({ start, end }) => [offset(start), offset(end)];
  return matches.flatMap((match) => match.atoms.map((span) => ({
    core: range(span.core), token: range(span.token),
    coreFragments: span.coreFragments?.map(range) ?? [],
    tokenFragments: span.tokenFragments?.map(range) ?? [],
    origins: span.origins.map((origin) => [origin.analysisIndex, origin.rulePath]),
  })));
}

const parity = {};
try {
  for (const [name, source, query, options] of parityInputs) {
    const expected = invoke(baseline, source, query, options, "--json");
    const actual = invoke(candidate, source, query, options, "--json");
    assert.equal(actual.stdout, expected.stdout, name);
    const result = engine.search(source, query, options);
    const atoms = wasmAtoms(source, result.matches);
    assert(atoms.length > 0, name);
    assert.deepEqual(nativeAtoms(actual.stdout), atoms, name);
    parity[name] = { atoms: atoms.length, input: hash(source), result: hash(JSON.stringify(atoms)) };
  }
} finally {
  engine.free();
}

const raw = "권한을 확인했다. 사용자 입력을 검증했다.\n".repeat(24000);
const dense = compound.repeat(4000);
const workloads = [
  ["raw-count", raw, "n:권한", { scope: "raw" }, "--count"],
  ["raw-fuzzy-quiet", dense, "adj:아니다", { scope: "raw", fuzzy: true }, "--quiet"],
  ["raw-fuzzy-count", dense, "adj:아니다", { scope: "raw", fuzzy: true }, "--count"],
  ["comments-count", (comments + "\n").repeat(1800), "n:사용자 v:검증하다", { scope: "comments" }, "--count"],
];
const performanceSamples = {};
for (const [name, source, query, options, output] of workloads) {
  const samples = [[], []];
  const paths = [baseline, candidate];
  for (let run = 0; run <= 5; run += 1) {
    for (const index of run % 2 === 0 ? [0, 1] : [1, 0]) {
      const { ms, rssKiB, stdout, status } = invoke(paths[index], source, query, options, output, true);
      if (run > 0) samples[index].push({ ms, rssKiB, stdout, status });
    }
  }
  assert.equal(new Set(samples.flat().map(({ stdout, status }) => JSON.stringify([stdout, status]))).size, 1, name);
  performanceSamples[name] = { bytes: Buffer.byteLength(source), input: hash(source), samples };
}

console.log(JSON.stringify({
  resources: Object.fromEntries(resourceNames.map((name, index) => [name, hash([fullPos, component, enriched][index])])),
  parity, performanceSamples,
}, null, 2));
