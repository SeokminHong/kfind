import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, rmSync, writeSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { utf8JsonWithoutEncoding } from "../encoding-aware-json.mjs";

const [baseline, candidate, resources] = process.argv.slice(2).map((entry) => resolve(entry));
assert(baseline && candidate && resources, "usage: node measure.mjs BASELINE CANDIDATE RESOURCES");
const dense = process.argv[5] === "dense";
const wide = process.argv[5] === "wide";
const verifyEncoding = wide && process.env.KFIND_BENCH_UTF8_JSON === "1";
const directory = mkdtempSync(join(tmpdir(), "kfind-handoff-"));
const query = "n:사용자";
const lineBytes = 60 * 1024;
const builds = [["baseline", baseline], ["candidate", candidate]];
const sha256 = () => createHash("sha256");

function input(name, lines, hitEvery, repeatedHits = 0) {
  const path = join(directory, name);
  const descriptor = openSync(path, "w");
  const hash = sha256();
  const filler = Buffer.from(repeatedHits ? "사용자 ".repeat(repeatedHits) : "x".repeat(lineBytes - 2));
  let bytes = 0;
  try {
    for (let index = 0; index < lines; index += 1) {
      for (const part of [filler, Buffer.from(index % hitEvery === 0 && hitEvery ? " 사용자.\n" : " .\n")]) {
        writeSync(descriptor, part);
        hash.update(part);
        bytes += part.length;
      }
    }
  } finally {
    closeSync(descriptor);
  }
  return { path, bytes, sha256: hash.digest("hex") };
}

function wideInput(name) {
  const path = join(directory, name);
  const descriptor = openSync(path, "w");
  const hash = sha256();
  const block = Buffer.from("padding ".repeat(8192));
  let bytes = 0;
  function write(part) {
    writeSync(descriptor, part);
    hash.update(part);
    bytes += part.length;
  }
  try {
    write(Buffer.from("before\n사용자가 설정을 저장했다. "));
    for (let index = 0; index < 512; index++) write(block);
    write(Buffer.from("\nafter\n"));
  } finally {
    closeSync(descriptor);
  }
  return { path, bytes, sha256: hash.digest("hex") };
}

function run(binary, threads, sources, checkEncoding) {
  const start = performance.now();
  return new Promise((resolve, reject) => {
    const paths = sources.map(({ path }) => wide ? basename(path) : path);
    const child = spawn("/usr/bin/time", ["-l", binary, "--data-dir", resources, "--raw",
      "--json", "--context", "1", "--sort", "path", "--threads", String(threads), "--",
      query, ...paths], { cwd: wide ? directory : undefined, stdio: ["ignore", "pipe", "pipe"] });
    const hash = sha256();
    const canonical = checkEncoding ? utf8JsonWithoutEncoding() : null;
    const stderr = [];
    let bytes = 0;
    let records = 0;
    child.on("error", reject);
    child.stdout.on("data", (part) => {
      bytes += part.length;
      for (let at = part.indexOf(10); at >= 0; at = part.indexOf(10, at + 1)) records += 1;
      hash.update(part);
      canonical?.update(part);
    });
    child.stderr.on("data", (part) => stderr.push(part));
    child.on("close", (status) => {
      const ms = performance.now() - start;
      const diagnostics = Buffer.concat(stderr).toString();
      const raw = { bytes, sha256: hash.digest("hex") };
      const output = canonical?.finish() ?? raw;
      resolve({ status, output: { ...output, records }, raw, ms, diagnostics });
    });
  });
}

const observations = [];
try {
  const sources = [input("00-quiet.txt", 2_200, 0)];
  for (let index = 1; index <= 7; index += 1) {
    const name = `0${index}-matches.txt`;
    sources.push(wide ? wideInput(name) : input(name, 220, 2, dense ? 160 : 0));
  }
  let gold;
  const rawGold = {};
  for (const threads of dense || wide ? [1, 2, 4, 8] : [1, 8]) {
    const runs = { baseline: [], candidate: [] };
    for (let round = 0; round <= 5; round += 1) {
      for (const [label, binary] of round % 2 ? builds.toReversed() : builds) {
        const checkEncoding = verifyEncoding && label === "candidate" && round === 0;
        const { status, output, raw, ms, diagnostics } = await run(binary, threads, sources, checkEncoding);
        assert.equal(status, 0, diagnostics);
        assert.equal(output.records, wide ? 21 : 1_540);
        if (round === 0) {
          gold ??= output;
          assert.deepEqual(output, gold);
          rawGold[label] ??= raw;
        }
        assert.deepEqual(raw, rawGold[label]);
        const rss = Number(diagnostics.match(/(\d+)\s+maximum resident set size/)[1]);
        if (round) runs[label].push({ ms, rss, ...(verifyEncoding ? { raw } : {}) });
      }
    }
    observations.push({ threads, runs });
  }
  console.log(JSON.stringify({ inputs: sources.map(({ bytes, sha256 }) => ({ bytes, sha256 })), output: gold, observations }, null, 2));
} finally {
  rmSync(directory, { recursive: true, force: true });
}
