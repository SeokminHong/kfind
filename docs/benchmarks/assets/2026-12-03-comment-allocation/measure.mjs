import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [base, candidate, data, realRepo] = process.argv.slice(2).map((path) => resolve(path));
assert(base && candidate && data && realRepo,
  "usage: node measure.mjs BASELINE CANDIDATE DATA_DIR REPOSITORY");
const directory = mkdtempSync(join(tmpdir(), "kfind-comment-allocation-"));
const hash = (data) => createHash("sha256").update(data).digest("hex");
const fill = "/// 🙂 **사용자**의 입력을 처리하는 모듈이다.\n";
const hit = "/// **사용자**의 입력을\n/// 검증**했다**.\n";
const chunk = fill.repeat(8_400) + hit;
const dense = "/// 🙂 **사용자**의 입력을 검증**했다**.\n".repeat(280_000);
const sparse = chunk.repeat(35);
const profileSource = process.env.KFIND_PROFILE_COMMENT_SOURCE;
if (profileSource) writeFileSync(profileSource, dense);

function file(name, value) {
  const path = join(directory, name);
  writeFileSync(path, value);
  return path;
}

const sources = [
  ["dense-file", dense, [file("dense.rs", dense)], [], "--comments", "n:사용자 v:검증하다"],
  ["sparse-file", sparse, [file("sparse.rs", sparse)], [], "--comments", "n:사용자 v:검증하다"],
  ["dense-stdin", dense, ["-"], [], "--comments", "n:사용자 v:검증하다"],
  ["multiple", sparse, Array.from({ length: 4 }, (_, index) => file(`multi-${index}.rs`, sparse)),
    ["--threads", "4"], "--comments", "n:사용자 v:검증하다"],
  ["small-repository", readFileSync(realRepo), [realRepo], [], "--text", "n:검색"],
  ["markdown", dense.replaceAll("/// ", ""), ["-"], [], "--text", "n:사용자 v:검증하다"],
];
const result = {};
try {
  for (const [name, input, paths, extra, scope, query] of sources) {
    const stdin = paths[0] === "-" ? input : undefined;
    const args = ["--data-dir", data, scope, "--sort", "path", "--max-gap", "8", ...extra];
    const run = (binary, format, time = false, stdout = "pipe") => {
      const flags = [...args, format, "--", query, ...paths];
      const start = performance.now();
      const process = time
        ? spawnSync("/usr/bin/time", ["-l", binary, ...flags], { input: stdin, encoding: "utf8" })
        : spawnSync(binary, flags, { input: stdin, encoding: "utf8", stdio: ["pipe", stdout, "pipe"] });
      const ms = performance.now() - start;
      assert([0, 1].includes(process.status), process.stderr || String(process.error));
      return { ms, process };
    };
    const saved = join(directory, "results.jsonl");
    const digests = [base, candidate].map((binary) => {
      const fd = openSync(saved, "w");
      try {
        run(binary, "--json", false, fd);
      } finally {
        closeSync(fd);
      }
      const digest = spawnSync("shasum", ["-a", "256", saved], { encoding: "utf8" });
      assert.equal(digest.status, 0, digest.stderr);
      return digest.stdout.split(" ")[0];
    });
    assert.equal(digests[0], digests[1], name);
    const samples = [[], []];
    for (let step = 0; step <= 5; step += 1) {
      for (const index of step % 2 ? [1, 0] : [0, 1]) {
        const { ms, process } = run([base, candidate][index], "--count", true);
        const rssKiB = Number(process.stderr.match(/(\d+)\s+maximum resident set size/)[1]) / 1024;
        if (step > 0) samples[index].push({ ms, rssKiB, count: process.stdout.trim() });
      }
    }
    result[name] = { inputHash: hash(input), bytes: Buffer.byteLength(input), files: paths.length, resultHash: digests[0], samples };
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(result, null, 2));
