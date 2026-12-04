import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { createReadStream, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate && resources, "usage: node measure.mjs BASELINE CANDIDATE RESOURCES");
const builds = [["baseline", baseline], ["candidate", candidate]];
const directory = mkdtempSync(join(tmpdir(), "kfind-input-context-"));
const filler = "독립 문장입니다.\r\n";
const match = "다시 **걸**었다.\r\n";
const query = "v:걷다";
const hash = (value) => createHash("sha256").update(value).digest("hex");

function run(binary, path, transport) {
  const start = performance.now();
  return new Promise((resolve, reject) => {
    const target = transport === "file" ? path : "-";
    const child = spawn("/usr/bin/time", ["-l", binary, "--data-dir", resources, "--json",
      "--context", "4", "--", query, target]);
    const stdout = [];
    const stderr = [];
    let firstOutputMs;
    child.on("error", reject);
    child.stdout.on("data", (chunk) => {
      firstOutputMs ??= performance.now() - start;
      stdout.push(chunk);
    });
    child.stderr.on("data", (chunk) => stderr.push(chunk));
    child.stdin.on("error", reject);
    if (transport === "stdin") {
      const file = createReadStream(path);
      file.on("error", reject);
      file.pipe(child.stdin);
    } else {
      child.stdin.end();
    }
    child.on("close", (status) => {
      const ms = performance.now() - start;
      resolve({ status, firstOutputMs, ms, output: Buffer.concat(stdout), diagnostics: Buffer.concat(stderr).toString() });
    });
  });
}

const observations = [];
try {
  for (const size of [1, 16, 64]) {
    const repetitions = Math.floor(size * 1024 ** 2 / Buffer.byteLength(filler));
    const source = filler.repeat(1_200) + match
      + filler.repeat(Math.floor(repetitions / 2)) + match
      + filler.repeat(Math.ceil(repetitions / 2)) + match + filler.repeat(4);
    const path = join(directory, `context-${size}.md`);
    writeFileSync(path, source);
    for (const transport of size === 16 ? ["file", "stdin"] : ["file"]) {
      const runs = { baseline: [], candidate: [] };
      let gold;
      for (let round = 0; round <= 5; round++) {
        for (const [label, binary] of round % 2 ? builds.toReversed() : builds) {
          const { status, firstOutputMs, ms, output, diagnostics } = await run(binary, path, transport);
          assert.equal(status, 0, diagnostics);
          gold ??= output;
          assert(output.equals(gold), `${size} ${transport} ${label}: output differs`);
          assert(firstOutputMs > 0);
          const rss = Number(diagnostics.match(/(\d+)\s+maximum resident set size/)[1]);
          if (round) runs[label].push({ firstOutputMs, ms, rss });
        }
      }
      observations.push({ size, bytes: Buffer.byteLength(source), transport, inputSha256: hash(source),
        outputSha256: hash(gold), records: gold.toString().trimEnd().split("\n").length, runs });
    }
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(observations, null, 2));
