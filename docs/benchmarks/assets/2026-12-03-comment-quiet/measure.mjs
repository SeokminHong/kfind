import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate && resources, "usage: node measure.mjs BASELINE CANDIDATE DATA_DIR");
const directory = mkdtempSync(join(tmpdir(), "kfind-comment-quiet-"));
const filler = "/// 한국어 입력을 처리하는 모듈이다.\n";
const hit = "/// 🙂 **사용자**의 입력을 검증**했다**.\n";
const query = "n:사용자 v:검증하다";
const workloads = [
  ["midpoint", filler.repeat(160_000) + hit + filler.repeat(160_000), false, 0],
  ["stdin-midpoint", filler.repeat(160_000) + hit + filler.repeat(160_000), true, 0],
  ["initial", hit + filler.repeat(320_000), false, 0],
  ["no-hit", filler.repeat(320_000), false, 1],
  ["small-quoted-code", 'let code = r#"/// 사용자의 입력을 검증했다."#;\n', false, 1],
];
const report = {};
try {
  for (const [name, input, stdin, status] of workloads) {
    const path = join(directory, `${name}.rs`);
    if (!stdin) writeFileSync(path, input);
    const samples = [[], []];
    for (let run = 0; run <= 5; run += 1) {
      for (const index of run % 2 ? [1, 0] : [0, 1]) {
        const started = performance.now();
        const result = spawnSync("/usr/bin/time", ["-l", [baseline, candidate][index],
          "--data-dir", resources, "--comments", "--quiet", "--max-gap", "8", "--", query,
          stdin ? "-" : path], { input: stdin ? input : undefined, cwd: directory, encoding: "utf8" });
        const elapsedMs = performance.now() - started;
        assert.equal(result.status, status, result.stderr || String(result.error));
        assert.equal(result.stdout, "", name);
        const rssKiB = Number(result.stderr.match(/(\d+)\s+maximum resident set size/)[1]) / 1024;
        if (run > 0) samples[index].push({ elapsedMs, rssKiB });
      }
    }
    report[name] = {
      bytes: Buffer.byteLength(input),
      hash: createHash("sha256").update(input).digest("hex"),
      status,
      samples,
    };
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(report, null, 2));
