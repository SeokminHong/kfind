import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, linkSync, mkdtempSync, openSync, readFileSync, rmSync, writeFileSync, writeSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate && resources, "usage: node parallel-summary.mjs BASELINE CANDIDATE RESOURCE_DIR");

const directory = mkdtempSync(join(tmpdir(), "kfind-input-regions-"));
const query = "n:사용자 v:검증하다";
const hit = Buffer.from(" 사용자가 입력을 검증했다. ");
const filler = Buffer.from("padding ".repeat(8_192));
const size = 16 * 1024 ** 2;

function buildSource(name, matchAt) {
  const path = join(directory, `${name}.md`);
  const output = openSync(path, "w");
  const digest = createHash("sha256");
  const write = (bytes) => {
    writeSync(output, bytes);
    digest.update(bytes);
  };
  const pad = (length) => {
    for (let remaining = length; remaining > 0; remaining -= filler.length) {
      write(filler.subarray(0, remaining));
    }
  };
  try {
    if (matchAt === undefined) {
      pad(size);
    } else {
      pad(matchAt);
      write(hit);
      pad(size - matchAt - hit.length);
    }
  } finally {
    closeSync(output);
  }
  return { path, sha256: digest.digest("hex") };
}

function measure(args, expected, input) {
  const builds = { baseline, candidate };
  const samples = { baseline: [], candidate: [] };
  for (let round = 0; round <= 5; round += 1) {
    const entries = Object.entries(builds);
    for (const [key, binary] of round % 2 ? entries.toReversed() : entries) {
      const start = performance.now();
      const result = spawnSync("/usr/bin/time", ["-l", binary, "--data-dir", resources, ...args], {
        encoding: "utf8",
        input,
      });
      const ms = performance.now() - start;
      if (result.error?.code !== "EPIPE") assert.ifError(result.error);
      if (result.status === 2 && expected.presentationLimit) {
        assert.match(result.stderr, /: presentation-limit\b/);
      } else {
        assert.equal(result.status, expected.status, result.stderr);
      }
      assert.equal(expected.count === undefined ? result.stdout : result.stdout.trim().split("\n")
        .reduce((count, line) => count + Number(line.split(":").at(-1)), 0), expected.count ?? "");
      const rss = Number(result.stderr.match(/(\d+)\s+maximum resident set size/)[1]);
      if (round) samples[key].push({ ms, rss, status: result.status });
    }
  }
  return samples;
}

const report = [];
try {
  const source = buildSource("end", size - hit.length);
  const paths = [source.path];
  for (let index = 1; index < 8; index += 1) {
    const copy = join(directory, `end-${index}.md`);
    linkSync(source.path, copy);
    paths.push(copy);
  }
  for (const threads of [1, 2, 4, 8]) {
    const samples = measure(["--threads", String(threads), "--count", "--", query, ...paths],
      { count: paths.length, status: 0 });
    report.push({ operation: "count", policy: "auto", size, sha256: source.sha256, threads, files: paths.length, samples });
  }
  const commentPath = join(directory, "line-comments.rs");
  const comments = "/// 독립 문장입니다.\n".repeat(270_000) + "/// **사용자**가 입력을 검증**했다**.\n";
  writeFileSync(commentPath, comments);
  const commentSamples = measure(["--threads", "1", "--comments", "--count", "--", query, commentPath], { count: 1, status: 0 });
  report.push({ operation: "count", policy: "comments", size: Buffer.byteLength(comments),
    sha256: createHash("sha256").update(comments).digest("hex"), threads: 1, files: 1, samples: commentSamples });
  for (const [place, offset] of [["start", 0], ["middle", size / 2], ["end", size - hit.length], ["absent", undefined]]) {
    const { path, sha256 } = place === "end" ? source : buildSource(place, offset);
    for (const transport of ["file", "stdin"]) {
      const input = transport === "stdin" ? readFileSync(path) : undefined;
      const source = transport === "stdin" ? "-" : path;
      const status = offset === undefined ? 1 : 0;
      for (const binary of [baseline, candidate]) {
        const result = spawnSync(binary, ["--data-dir", resources, "--count", "--", query, source], {
          encoding: "utf8", input,
        });
        assert.ifError(result.error);
        if (result.status === 2) assert.match(result.stderr, /: presentation-limit\b/);
        else assert.equal(result.status, status, result.stderr);
        assert.equal(Number(result.stdout.trim()), offset === undefined ? 0 : 1);
      }
      const samples = measure(["--quiet", "--", query, source], { status, presentationLimit: true }, input);
      report.push({ operation: "quiet", policy: "auto", size, sha256, place, transport, samples });
    }
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(report, null, 2));
