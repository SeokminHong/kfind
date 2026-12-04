import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, rmSync, writeSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
const directory = mkdtempSync(join(tmpdir(), "kfind-json-record-"));
const path = join(directory, "input.txt");
const observations = [];

function makeSource(size, invalid) {
  const digest = createHash("sha256");
  const fd = openSync(path, "w");
  function write(bytes) {
    writeSync(fd, bytes);
    digest.update(bytes);
  }
  const block = Buffer.from('padding "\\\t '.repeat(4096));
  function pad(length) {
    for (let remaining = length; remaining > 0; remaining -= block.length) {
      write(block.subarray(0, remaining));
    }
  }
  try {
    pad(size / 2);
    const hit = Buffer.from(" 사용자가 설정을 저장했다. ");
    write(hit);
    if (invalid) write(Buffer.from([0xff]));
    pad(size / 2 - hit.length - 1 - Number(invalid));
    write(Buffer.from("\n"));
  } finally {
    closeSync(fd);
  }
  return digest.digest("hex");
}

async function measure(binary) {
  const start = performance.now();
  const run = spawn("/usr/bin/time", ["-l", binary, "--data-dir", resources, "--raw",
    "--json", "--column", "--", "n:사용자", path], { stdio: ["ignore", "pipe", "pipe"] });
  const digest = createHash("sha256");
  let outputBytes = 0;
  let diagnostics = "";
  run.stdout.on("data", (chunk) => {
    digest.update(chunk);
    outputBytes += chunk.length;
  });
  run.stderr.setEncoding("utf8").on("data", (chunk) => { diagnostics += chunk; });
  const status = await new Promise((resolve, reject) => {
    run.on("error", reject);
    run.on("close", resolve);
  });
  assert.equal(status, 0, diagnostics);
  return {
    outputBytes,
    outputSha256: digest.digest("hex"),
    ms: performance.now() - start,
    rss: Number(diagnostics.match(/(\d+)\s+maximum resident set size/)[1]),
  };
}

try {
  for (const [mib, invalid] of [...[1, 4, 16, 64, 256].map((size) => [size, false]), [16, true]]) {
    const bytes = mib * 1024 ** 2;
    const inputSha256 = makeSource(bytes, invalid);
    const runs = { baseline: [], candidate: [] };
    for (let round = 0; round <= 5; round++) {
      const builds = Object.entries({ baseline, candidate });
      for (const [label, binary] of round % 2 ? builds.reverse() : builds) {
        const observed = await measure(binary);
        if (round) runs[label].push(observed);
      }
    }
    const [[reference]] = Object.values(runs);
    for (const run of Object.values(runs).flat()) {
      assert.equal(run.outputSha256, reference.outputSha256);
      assert.equal(run.outputBytes, reference.outputBytes);
    }
    observations.push({ bytes, invalid, inputSha256, runs });
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(observations, null, 2));
