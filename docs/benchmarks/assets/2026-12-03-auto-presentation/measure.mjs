import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate && resources, "usage: node measure.mjs BASELINE CANDIDATE DATA_DIR");
const workspace = mkdtempSync(join(tmpdir(), "kfind-auto-presentation-"));
const formats = { md: "🙂 **사용자**의 입력을 검증**했다**.\n", rs: "/// 🙂 **사용자**의 입력을 검증**했다**.\n" };
const report = {};
const options = ["--data-dir", resources, "--max-gap", "8"];
const query = "n:사용자 v:검증하다";
try {
  for (const [extension, line] of Object.entries(formats)) {
    const input = join(workspace, `source.${extension}`);
    const output = join(workspace, "matches.jsonl");
    writeFileSync(input, line.repeat(5_000));
    const signatures = [baseline, candidate].map((binary) => {
      const fd = openSync(output, "w");
      try {
        const result = spawnSync(binary, [...options, "--json", "--", query, input],
          { stdio: ["ignore", fd, "pipe"], encoding: "utf8" });
        assert.equal(result.status, 0, result.stderr);
      } finally {
        closeSync(fd);
      }
      return spawnSync("shasum", ["-a", "256", output], { encoding: "utf8" }).stdout.split(" ")[0];
    });
    assert.equal(signatures[0], signatures[1]);
    const large = line.repeat(180_000);
    writeFileSync(input, large);
    const operations = {};
    for (const flag of ["--count", "--quiet"]) {
      const samples = [[], []];
      for (let run = 0; run <= 5; run += 1) {
        for (const index of run % 2 ? [1, 0] : [0, 1]) {
          const start = performance.now();
          const result = spawnSync("/usr/bin/time", ["-l", [baseline, candidate][index], flag,
            ...options, "--", query, input], { encoding: "utf8" });
          assert.equal(result.status, 0, result.stderr);
          if (flag === "--count") assert.equal(Number(result.stdout.trim()), 180_000);
          const rss = Number(result.stderr.match(/(\d+)\s+maximum resident set size/)[1]);
          if (run > 0) samples[index].push({ elapsed: performance.now() - start, rss });
        }
      }
      operations[flag] = samples;
    }
    report[extension] = { signatures, bytes: Buffer.byteLength(large), sha256: createHash("sha256").update(large).digest("hex"), operations };
  }
} finally {
  rmSync(workspace, { recursive: true, force: true });
}
console.log(JSON.stringify(report));
