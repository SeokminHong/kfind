import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate && resources, "usage: node measure.mjs BASELINE CANDIDATE RESOURCES");
const directory = mkdtempSync(join(tmpdir(), "kfind-local-delimiters-"));
const query = "n:사용자 v:검증하다";
const comment = "/// 사용자\n/// 검증했다.\n";
const candidates = [
  ["paragraph", "`열린 인라인 인용\n\n", 0],
  ["crlf", "`열린 인라인 인용\r\n\r\n", 0],
  ["backtick-fence", "```rust\n/// 사용자\n/// 검증했다.\n```\n\n", null],
  ["tilde-fence", "~~~rust\n/// 사용자\n/// 검증했다.\n~~~\n\n", null],
];
const builds = [["baseline", baseline], ["candidate", candidate]];
const report = { correctness: [] };

try {
  for (const [name, before, oldCount] of candidates) {
    const source = before + comment;
    const rows = {};
    for (const [label, binary] of builds) {
      const result = spawnSync(binary, ["--data-dir", resources, "--json", "--max-gap", "1",
        "--", query, "-"], { input: source, encoding: "utf8" });
      assert.ifError(result.error);
      assert([0, 1].includes(result.status), result.stderr);
      rows[label] = result.stdout.trim().split("\n").filter(Boolean).flatMap((line) => {
        const record = JSON.parse(line);
        return record.spans.map(({ core }) => [record.absolute_byte_offset + core.start, record.absolute_byte_offset + core.end]);
      });
    }
    const start = Buffer.byteLength(before);
    const expected = [[start + 4, start + 13], [start + 18, start + 27]];
    assert.deepEqual(rows.candidate, expected, name);
    if (oldCount !== null) assert.equal(rows.baseline.length, oldCount);
    report.correctness.push({ name, expected, ...rows });
  }

  const unit = "```rust\nlet output = value;\n```\n\n" + comment + "\n";
  const source = unit.repeat(30_000);
  const path = join(directory, "local-delimiters.md");
  writeFileSync(path, source);
  const observations = { baseline: [], candidate: [] };
  for (let round = 0; round <= 5; round += 1) {
    for (const [label, binary] of round % 2 ? builds.toReversed() : builds) {
      const start = performance.now();
      const result = spawnSync("/usr/bin/time", ["-l", binary, "--data-dir", resources,
        "--count", "--max-gap", "1", "--", query, path], { encoding: "utf8" });
      const ms = performance.now() - start;
      assert.ifError(result.error);
      assert.equal(result.status, 0, result.stderr);
      assert.equal(result.stdout.trim(), "30000");
      const rss = Number(result.stderr.match(/(\d+)\s+maximum resident set size/)[1]);
      if (round) observations[label].push({ ms, rss });
    }
  }
  report.performance = { bytes: Buffer.byteLength(source), observations, matches: 30_000,
    sha256: createHash("sha256").update(source).digest("hex") };
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(report, null, 2));
