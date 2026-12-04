import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [binary, resources] = process.argv.slice(2).map((entry) => resolve(entry));
const directory = mkdtempSync(join(tmpdir(), "kfind-line-enumeration-"));
const word = "권한";
const stride = Buffer.byteLength(`${word} `);
const report = [];

async function verify(path, source, count, scope, mode) {
  const args = ["--data-dir", resources, "--no-filename", "--no-pager"];
  if (scope === "Raw") args.push("--raw");
  if (mode === "JSON Lines") args.push("--json");
  else args.push("--color", "always");
  if (mode === "explain") args.push("--explain", "match");
  const started = performance.now();
  const child = spawn("/usr/bin/time", ["-l", binary, ...args, "--", "n:권한", path], {
    env: { ...process.env, LC_ALL: "C" },
  });
  const done = once(child, "close");
  const digest = createHash("sha256");
  const expectedText = `${`\u001b[1;31m${word}\u001b[0m `.repeat(count - 1)}\u001b[1;31m${word}\u001b[0m\n`;
  let sourceChecked = 0;
  let checked = 0;
  let outputBytes = 0;
  let firstMs;
  let diagnostics = "";
  let tail = "";
  child.stderr.setEncoding("utf8").on("data", (part) => { diagnostics += part; });
  for await (const part of child.stdout.setEncoding("utf8")) {
    firstMs ??= performance.now() - started;
    outputBytes += Buffer.byteLength(part);
    digest.update(part);
    let segment = tail + part;
    if (mode !== "JSON Lines" && sourceChecked < expectedText.length) {
      const length = Math.min(segment.length, expectedText.length - sourceChecked);
      assert.equal(segment.slice(0, length), expectedText.slice(sourceChecked, sourceChecked + length));
      sourceChecked += length;
      segment = segment.slice(length);
    }
    const pattern = mode === "JSON Lines"
      ? /"core":\{"start":(\d+),"end":(\d+)\},"token":\{"start":(\d+),"end":(\d+)\}/g
      : /match\[(\d+)\]:/g;
    let end = 0;
    for (const match of segment.matchAll(pattern)) {
      if (mode === "JSON Lines") {
        const start = checked * stride;
        assert.deepEqual(match.slice(1).map(Number), [start, start + stride - 1, start, start + stride - 1]);
      } else {
        assert.equal(Number(match[1]), checked);
      }
      checked++;
      end = match.index + match[0].length;
    }
    tail = segment.slice(Math.max(end, segment.length - 128));
  }
  const [status] = await done;
  assert.equal(status, 0, diagnostics);
  if (mode !== "JSON Lines") assert.equal(sourceChecked, expectedText.length);
  if (mode !== "text") assert.equal(checked, count);
  return {
    count, scope, mode, bytes: Buffer.byteLength(source),
    sha256: createHash("sha256").update(source).digest("hex"),
    outputBytes, outputSha256: digest.digest("hex"), firstMs,
    timeMs: performance.now() - started,
    rss: Number(diagnostics.match(/(\d+)\s+maximum resident set size/)[1]),
  };
}

try {
  const path = join(directory, "line.txt");
  for (const count of [65_535, 65_536, 65_537, 100_000, 1_000_001]) {
    const source = `${`${word} `.repeat(count - 1)}${word}\n`;
    writeFileSync(path, source);
    for (const scope of ["Raw", "Auto"]) {
      for (const mode of ["text", "explain", "JSON Lines"]) {
        report.push(await verify(path, source, count, scope, mode));
      }
    }
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(report, null, 2));
