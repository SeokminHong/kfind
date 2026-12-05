import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, createReadStream, mkdtempSync, openSync, rmSync, writeSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";

const [baseline, candidate, resources, corpus] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate && resources && corpus,
  "usage: node p2-natural-scale.mjs BASELINE CANDIDATE RESOURCES WIKI_JSONL");
const directory = mkdtempSync(join(tmpdir(), "kfind-natural-scale-"));
const query = "걷다";

async function materialize(path, limit) {
  const file = openSync(path, "w");
  const hash = createHash("sha256");
  let bytes = 0;
  let pages = 0;
  try {
    const lines = createInterface({ input: createReadStream(corpus), crlfDelay: Infinity });
    for await (const line of lines) {
      const page = Buffer.from(JSON.parse(line).text + "\n");
      if (bytes + page.length > limit) break;
      assert.equal(writeSync(file, page), page.length);
      hash.update(page);
      bytes += page.length;
      pages += 1;
    }
    assert(bytes >= limit * 0.95, "the corpus did not reach the requested size");
    return { bytes, pages, sha256: hash.digest("hex") };
  } finally {
    closeSync(file);
  }
}

function measure(binary, mode, target) {
  const options = mode === "auto" ? [] : ["--raw", ...(mode === "literal" ? ["--literal"] : [])];
  const started = performance.now();
  return new Promise((complete, reject) => {
    const child = spawn("/usr/bin/time", [
      "-l", binary, "--data-dir", resources, "--threads", "1", "--count",
      ...options, "--", query, target,
    ], { cwd: directory, stdio: ["ignore", "pipe", "pipe"] });
    let count = "";
    let stderr = "";
    child.stdout.setEncoding("utf8").on("data", (part) => { count += part; });
    child.stderr.setEncoding("utf8").on("data", (part) => { stderr += part; });
    child.on("error", reject);
    child.on("close", (exit, signal) => {
      assert.equal(signal, null);
      complete({
        exit, count, ms: performance.now() - started,
        rss: Number(stderr.match(/(\d+)\s+maximum resident set size/)?.[1]),
        diagnostics: stderr.split("\n").filter((line) => line.startsWith("kfind:")),
      });
    });
  });
}

try {
  const builds = [["baseline", baseline], ["candidate", candidate]];
  for (const mib of [100, 1024]) {
    const target = "natural.txt";
    const input = await materialize(join(directory, target), mib * 1024 ** 2);
    for (const mode of ["literal", "raw", "auto"]) {
      for (let round = 0; round <= 5; round += 1) {
        for (const [build, binary] of round % 2 ? builds.toReversed() : builds) {
          const result = await measure(binary, mode, target);
          console.log(JSON.stringify({ mib, input, mode, query, build, round, ...result }));
        }
      }
    }
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
