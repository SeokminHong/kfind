import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL, fileURLToPath } from "node:url";

const text = "🙂 마른 길을 걸었다. 다시 걸었다.";
const query = "v:걷다";
const hash = (input) => createHash("sha256").update(input).digest("hex");
const runner = fileURLToPath(import.meta.url);

if (process.argv[2] === "--child") {
  const start = performance.now();
  const { createKfind } = await import(pathToFileURL(resolve(process.argv[3], "node.js")));
  const imported = performance.now();
  const engine = await createKfind();
  try {
    const initialized = performance.now();
    const matcher = engine.compile(query, { mode: "exact" });
    try {
      const compiled = performance.now();
      const result = matcher.search(text, { scope: "raw" });
      const searched = performance.now();
      assert.equal(result.matches.length, 2);
      console.log(JSON.stringify({ imported: imported - start, initialized: initialized - imported,
        compiled: compiled - initialized, first: searched - compiled, result,
        rssKiB: process.resourceUsage().maxRSS }));
    } finally {
      matcher.free();
    }
  } finally {
    engine.free();
  }
} else {
  const paths = process.argv.slice(2).map((path) => resolve(path));
  assert.equal(paths.length, 2);
  const samples = [[], []];
  for (let step = 0; step <= 5; step += 1) {
    for (const index of step % 2 ? [1, 0] : [0, 1]) {
      const result = spawnSync(process.execPath, [runner, "--child", paths[index]], { encoding: "utf8" });
      assert.equal(result.status, 0, result.stderr);
      if (step > 0) samples[index].push(JSON.parse(result.stdout));
    }
  }
  for (const group of samples) for (const { result } of group) assert.deepEqual(result, samples[0][0].result);
  const wasm = paths.map((path) => hash(readFileSync(resolve(path, "node/kfind_bg.wasm"))));
  console.log(JSON.stringify({ textHash: hash(text), wasm, samples }, null, 2));
}
