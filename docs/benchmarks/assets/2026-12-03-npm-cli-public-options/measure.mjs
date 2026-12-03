import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const bins = process.argv.slice(2).map((path) => resolve(path));
assert.equal(bins.length, 2, "usage: node measure.mjs BASELINE_NPM_BIN CANDIDATE_NPM_BIN");
const hash = (input) => createHash("sha256").update(input).digest("hex");
const canonical = "🙂 길을 걸었다.";
const cases = [
  ["exact", ["--exact", "v:걷다"], `${canonical}\n${canonical.normalize("NFD")}\n`.repeat(512)],
  ["broad", ["--broad", "pro:우리"], "울 아이가 먼저 나왔어요. 울 것 같다. 울타리를 고쳤다.\n".repeat(256)],
  ["literal", ["--text", "--literal", "**사용자**"], "**사용자**는 새 문서를 열었다.\n".repeat(500)],
  ["fuzzy-precise", ["--comments", "--fuzzy", "--precise", "adj:아니다"], "// 🙂 답이 아니**다면** 고친다.\n\n".repeat(64)],
];
const report = {};
for (const [name, args, input] of cases) {
  const samples = [[], []];
  for (let run = 0; run <= 5; run += 1) {
    for (const index of run % 2 === 0 ? [0, 1] : [1, 0]) {
      const start = performance.now();
      const child = spawnSync(process.execPath, [bins[index], "--json", ...args], {
        input, encoding: "utf8", maxBuffer: 8 * 1024 * 1024,
      });
      const ms = performance.now() - start;
      assert.equal(child.status, 0, child.stderr || String(child.error));
      if (run > 0) samples[index].push({ ms, output: hash(child.stdout), count: child.stdout.trimEnd().split("\n").length });
    }
  }
  assert.equal(new Set(samples.flat().map(({ output }) => output)).size, 1, name);
  report[name] = { bytes: Buffer.byteLength(input), input: hash(input), samples };
}
console.log(JSON.stringify({ binHashes: bins.map((path) => hash(readFileSync(path))), report }, null, 2));
