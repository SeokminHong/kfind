import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const file = fileURLToPath(import.meta.url);
const sides = ["baseline", "integration"];
const hash = (value) => createHash("sha256").update(value).digest("hex");
const workloads = [
  {
    name: "standard",
    text: "사용자의 입력을 검증했다.\n권한을 확인한 뒤 원문을 저장한다.\n".repeat(256),
    query: "n:사용자 v:검증하다",
    queryOptions: {},
    sourceOptions: {},
  },
  {
    name: "fuzzy-precise",
    text: "/// 답이 아니라면 고친다.\n\n/// 🙂 답이 아니**다면** 고친다.\n\n".repeat(80),
    query: "adj:아니다",
    queryOptions: { fuzzy: true, precise: true },
    sourceOptions: { scope: "comments", extension: "rs" },
  },
];

if (process.argv[2] !== "--sample") {
  const packagePaths = process.argv.slice(2).map((path) => resolve(path));
  if (packagePaths.length !== sides.length) {
    throw new Error("usage: node measure.mjs BASELINE_PACKAGE_DIRECTORY CANDIDATE_PACKAGE_DIRECTORY");
  }
  const report = Object.fromEntries(sides.map((name) => [name, []]));
  for (let run = 0; run < 5; run += 1) {
    for (const name of run % 2 === 0 ? sides : sides.toReversed()) {
      const pkg = packagePaths[sides.indexOf(name)];
      const processResult = spawnSync(process.execPath, [file, "--sample", pkg], { encoding: "utf8" });
      if (processResult.status !== 0) throw new Error(processResult.stderr || String(processResult.error));
      report[name].push(JSON.parse(processResult.stdout));
    }
  }
  console.log(JSON.stringify(report, null, 2));
} else {
  const pkg = process.argv[3];
  const { createKfind } = await import(pathToFileURL(resolve(pkg, "node.js")));
  const engine = await createKfind();
  const results = [];
  for (const { name, text, query, queryOptions, sourceOptions } of workloads) {
    const warm = engine.compile(query, queryOptions);
    const result = warm.search(text, sourceOptions);
    warm.free();
    const started = performance.now();
    for (let i = 0; i < 30; i += 1) engine.compile(query, queryOptions).free();
    const compile = (performance.now() - started) / 30;
    const matcher = engine.compile(query, queryOptions);
    const searchStarted = performance.now();
    for (let i = 0; i < 10; i += 1) matcher.search(text, sourceOptions);
    const search = (performance.now() - searchStarted) / 10;
    matcher.free();
    results.push({
      name, compile, search, bytes: Buffer.byteLength(text), inputHash: hash(text),
      resultHash: hash(JSON.stringify(result)), count: result.matches.length,
    });
  }
  engine.free();
  const wasm = readFileSync(resolve(pkg, "node/kfind_bg.wasm"));
  const component = readFileSync(resolve(pkg, "assets/morphology-component-compact.kfc"));
  const enriched = readFileSync(resolve(pkg, "assets/predicates.enriched.tsv"));
  console.log(JSON.stringify({
    results, wasmBytes: wasm.length, wasmHash: hash(wasm),
    componentHash: hash(component), enrichedHash: hash(enriched),
  }));
}
