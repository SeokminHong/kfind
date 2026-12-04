import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, rmSync, writeSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2, 5).map(value => resolve(value));
const builds = { baseline, candidate };
const directory = mkdtempSync(join(tmpdir(), "kfind-root-html-"));
const file = "source.md";
const opening = Buffer.from("<!-- 사용자가 설정을 저장했다. ");
const closing = Buffer.from("\n-->\n\n");
const visible = Buffer.from("**사용자**가 검증했다.\n");
const padding = Buffer.alloc(1024 ** 2, 97);

function fixture(bytes) {
  const fileHandle = openSync(join(directory, file), "w");
  const digest = createHash("sha256");
  const write = chunk => {
    writeSync(fileHandle, chunk);
    digest.update(chunk);
  };
  try {
    write(opening);
    for (let left = bytes - opening.length - closing.length - visible.length;
      left > 0; left -= padding.length) write(padding.subarray(0, left));
    write(closing);
    write(visible);
  } finally {
    closeSync(fileHandle);
  }
  return digest.digest("hex");
}

function run(binary, mode, inputBytes) {
  const start = performance.now();
  const result = spawnSync("/usr/bin/time", ["-l", binary, "--data-dir", resources,
    "--text", mode, "--", "n:사용자", file], { cwd: directory, encoding: "utf8" });
  const ms = performance.now() - start;
  if (result.error) throw result.error;
  assert.equal(result.signal, null);
  if (mode === "--count") assert.equal(result.stdout, "1\n");
  else {
    const hit = JSON.parse(result.stdout);
    assert.equal(hit.line, 4);
    assert.equal(hit.text + "\n", visible.toString());
    assert.deepEqual(hit.spans.map(span => span.core), [{ start: 2, end: 11 }]);
    assert.equal(hit.absolute_byte_offset, inputBytes - visible.length);
  }
  return { ms, rss: Number(result.stderr.match(/(\d+)\s+maximum resident set size/u)[1]),
    status: result.status, diagnostic: result.stderr.match(/^kfind: [^\n]*/mu)?.[0] ?? null,
    sha256: createHash("sha256").update(result.stdout).digest("hex") };
}

const observations = [];
try {
  for (const mib of [1, 4, 16, 64, 256]) {
    const inputBytes = mib * 1024 ** 2;
    const inputSha256 = fixture(inputBytes);
    for (const mode of ["--count", "--json"]) {
      const runs = { baseline: [], candidate: [] };
      for (let round = 0; round <= 5; round++) {
        const order = round % 2 ? ["candidate", "baseline"] : ["baseline", "candidate"];
        const [a, b] = order.map(name => {
          const sample = run(builds[name], mode, inputBytes);
          if (name === "candidate") {
            assert.equal(sample.status, 0);
            assert.equal(sample.diagnostic, null);
          }
          if (round > 0) runs[name].push(sample);
          return sample;
        });
        assert.equal(a.sha256, b.sha256);
      }
      observations.push({ mib, inputBytes, inputSha256, mode, runs });
    }
  }
  console.log(JSON.stringify(observations, null, 2));
} finally {
  rmSync(directory, { force: true, recursive: true });
}
