import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2, 5).map(value => resolve(value));
const rounds = Number(process.argv[5] ?? 1);
const sizes = process.argv.length > 6 ? process.argv.slice(6).map(Number) : [1, 4, 8];
const directory = mkdtempSync(join(tmpdir(), "kfind-projected-verification-"));
const file = "input.md";
const unit = "**권핟**을 검증했다. ";
const builds = [["baseline", baseline], ["candidate", candidate]];
const observations = [];
const densePrecise = process.env.KFIND_BENCH_DENSE_PRECISE === "1";
const scope = process.env.KFIND_BENCH_AUTO === "1" ? [] : ["--text"];
const compound = "n:권한 v:검증하다";
const queries = densePrecise ? [compound] : [compound, `(${compound})|(n:권한 v:확인하다)`];
const policies = densePrecise ? [["--fuzzy", "--precise"]] : [["--fuzzy"], ["--fuzzy", "--precise"]];

async function run(binary, flags, query, mode) {
  const start = performance.now();
  const p = spawn("/usr/bin/time", ["-l", binary, "--data-dir", resources, ...flags,
    mode, "--", query, file], { cwd: directory, stdio: ["ignore", "pipe", "pipe"] });
  const done = once(p, "close");
  const digest = createHash("sha256");
  let stderr = "";
  let bytes = 0;
  let first = null;
  let count = "";
  p.stdout.on("data", chunk => {
    first ??= performance.now() - start;
    bytes += chunk.length;
    digest.update(chunk);
    if (mode === "--count") count += chunk.toString();
  });
  p.stderr.on("data", chunk => { stderr += chunk.toString(); });
  const [status, signal] = await done;
  assert.equal(signal, null);
  const diagnostic = stderr.match(/^kfind: [^\n]*/mu)?.[0] ?? null;
  return { status, diagnostic, first, ms: performance.now() - start, bytes,
    sha256: digest.digest("hex"), rss: Number(stderr.match(/(\d+)\s+maximum resident set size/)[1]),
    ...(mode === "--count" ? { count } : {}) };
}

function sameMatch(a, b, context) {
  const pick = ({ status, diagnostic, bytes, sha256 }) => [status, diagnostic, bytes, sha256];
  assert.deepEqual(pick(a), pick(b), JSON.stringify(context));
}

try {
  for (const mib of sizes) {
    const source = unit.repeat(Math.floor(mib * 1024 ** 2 / Buffer.byteLength(unit)));
    writeFileSync(join(directory, file), source);
    for (const query of queries) {
      for (const policy of policies) {
        const runs = { baseline: [], candidate: [] };
        const setup = { mib, policy, query };
        for (let round = 0; round <= rounds; round++) {
          const samples = {};
          for (const [name, binary] of round % 2 ? builds.toReversed() : builds) {
            samples[name] = await run(binary, [...scope, ...policy], query, "--json");
          }
          sameMatch(samples.baseline, samples.candidate, setup);
          if (round > 0) for (const [name, result] of Object.entries(samples)) runs[name].push(result);
        }
        const summary = await run(candidate, [...scope, ...policy], query, "--count");
        assert.equal(summary.status, runs.candidate[0].status);
        assert.equal(summary.diagnostic, runs.candidate[0].diagnostic);
        assert.equal(summary.count, "1\n");
        observations.push({ ...setup, inputBytes: Buffer.byteLength(source),
          inputSha256: createHash("sha256").update(source).digest("hex"), runs, summary });
      }
    }
  }
} finally {
  rmSync(directory, { force: true, recursive: true });
}
console.log(JSON.stringify(observations, null, 2));
