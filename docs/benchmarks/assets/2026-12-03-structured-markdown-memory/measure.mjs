import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";

const paths = process.argv.slice(2).map((path) => resolve(path));
assert.equal(paths.length, 4, "usage: node measure.mjs BASELINE CANDIDATE DATA_DIR CORPUS_ROOT");
const [baseline, candidate, data, corpus] = paths;
const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");
const query = "n:사용자 v:검증하다";
const markdownLine = "🙂 **사용자**의 입력을\t\t검증**했다**.\n";
const commentLine = `/// ${markdownLine}`;
const plainComment = "/// 한국어 입력을 처리하는 모듈이다.\n";
const write = (name, source) => {
  const path = join(directory, name);
  writeFileSync(path, source);
  return path;
};

function run(binary, options, input) {
  const before = performance.now();
  const result = spawnSync("/usr/bin/time", [
    "-l", binary, "--data-dir", data, "--max-gap", "8", ...options,
  ], { input, cwd: directory, encoding: "utf8", maxBuffer: 8 * 1024 * 1024 });
  assert.equal(result.status, 0, result.stderr || String(result.error));
  const elapsedMs = performance.now() - before;
  const memory = result.stderr.match(/(\d+)\s+maximum resident set size/);
  assert(memory, result.stderr);
  return {
    elapsedMs, rssKiB: Number(memory[1]) / 1024,
    output: result.stdout,
  };
}

const directory = mkdtempSync(join(tmpdir(), "kfind-structured-memory-"));
try {
  const denseMarkdown = markdownLine.repeat(350_000);
  const denseComments = write("dense.rs", commentLine.repeat(325_000));
  const sparseComments = write("sparse.rs", (plainComment.repeat(200) + commentLine).repeat(1_600));
  const middle = write("middle.rs",
    `${plainComment.repeat(160_000)}${commentLine}${plainComment.repeat(160_000)}`);
  const small = write("small.md", markdownLine.repeat(12));
  const actual = join(corpus, "site/src/documents/ko/internals/architecture.mdx");
  const workloads = [
    ["markdown-dense-stdin-count", ["--text", "--count", query, "-"], denseMarkdown],
    ["comments-dense-file-count", ["--comments", "--count", query, denseComments]],
    ["comments-sparse-file-count", ["--comments", "--count", query, sparseComments]],
    ["comments-midpoint-file-quiet", ["--comments", "--quiet", query, middle]],
    ["comments-files-count", ["--threads", "2", "--comments", "--count", query, denseComments, sparseComments]],
    ["markdown-small-file-count", ["--text", "--count", query, small]],
    ["repository-document-count", ["--text", "--count", "n:검색", actual]],
  ];
  const report = {};
  for (const [name, args, input] of workloads) {
    const samples = [[], []];
    for (let step = 0; step <= 5; step += 1) {
      for (const index of step % 2 === 0 ? [0, 1] : [1, 0]) {
        const sample = run([baseline, candidate][index], args, input);
        if (step > 0) samples[index].push(sample);
      }
    }
    const outputs = samples.flat().map(({ output }) => output.split("\n").sort().join("\n"));
    assert.equal(new Set(outputs).size, 1, name);
    report[name] = {
      input: input === undefined
        ? args.filter((arg) => arg.startsWith("/")).map((path) => {
          const bytes = readFileSync(path);
          return { name: basename(path), bytes: bytes.length, hash: hash(bytes) };
        })
        : [{ name: "stdin", bytes: Buffer.byteLength(input), hash: hash(input) }],
      samples,
    };
  }
  console.log(JSON.stringify(report, null, 2));
} finally {
  rmSync(directory, { recursive: true, force: true });
}
