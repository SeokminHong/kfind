import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, rmSync, writeSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { utf8JsonWithoutEncoding } from "./encoding-aware-json.mjs";

const [baseline, candidate, resources] = process.argv.slice(2).map((entry) => resolve(entry));
assert(baseline && candidate && resources, "usage: node plain-line-output-audit.mjs BASELINE CANDIDATE RESOURCE_DIR");
const profile = process.argv[5] === "profile";
const summary = process.argv[5] === "count";
const json = process.argv[5] === "json";
const verifyProgress = process.argv[5] === "progress";
const directory = mkdtempSync(join(tmpdir(), "kfind-line-audit-"));
const observations = [];
try {
  const path = join(directory, "source.txt");
  const bytes = 256 * 1024 ** 2;
  const padding = Buffer.from("padding ".repeat(8192));
  const hit = Buffer.from(" 사용자가 설정을 저장했다. ");
  const sourceHash = createHash("sha256");
  const file = openSync(path, "w");
  try {
    const write = (chunk) => {
      writeSync(file, chunk);
      sourceHash.update(chunk);
    };
    const pad = (size) => {
      for (let left = size; left > 0; left -= padding.length) write(padding.subarray(0, left));
    };
    pad(bytes / 2);
    write(hit);
    pad(bytes / 2 - hit.length - 1);
    write(Buffer.from("\n"));
  } finally {
    closeSync(file);
  }
  const sha256 = sourceHash.digest("hex");
  for (const scope of profile ? ["Raw"] : ["Raw", "Auto"]) {
    const builds = profile ? [["candidate", candidate]] : [["baseline", baseline], ["candidate", candidate]];
    for (const [build, binary] of builds) {
      const start = performance.now();
      const child = spawn("/usr/bin/time", [
        "-l", binary, "--data-dir", resources, ...(scope === "Raw" ? ["--raw"] : []),
        "--no-filename", "--color", "never", ...(summary ? ["--count"] : []),
        ...(json ? ["--json"] : []), "--", "n:사용자", path,
      ], {
        stdio: ["ignore", "pipe", "pipe"],
        env: profile ? { ...process.env, MallocStackLogging: "1" } : process.env,
      });
      const outputHash = createHash("sha256");
      const canonical = json && build === "candidate" && process.env.KFIND_BENCH_UTF8_JSON === "1"
        ? utf8JsonWithoutEncoding() : null;
      let outputBytes = 0;
      let firstMs;
      let stderr = "";
      let allocations;
      child.stdout.on("data", (part) => {
        if (profile && firstMs === undefined) {
          // Time waits for the searched process while its writer fills the pipe.
          const processList = spawnSync("pgrep", ["-P", String(child.pid)], { encoding: "utf8" });
          const searchPid = processList.stdout.trim();
          const history = spawnSync("malloc_history", [searchPid, "-allBySize"], {
            encoding: "utf8", maxBuffer: 20 * 1024 ** 2,
          });
          const summary = spawnSync("vmmap", ["-summary", searchPid], { encoding: "utf8" });
          allocations = {
            historyStatus: history.status,
            largest: (history.stdout || history.stderr || "").split("\n")
              .filter((line) => /bytes|malloc_history|denied/i.test(line)).slice(0, 12),
            summaryStatus: summary.status,
            largeRegions: (summary.stdout || summary.stderr || "").split("\n")
              .filter((line) => /^(?:MALLOC|VM_ALLOCATE|mapped file|physical footprint)|denied/i.test(line)),
          };
        }
        firstMs ??= performance.now() - start;
        outputBytes += part.length;
        outputHash.update(part);
        canonical?.update(part);
      });
      child.stderr.setEncoding("utf8").on("data", (part) => { stderr += part; });
      const status = await new Promise((done, fail) => {
        child.once("error", fail);
        child.once("close", done);
      });
      const diagnostic = stderr.split("\n").find((line) => line.includes(path))?.replace(path, "source.txt") ?? null;
      const expected = summary ? Buffer.from("1\n") : null;
      const outputSha256 = outputHash.digest("hex");
      if (!json) {
        assert.equal(outputBytes, expected?.length ?? bytes,
          `${build} ${scope} exit ${status}: ${diagnostic ?? stderr}`);
        assert.equal(outputSha256, expected ? createHash("sha256").update(expected).digest("hex") : sha256);
      }
      observations.push({
        scope, build, status, diagnostic, outputBytes, outputSha256, firstMs, ms: performance.now() - start,
        rss: Number(stderr.match(/(\d+)\s+maximum resident set size/)[1]),
        allocations,
        ...(canonical ? { canonical: canonical.finish() } : {}),
      });
    }
    if (!profile) {
      const [baselineObservation, candidateObservation] = observations.slice(-2);
      if (verifyProgress) {
        assert.equal(candidateObservation.status, 0);
        assert.equal(candidateObservation.diagnostic, null);
      } else {
        assert.equal(candidateObservation.status, baselineObservation.status);
        assert.equal(candidateObservation.diagnostic, baselineObservation.diagnostic);
        if (json) {
          assert.equal(candidateObservation.canonical?.bytes ?? candidateObservation.outputBytes,
            baselineObservation.outputBytes);
          assert.equal(candidateObservation.canonical?.sha256 ?? candidateObservation.outputSha256,
            baselineObservation.outputSha256);
        }
      }
    }
  }
  console.log(JSON.stringify({ bytes, sha256, observations }, null, 2));
} finally {
  rmSync(directory, { recursive: true, force: true });
}
