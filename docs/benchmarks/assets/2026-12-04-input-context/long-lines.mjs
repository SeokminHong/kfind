import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, rmSync, writeSync } from "node:fs";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";

const [baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate && resources, "usage: node long-lines.mjs BASELINE CANDIDATE RESOURCES");
const directory = mkdtempSync(join(tmpdir(), "kfind-unbroken-lines-"));
const query = "n:사용자 v:검증하다";
const suffix = Buffer.from(" 사용자가 입력을 검증했다.\n");
const builds = [["baseline", baseline], ["candidate", candidate]];
const rows = [];
try {
  for (const [shape, unit] of [["hangul", "본문"], ["latin", "some other text "]]) {
    const chunk = Buffer.from(unit.repeat(4_096));
    for (const size of [16, 256]) {
      const file = join(directory, "long.md");
      const descriptor = openSync(file, "w");
      const sha = createHash("sha256");
      const write = (buffer) => {
        writeSync(descriptor, buffer);
        sha.update(buffer);
      };
      const bodyBytes = Math.floor((size * 1024 ** 2 - suffix.length) / Buffer.byteLength(unit))
        * Buffer.byteLength(unit);
      try {
        for (let remaining = bodyBytes; remaining > 0; remaining -= chunk.length) {
          write(chunk.subarray(0, remaining));
        }
        write(suffix);
      } finally {
        closeSync(descriptor);
      }
      const sha256 = sha.digest("hex");
      for (const scope of ["auto", "raw"]) {
        const runs = { baseline: [], candidate: [] };
        for (let round = 0; round <= 5; round += 1) {
          for (const [key, binary] of round % 2 ? builds.toReversed() : builds) {
            const args = ["--data-dir", resources, "--count"];
            if (scope === "raw") args.push("--raw");
            const start = performance.now();
            const result = spawnSync("/usr/bin/time", ["-l", binary, ...args, "--", query, file], { encoding: "utf8" });
            const ms = performance.now() - start;
            assert.ifError(result.error);
            assert.equal(result.status, 0, result.stderr);
            assert.equal(result.stdout.trim(), "1");
            const rss = Number(result.stderr.match(/(\d+)\s+maximum resident set size/)[1]);
            if (round) runs[key].push({ ms, rss });
          }
        }
        rows.push({ shape, bytes: bodyBytes + suffix.length, size, scope, sha256, runs });
      }
    }
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(rows, null, 2));
