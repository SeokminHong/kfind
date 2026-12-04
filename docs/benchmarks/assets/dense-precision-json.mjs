import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map((value) => resolve(value));
assert(baseline && candidate && resources, "usage: node dense-precision-json.mjs BASELINE CANDIDATE RESOURCES");
const builds = [["baseline", baseline], ["candidate", candidate]];
const directory = mkdtempSync(join(tmpdir(), "kfind-precise-json-"));
const file = "dense.txt";
const unit = "사용자가 입력을 검증했다 ";
const report = [];

async function measure(binary) {
  const start = performance.now();
  const query = "n:사용자 v:검증하다";
  const child = spawn("/usr/bin/time", ["-l", binary, "--data-dir", resources,
    "--raw", "--precise", "--json", "--", query, file], { cwd: directory, stdio: ["ignore", "pipe", "pipe"] });
  const digest = createHash("sha256");
  let outputBytes = 0;
  const stderr = [];
  child.stdout.on("data", (part) => {
    digest.update(part);
    outputBytes += part.length;
  });
  child.stderr.on("data", (part) => stderr.push(part));
  const [status, signal] = await once(child, "close");
  const diagnostics = Buffer.concat(stderr).toString();
  assert.equal(signal, null);
  assert.equal(status, 2, diagnostics);
  return {
    outputBytes, outputSha256: digest.digest("hex"), status, diagnostic: diagnostics.split("\n")[0],
    timeMs: performance.now() - start,
    rss: Number(diagnostics.match(/(\d+)\s+maximum resident set size/)[1]),
  };
}

try {
  for (const mib of [1, 8]) {
    const source = Buffer.from(unit.repeat(Math.floor(mib * 1024 ** 2 / Buffer.byteLength(unit))));
    writeFileSync(join(directory, file), source);
    const reference = await measure(baseline);
    const runs = { baseline: [], candidate: [] };
    for (let round = 0; round <= 5; round++) {
      for (const [label, binary] of round % 2 ? builds.toReversed() : builds) {
        const result = await measure(binary);
        assert.equal(result.outputSha256, reference.outputSha256);
        assert.equal(result.outputBytes, reference.outputBytes);
        assert.equal(result.diagnostic, reference.diagnostic);
        if (round) runs[label].push(result);
      }
    }
    report.push({ mib, sourceBytes: source.length, sourceSha256: createHash("sha256").update(source).digest("hex"), runs });
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(report, null, 2));
