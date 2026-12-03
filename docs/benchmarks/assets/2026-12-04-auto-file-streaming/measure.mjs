import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [base, candidate, resources] = process.argv.slice(2);
assert(base && candidate && resources, "usage: node measure.mjs BASELINE CANDIDATE RESOURCE_DIR");
const binaries = [base, candidate].map((binary) => resolve(binary));
const directory = mkdtempSync(join(tmpdir(), "kfind-auto-stream-"));
const digest = (data) => createHash("sha256").update(data).digest("hex");
const prefix = "다음 절의 참고 자료를 기록했다.\n".repeat(180_000);
const raw = "사용자가 입력을 검증했다.\n";
const formatted = "**사용자**가 입력을 검증**했다**.\n";
const plain = prefix + raw + prefix + raw;
const markdown = prefix + formatted + prefix + formatted;
const query = "n:사용자 v:검증하다";
const names = ["plain", "copy1", "copy2", "copy3"];
const work = [
  ["plain-file-quiet", ["--quiet"], ["plain"], false, null],
  ["plain-stdin-quiet", ["--quiet"], ["plain"], true, null],
  ["plain-count", ["--count"], ["plain"], false, 2],
  ["parallel-count", ["--count", "--threads", "4"], names, false, 8],
  ["markdown-count", ["--count"], ["formatted.md"], false, 2],
];
const report = {
  query,
  input: Object.fromEntries([["plain", plain, prefix], ["markdown", markdown, prefix]].map(([name, text, before]) =>
    [name, { bytes: Buffer.byteLength(text), firstLineOffset: Buffer.byteLength(before), sha256: digest(text) }])),
  resources: Object.fromEntries(["lexicon.bin", "morphology-component-compact.kfc", "predicates.enriched.tsv"]
    .map((name) => [name, digest(readFileSync(resolve(resources, name)))])),
  jobs: {},
};
try {
  for (const name of names) writeFileSync(join(directory, name), plain);
  writeFileSync(join(directory, "formatted.md"), markdown);
  for (const [label, flags, files, stdin, expected] of work) {
    const paths = stdin ? ["-"] : files.map((name) => join(directory, name));
    const observed = [[], []];
    for (let round = 0; round <= 5; round += 1) {
      for (const index of round % 2 ? [1, 0] : [0, 1]) {
        const file = stdin ? openSync(join(directory, files[0]), "r") : null;
        const start = performance.now();
        const run = spawnSync("/usr/bin/time", ["-l", binaries[index], "--data-dir", resolve(resources),
          ...flags, "--", query, ...paths], { encoding: "utf8", stdio: [file ?? "ignore", "pipe", "pipe"] });
        const milliseconds = performance.now() - start;
        if (file !== null) closeSync(file);
        assert.equal(run.status, 0, run.stderr || run.error?.message);
        if (expected !== null) {
          const count = run.stdout.trim().split("\n").reduce((sum, line) => sum + Number(line.split(":").at(-1)), 0);
          assert.equal(count, expected, label);
        }
        const rssBytes = Number(run.stderr.match(/(\d+)\s+maximum resident set size/)[1]);
        if (round > 0) observed[index].push({ milliseconds, rssBytes });
      }
    }
    report.jobs[label] = { flags, files, stdin, expected, observed };
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(report, null, 2));
