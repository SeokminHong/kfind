import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const hash = (value) => createHash("sha256").update(value).digest("hex");
const workloads = [
  ["literal", "🙂 [[사용자]]", "[[사용자]]", { mode: "literal" }],
  ["exact", "길을 걸었다. " + "길을 걸었다.".normalize("NFD"), "v:걷다", { mode: "exact" }],
  ["broad", "울 아이가 먼저 나왔어요. 울 것 같다. 울타리를 고쳤다.", "pro:우리", { mode: "broad" }],
  ["smart", "매우 빠르다. 매우 친절하다.", "adv:매우", {}],
  ["precise", "🙂 사과를 먹었다. 답이 아니라면 고친다.", "v:먹다", { precise: true }],
  ["fuzzy-precise", "/// 🙂 답이 아니**다면** 고친다.", "adj:아니다 (v:걷다 | v:고치다)",
    { fuzzy: true, precise: true, scope: "comments" }],
];

async function factory(path) {
  return (await import(pathToFileURL(resolve(path, "node.js")))).createKfind;
}

function byteOffset(input, units) {
  return Buffer.byteLength(input.slice(0, units));
}

function jsAtoms(input, result) {
  const byte = ({ start, end }) => [byteOffset(input, start), byteOffset(input, end)];
  return result.matches.flatMap((match) => match.atoms.map((atom) => [
    byte(atom.core), byte(atom.token), atom.coreFragments?.map(byte) ?? [],
    atom.tokenFragments?.map(byte) ?? [],
  ]));
}

function nativeAtoms(native, profile, source, query, options) {
  const args = ["--data-dir", profile, "--json"];
  for (const option of [options.mode, options.scope]) if (option) args.push(`--${option}`);
  if (options.fuzzy) args.push("--fuzzy");
  if (options.precise) args.push("--precise");
  const result = spawnSync(native, [...args, "--", query, "-"], { input: source, encoding: "utf8" });
  assert.equal(result.status, 0, result.stderr);
  return result.stdout.trim().split("\n").flatMap((line) => {
    const record = JSON.parse(line);
    const at = record.absolute_byte_offset;
    const byte = ({ start, end }) => [at + start, at + end];
    return record.spans.map((atom) => [
      byte(atom.core), byte(atom.token), atom.core_fragments?.map(byte) ?? [],
      atom.token_fragments?.map(byte) ?? [],
    ]);
  });
}

async function single(path) {
  const createKfind = await factory(path);
  const start = performance.now();
  const engine = await createKfind();
  const initialize = performance.now() - start;
  try {
    const measurements = {};
    for (const [name, source, query, options] of workloads) {
      const { scope, ...queryOptions } = options;
      const begin = performance.now();
      const matcher = engine.compile(query, queryOptions);
      const compile = performance.now() - begin;
      try {
        const search = performance.now();
        const sourceOptions = scope ? { scope } : undefined;
        const first = matcher.search(source, sourceOptions);
        const firstSearch = performance.now() - search;
        const warm = performance.now();
        for (let index = 0; index < 25; index += 1) matcher.search(source, sourceOptions);
        const repeatedMean = (performance.now() - warm) / 25;
        measurements[name] = {
          compile, firstSearch, repeatedMean, result: hash(JSON.stringify(jsAtoms(source, first))),
        };
      } finally {
        matcher.free();
      }
    }
    return { initialize, measurements, rssKiB: process.resourceUsage().maxRSS };
  } finally {
    engine.free();
  }
}

if (process.argv[2] === "--child") {
  console.log(JSON.stringify(await single(process.argv[3])));
} else {
  const [baseline, candidate, native, profile] = process.argv.slice(2).map((path) => resolve(path));
  assert(baseline && candidate && native && profile, "usage: node measure.mjs BASELINE CANDIDATE NATIVE DATA_DIR");
  const createKfind = await factory(candidate);
  const parity = {};
  for (const [name, source, query, options] of workloads) {
    const cold = await createKfind();
    const warm = await createKfind();
    try {
      warm.search("매우 빠르다.", "adv:매우");
      warm.search("길을 걸었다.", "v:걷다", { precise: true });
      const first = cold.search(source, query, options);
      assert(first.matches.length, name);
      assert.deepEqual(warm.search(source, query, options), first, name);
      const { scope, ...queryOptions } = options;
      const prepared = warm.compile(query, queryOptions);
      try {
        assert.deepEqual(prepared.search(source, { scope }), first, name);
        assert.deepEqual(prepared.search(source, { scope }), first, name);
      } finally {
        prepared.free();
      }
      const atoms = jsAtoms(source, first);
      assert.deepEqual(nativeAtoms(native, profile, source, query, options), atoms, name);
      assert.equal(first.progress.precisionProfile, options.precise ? "syntax-and-frames" : undefined);
      parity[name] = { count: atoms.length, input: hash(source), result: hash(JSON.stringify(atoms)) };
    } finally {
      cold.free();
      warm.free();
    }
  }
  const samples = [[], []];
  for (let run = 0; run <= 5; run += 1) {
    for (const index of run % 2 ? [1, 0] : [0, 1]) {
      const child = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--child", [baseline, candidate][index]],
        { encoding: "utf8" });
      assert.equal(child.status, 0, child.stderr);
      if (run > 0) samples[index].push(JSON.parse(child.stdout));
    }
  }
  console.log(JSON.stringify({ parity, wasm: [baseline, candidate].map((path) => {
    const bytes = readFileSync(resolve(path, "node/kfind_bg.wasm"));
    return { hash: hash(bytes), size: bytes.length };
  }), samples }, null, 2));
}
