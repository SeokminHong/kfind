import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [binary, resourceDirectory, revision = "HEAD"] = process.argv.slice(2);
assert(binary && resourceDirectory, "usage: node file-workloads.mjs NATIVE_BINARY RESOURCE_DIR [REVISION]");
const root = mkdtempSync(join(tmpdir(), "kfind-file-workloads-"));
const match = "🙂 **사용자**의 입력을 검증**했다**.\n";
const neutral = "🙂 다음 절의 일반적인 참고 자료를 기록했다.\n";
const comment = `/// ${match}`;
const plain = "사용자의 입력을 검증했다.\n";
const query = "n:사용자 v:검증하다";
const source = {
  "small.md": match.repeat(40),
  "dense.md": match.repeat(340_000),
  "sparse.md": `${neutral.repeat(15700)}${match}`.repeat(16),
  "dense.rs": comment.repeat(300_000),
  "mid.rs": `/// ${neutral}`.repeat(150_000) + comment + `/// ${neutral}`.repeat(150_000),
  "plain.txt": plain.repeat(450_000),
};
const jobs = [
  ["small-auto", ["--count"], ["small.md"], null, 40],
  ["dense-auto", ["--count"], ["dense.md"], null, 340_000],
  ["sparse-text", ["--text", "--count"], ["sparse.md"], null, 16],
  ["dense-comments", ["--comments", "--count"], ["dense.rs"], null, 300_000],
  ["middle-quiet-file", ["--comments", "--quiet"], ["mid.rs"], null, null],
  ["middle-quiet-stdin", ["--comments", "--quiet"], ["-"], "mid.rs", null],
  ["parallel", ["--count", "--threads", "4"], ["dense.md", "sparse.md", "dense.rs", "dense-2.md"], null, 980_016],
  ["raw-stream", ["--raw", "--count"], ["plain.txt"], null, 450_000],
  ["kfind-documents", ["--count", "--glob", "*.md", "--glob", "*.mdx"], [], null, null],
];
const digest = (value) => createHash("sha256").update(value).digest("hex");
try {
  source["dense-2.md"] = source["dense.md"];
  for (const [name, text] of Object.entries(source)) writeFileSync(join(root, name), text);
  const project = join(root, "kfind-project");
  mkdirSync(project);
  const archive = spawnSync("git", ["archive", revision, "README.md", "site/src/documents"], { maxBuffer: 8 * 1024 ** 2 });
  assert.equal(archive.status, 0, archive.stderr.toString());
  const extracted = spawnSync("tar", ["-xf", "-", "-C", project], { input: archive.stdout });
  assert.equal(extracted.status, 0, extracted.stderr.toString());
  const report = { sources: Object.fromEntries(Object.entries(source).map(([name, text]) => [name, {
    bytes: Buffer.byteLength(text), sha256: digest(text),
  }])), repository: { revision, bytes: archive.stdout.byteLength, sha256: digest(archive.stdout) }, jobs: {} };
  for (const [name, flags, names, stdin, expected] of jobs) {
    const onRepository = name === "kfind-documents";
    const sources = onRepository ? [project] : names.map((path) => path === "-" ? path : join(root, path));
    const args = [resolve(binary), "--data-dir", resolve(resourceDirectory), ...flags,
      "--", onRepository ? "n:검색 v:사용하다" : query, ...sources];
    const samples = [];
    let counts = null;
    let diagnostics = [];
    for (let iteration = 0; iteration <= 5; iteration += 1) {
      const started = performance.now();
      const result = spawnSync("/usr/bin/time", ["-l", ...args], { encoding: "utf8", input: stdin ? source[stdin] : undefined });
      const elapsed = performance.now() - started;
      const warnings = result.stderr.split("\n").filter((line) => line.startsWith("kfind:"));
      if (onRepository && result.status === 2) {
        assert(warnings.length && warnings.every((line) => /: (partial|verification-limit)$/.test(line)), result.stderr);
        diagnostics = warnings.map((line) => line.replace(`${project}/`, "")).sort();
      } else {
        assert.equal(result.status, 0, `${name}: ${result.stderr}`);
      }
      const rss = Number(result.stderr.match(/(\d+)\s+maximum resident set size/)[1]);
      const parsed = result.stdout.trim().split("\n").filter(Boolean)
        .reduce((sum, line) => sum + Number(line.split(":").at(-1)), 0);
      if (expected !== null) assert.equal(parsed, expected, name);
      if (counts === null) counts = parsed;
      assert.equal(counts, parsed, name);
      if (iteration > 0) samples.push({ elapsed, rss });
    }
    report.jobs[name] = { counts, diagnostics, samples };
  }
  console.log(JSON.stringify(report, null, 2));
} finally {
  rmSync(root, { recursive: true, force: true });
}
