import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, rmSync, writeSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate && resources);
const directory = mkdtempSync(join(tmpdir(), "kfind-sparse-scaling-"));
const kibibyte = 1024;
const mebibyte = kibibyte ** 2;
const query = "n:사용자 v:검증하다";
const match = Buffer.from("사용자가 입력을 검증했다.\n");
const repeated = (block) => Buffer.from(block.repeat(Math.ceil(64 * kibibyte / block.length)));
const sparse = {
  plain: repeated("A separate sentence about a different topic.\n"),
  long: repeated("some other text "),
};
const samples = [];
try {
  for (const [shape, filler] of Object.entries(sparse)) {
    for (const size of [1, 4, 16, 64, 256]) {
      const path = join(directory, shape === "long" ? "single-line.md" : "plain.txt");
      const output = openSync(path, "w");
      const hash = createHash("sha256");
      const write = (bytes) => {
        writeSync(output, bytes);
        hash.update(bytes);
      };
      try {
        let remaining = size * mebibyte - match.length - 1;
        while (remaining > 0) {
          const chunk = filler.subarray(0, remaining);
          write(chunk);
          remaining -= chunk.length;
        }
        write(Buffer.from(shape === "long" ? " " : "\n"));
        write(match);
      } finally {
        closeSync(output);
      }
      const sha256 = hash.digest("hex");
      for (const scope of ["auto", "raw"]) {
        const builds = [["baseline", baseline], ["candidate", candidate]];
        const observations = { baseline: [], candidate: [] };
        for (let round = 0; round <= 5; round += 1) {
          for (const [key, binary] of round % 2 ? builds.toReversed() : builds) {
            const args = ["--data-dir", resources, "--count", "--threads", "1"];
            if (scope === "raw") args.push("--raw");
            const start = performance.now();
            const result = spawnSync("/usr/bin/time", ["-l", binary, ...args, "--", query, path], {
              encoding: "utf8",
            });
            const ms = performance.now() - start;
            assert([0, 2].includes(result.status), result.stderr);
            assert.equal(result.stdout.trim(), "1");
            if (round) {
              const rss = Number(result.stderr.match(/(\d+)\s+maximum resident set size/)[1]);
              observations[key].push({ ms, rss, status: result.status });
            }
          }
        }
        samples.push({ shape, size, sha256, scope, observations });
      }
    }
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(samples, null, 2));
