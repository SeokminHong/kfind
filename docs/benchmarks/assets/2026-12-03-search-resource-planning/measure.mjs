import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const workloads = {
  "exact": ["길을 걸었다.", "v:걷다", { mode: "exact" }],
  "broad-literal-atom": ["config=npm", "lit:npm", { mode: "broad" }],
  "broad-component": ["울 아이가 먼저 나왔어요. 울 것 같다. 울타리를 고쳤다.", "pro:우리", { mode: "broad" }],
  "smart-required-component": ["매우 빠르다.", "adv:매우", {}],
};
const hash = (value) => createHash("sha256").update(value).digest("hex");

if (process.argv[2] === "--sample") {
  const [pkg, workload] = process.argv.slice(3);
  const [text, query, options] = workloads[workload];
  const { createKfind } = await import(pathToFileURL(resolve(pkg, "node.js")));

  const started = performance.now();
  const engine = await createKfind();
  const init = performance.now() - started;
  const searchStarted = performance.now();
  const result = engine.search(text, query, options);
  const firstSearch = performance.now() - searchStarted;
  engine.free();
  console.log(JSON.stringify({
    init, firstSearch, inputHash: hash(text), resultHash: hash(JSON.stringify(result)),
    count: result.matches.length,
  }));
} else {
  const paths = process.argv.slice(2).map((path) => resolve(path));
  if (paths.length !== 2) {
    throw new Error("usage: node measure.mjs BASELINE_PACKAGE_DIRECTORY CANDIDATE_PACKAGE_DIRECTORY");
  }
  const file = fileURLToPath(import.meta.url);
  const report = paths.map((pkg) => ({
    wasm: hash(readFileSync(resolve(pkg, "node/kfind_bg.wasm"))),
    component: hash(readFileSync(resolve(pkg, "assets/morphology-component-compact.kfc"))),
    enriched: hash(readFileSync(resolve(pkg, "assets/predicates.enriched.tsv"))),
    results: {},
  }));
  for (const workload of Object.keys(workloads)) {
    const samples = [[], []];
    for (let run = 0; run <= 5; run += 1) {
      for (const index of run % 2 === 0 ? [0, 1] : [1, 0]) {
        const child = spawnSync(process.execPath, [file, "--sample", paths[index], workload], { encoding: "utf8" });
        if (child.status !== 0) throw new Error(child.stderr || String(child.error));
        if (run > 0) samples[index].push(JSON.parse(child.stdout));
      }
    }
    for (const [index, result] of report.entries()) result.results[workload] = samples[index];
  }
  console.log(JSON.stringify(report, null, 2));
}
