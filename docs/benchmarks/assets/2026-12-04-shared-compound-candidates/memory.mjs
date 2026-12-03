import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { fileURLToPath, pathToFileURL } from "node:url";
import { resolve } from "node:path";

async function observe(directory, size, phase) {
  const original = WebAssembly.Instance;
  let memory;
  let createKfind;
  try {
    WebAssembly.Instance = class extends original {
      constructor(...args) {
        super(...args);
        memory = this.exports.memory;
      }
    };
    ({ createKfind } = await import(pathToFileURL(resolve(directory, "node.js"))));
  } finally {
    WebAssembly.Instance = original;
  }
  assert(memory instanceof WebAssembly.Memory);
  const text = `${"사용자가 ".repeat(size).trimEnd()}.\n`.repeat(280);
  const query = "n:사용자 ".repeat(size).trimEnd();
  const engine = await createKfind();
  const matcher = engine.compile(query, { fuzzy: true, precise: true, maxGap: 8 });
  try {
    const search = () => phase === "first"
      ? matcher.searchFirst(text, { scope: "raw" })
      : matcher.search(text, { scope: "raw" });
    search();
    const start = performance.now();
    const result = search();
    const milliseconds = performance.now() - start;
    assert.equal(result.matches.length, phase === "first" ? 1 : 280);
    return {
      milliseconds,
      rssBytes: process.resourceUsage().maxRSS * 1024,
      wasmBytes: memory.buffer.byteLength,
      inputBytes: Buffer.byteLength(text),
      returnSha256: createHash("sha256").update(JSON.stringify(result)).digest("hex"),
    };
  } finally {
    matcher.free();
    engine.free();
  }
}

if (process.argv[2] === "--run") {
  const [, , , directory, size, phase] = process.argv;
  console.log(JSON.stringify(await observe(directory, Number(size), phase)));
} else {
  const directories = process.argv.slice(2);
  assert.equal(directories.length, 2, "usage: node memory.mjs BASELINE_PACKAGE CANDIDATE_PACKAGE");
  const report = {};
  for (const size of [2, 24]) {
    for (const phase of ["first", "all"]) {
      const samples = [[], []];
      for (let round = 0; round < 5; round += 1) {
        for (const index of round % 2 ? [1, 0] : [0, 1]) {
          const run = spawnSync(process.execPath, [fileURLToPath(import.meta.url),
            "--run", directories[index], String(size), phase], { encoding: "utf8" });
          assert.equal(run.status, 0, run.stderr || run.error?.message);
          samples[index].push(JSON.parse(run.stdout));
        }
      }
      assert(samples.flat().every(({ returnSha256 }) => returnSha256 === samples[0][0].returnSha256));
      report[`${size}-${phase}`] = samples;
    }
  }
  console.log(JSON.stringify(report, null, 2));
}
