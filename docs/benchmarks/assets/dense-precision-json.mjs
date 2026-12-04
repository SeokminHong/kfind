import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2, 5).map((value) => resolve(value));
assert(baseline && candidate && resources, "usage: node dense-precision-json.mjs BASELINE CANDIDATE RESOURCES");
const enumerate = process.argv[5] === "enumerate";
const builds = [["baseline", baseline], ["candidate", candidate]];
const directory = mkdtempSync(join(tmpdir(), "kfind-precise-json-"));
const file = "dense.txt";
const unit = "사용자가 입력을 검증했다 ";
const report = [];

async function measure(binary, expectedSpans) {
  const start = performance.now();
  const query = "n:사용자 v:검증하다";
  const child = spawn("/usr/bin/time", ["-l", binary, "--data-dir", resources,
    "--raw", "--precise", "--json", "--", query, file], { cwd: directory, stdio: ["ignore", "pipe", "pipe"] });
  const digest = createHash("sha256");
  let outputBytes = 0;
  let firstMs;
  let spans = 0;
  let tail = "";
  const stderr = [];
  child.stdout.on("data", (part) => {
    firstMs ??= performance.now() - start;
    digest.update(part);
    outputBytes += part.length;
    if (expectedSpans === undefined) return;
    const text = tail + part.toString("utf8");
    let end = 0;
    for (const match of text.matchAll(/"atom":(\d+),"core":\{"start":(\d+),"end":(\d+)\},"token":\{"start":(\d+),"end":(\d+)\}/g)) {
      const atom = spans % 2;
      const offset = Math.floor(spans / 2) * 72 + (atom ? 59 : 0);
      assert.deepEqual(match.slice(1).map(Number), [atom, offset, offset + 9, offset, offset + 12]);
      spans++;
      end = match.index + match[0].length;
    }
    tail = text.slice(Math.max(end, text.length - 128));
  });
  child.stderr.on("data", (part) => stderr.push(part));
  const [status, signal] = await once(child, "close");
  const diagnostics = Buffer.concat(stderr).toString();
  assert.equal(signal, null);
  assert.equal(status, 2, diagnostics);
  if (expectedSpans !== undefined) {
    assert.equal(spans, expectedSpans);
    assert.equal(diagnostics.split("\n")[0], `kfind: ${file}: verification-limit`);
  }
  return {
    outputBytes, outputSha256: digest.digest("hex"), status, diagnostic: diagnostics.split("\n")[0],
    timeMs: performance.now() - start,
    firstMs,
    ...(expectedSpans === undefined ? {} : { spans }),
    rss: Number(diagnostics.match(/(\d+)\s+maximum resident set size/)[1]),
  };
}

try {
  for (const mib of enumerate ? [8] : [1, 8]) {
    const source = Buffer.from(unit.repeat(Math.floor(mib * 1024 ** 2 / Buffer.byteLength(unit))));
    writeFileSync(join(directory, file), source);
    const reference = await measure(baseline);
    const runs = { baseline: [], candidate: [] };
    for (let round = 0; round <= 5; round++) {
      for (const [label, binary] of round % 2 ? builds.toReversed() : builds) {
        const expectedSpans = enumerate && label === "candidate" ? source.length / Buffer.byteLength(unit) : undefined;
        const result = await measure(binary, expectedSpans);
        if (!enumerate || label === "baseline") {
          assert.equal(result.outputSha256, reference.outputSha256);
          assert.equal(result.outputBytes, reference.outputBytes);
          assert.equal(result.diagnostic, reference.diagnostic);
        }
        if (round) runs[label].push(result);
      }
    }
    report.push({ mib, sourceBytes: source.length, sourceSha256: createHash("sha256").update(source).digest("hex"), runs });
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(report, null, 2));
