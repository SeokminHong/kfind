import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map(value => resolve(value));
const cwd = mkdtempSync(join(tmpdir(), "kfind-fuzzy-detail-"));
const name = "input.txt";
const unit = "사용자가 입력을 검증했다. 사용자가 설정을 저장했다. 권핟을 검증했다. ";
const queries = ["n:권한", "n:권한 v:검증하다", "(n:권한 v:검증하다)|(n:사용자 v:저장하다)"];
const report = [];

async function run(binary, flags, query, summary = false) {
  const start = performance.now();
  const command = spawn("/usr/bin/time", ["-l", binary, "--data-dir", resources, ...flags,
    summary ? "--count" : "--json", "--", query, name], { cwd, stdio: ["ignore", "pipe", "pipe"] });
  let firstMs;
  let bytes = 0;
  let stderr = "";
  let count = "";
  const digest = createHash("sha256");
  command.stdout.on("data", part => {
    firstMs ??= performance.now() - start;
    digest.update(part);
    bytes += part.length;
    if (summary) count += part.toString();
  });
  command.stderr.on("data", part => { stderr += part.toString(); });
  const [status, signal] = await once(command, "close");
  assert.equal(signal, null);
  assert([0, 1, 2].includes(status), stderr);
  return {
    status, diagnostics: stderr.split("\n").filter(line => line.startsWith("kfind:")),
    bytes, sha256: digest.digest("hex"), firstMs, ms: performance.now() - start,
    rss: Number(stderr.match(/(\d+)\s+maximum resident set size/)[1]),
    ...(summary ? { count: count.trim() } : {}),
  };
}

try {
  for (const normalization of ["NFC", "NFD"]) {
    for (const range of ["plain", "marked"]) {
      writeFileSync(join(cwd, name), (range === "marked" ? "> **" + unit + "**" : unit).normalize(normalization));
      for (const query of queries) {
        for (const policy of [["--fuzzy"], ["--precise"], ["--fuzzy", "--precise"]]) {
          const flags = [...policy, ...(range === "marked" ? ["--text"] : ["--raw"])];
          const reference = await run(baseline, flags, query);
          const actual = await run(candidate, flags, query);
          assert.deepEqual([actual.status, actual.diagnostics, actual.sha256],
            [reference.status, reference.diagnostics, reference.sha256], JSON.stringify({ normalization, range, query, policy }));
          report.push({ normalization, range, query, policy, reference, actual });
        }
      }
    }
  }
  for (const mib of [1, 4, 16]) {
    const source = unit.repeat(Math.floor(mib * 1024 ** 2 / Buffer.byteLength(unit)));
    writeFileSync(join(cwd, name), source);
    for (const query of queries.slice(0, 2)) {
      for (const policy of [["--fuzzy"], ["--fuzzy", "--precise"]]) {
        const flags = ["--raw", ...policy];
        const detailed = await run(candidate, flags, query);
        const summary = await run(candidate, flags, query, true);
        assert.equal(detailed.status, summary.status);
        assert.deepEqual(detailed.diagnostics, summary.diagnostics);
        assert.equal(summary.count, "1");
        report.push({ mib, query, policy, inputSha256: createHash("sha256").update(source).digest("hex"),
          inputBytes: Buffer.byteLength(source), detailed, summary });
      }
    }
  }
} finally {
  rmSync(cwd, { recursive: true, force: true });
}
console.log(JSON.stringify(report, null, 2));
