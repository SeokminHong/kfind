import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const [baseline, candidate, resources, doc] = process.argv.slice(2).map((path) => resolve(path));
const sha = (str) => createHash("sha256").update(str).digest("hex");
const plain = "일반 문서는 입력을 검증했다.\n".repeat(15_000);
const examples = "/// **사용자**의 입력을\n/// 검증**했다**.\n\n";
const docs = readFileSync(doc, "utf8");
const jobs = [
  ["plain", plain, "v:검증하다", []],
  ["plain-raw", plain, "v:검증하다", ["--raw"]],
  ["plain-first", plain, "v:검증하다", ["--quiet"]],
  ["docs", docs, "n:검색", []],
  ["expression", examples.repeat(1000), "n:사용자 v:검증하다", ["--max-gap", "8"]],
  ["literal-destination", "[링크](https://example.org)\n`검증하다`\n", "example.org", ["--literal"]],
];

function run(binary, source, args, query, time) {
  const options = ["--data-dir", resources, ...args, "--", query, "-"];
  const start = performance.now();
  const result = time
    ? spawnSync("/usr/bin/time", ["-l", binary, ...options], { input: source, encoding: "utf8" })
    : spawnSync(binary, options, { input: source, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  assert([0, 1].includes(result.status), result.stderr || String(result.error));
  return { result, elapsed: performance.now() - start };
}

const report = {};
for (const [name, source, query, options] of jobs) {
  const quiet = options.includes("--quiet");
  const spans = [baseline, candidate].map((binary) => {
    if (quiet) return [run(binary, source, options, query, false).result.status];
    const { result } = run(binary, source, ["--json", ...options], query, false);
    if (!result.stdout) return [];
    return result.stdout.trim().split("\n").map(JSON.parse).flatMap((line) =>
      line.spans.map((s) => [line.absolute_byte_offset + s.core.start, line.absolute_byte_offset + s.core.end,
        line.absolute_byte_offset + s.token.start, line.absolute_byte_offset + s.token.end]));
  });
  if (name === "docs") {
    const next = new Set(spans[1].map(JSON.stringify));
    assert(spans[0].every((span) => next.has(JSON.stringify(span))));
  } else if (name === "expression") {
    assert.equal(spans[0].length, 0);
    assert.equal(spans[1].length, 2000);
  } else {
    assert.deepEqual(spans[0], spans[1], name);
  }
  const samples = [[], []];
  const args = quiet ? options : ["--count", ...options];
  for (let step = 0; step <= 5; step += 1) {
    for (const index of step % 2 ? [1, 0] : [0, 1]) {
      const { result, elapsed } = run([baseline, candidate][index], source, args, query, true);
      const rssKiB = Number(result.stderr.match(/(\d+)\s+maximum resident set size/)[1]) / 1024;
      if (step > 0) samples[index].push({ elapsed, rssKiB, output: result.stdout.trim() });
    }
  }
  report[name] = { bytes: Buffer.byteLength(source), sha256: sha(source),
    atomCounts: spans.map((items) => items.length), samples };
}
console.log(JSON.stringify(report, null, 2));
