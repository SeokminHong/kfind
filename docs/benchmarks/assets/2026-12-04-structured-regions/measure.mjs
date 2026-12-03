import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2, 5).map((path) => resolve(path));
const kind = process.argv[5];
assert(["references", "comments"].includes(kind), "choose references or comments");
assert(baseline && candidate && resources, "usage: node measure.mjs BASELINE CANDIDATE DATA_DIR references|comments");
const directory = mkdtempSync(join(tmpdir(), "kfind-markdown-references-"));
const repeated = "**사용자**의 [입력][entry]을 검증**했다**.\n";
const sourceCases = {
  references: [
    ["distributed", repeated.repeat(95_000) + "\n[entry]: /document\n\n" +
      repeated.replace("[entry]", "[late]").repeat(110_000) + "\n[late]: /late\n", ".md", "--text"],
    ["trailing", repeated.repeat(205_000) + "\n[entry]: /document\n", ".md", "--text"],
  ],
  comments: [
    ["block-margin", "/*\n" + " * **사용자**가 입력을 검증**했다**.\n".repeat(220_000) +
      "*/\n", ".rs", "--comments"],
    ["nested", "/*\n" + " * **사용자**가 입력을 검증**했다**.\n".repeat(111_000) +
      "/* 안쪽 */\n" + " * **사용자**가 입력을 검증**했다**.\n".repeat(109_000) + "*/\n",
    ".rs", "--comments"],
  ],
};
const report = {};
try {
  for (const [name, source, extension, scope] of sourceCases[kind]) {
    const file = join(directory, `${name}${extension}`);
    writeFileSync(file, source);
    const resultPath = join(directory, "output.jsonl");
    const options = ["--data-dir", resources, scope, "--max-gap", "8"];
    const query = ["--", "n:사용자 v:검증하다", file];
    function sha(binary) {
      const output = openSync(resultPath, "w");
      try {
        const result = spawnSync(binary, [...options, "--json", ...query],
          { stdio: ["ignore", output, "pipe"], encoding: "utf8" });
        assert.equal(result.status, 0, result.stderr);
      } finally {
        closeSync(output);
      }
      const result = spawnSync("shasum", ["-a", "256", resultPath], { encoding: "utf8" });
      assert.equal(result.status, 0, result.stderr);
      return result.stdout.split(" ")[0];
    }
    const result = sha(baseline);
    assert.equal(sha(candidate), result, name);
    const samples = [[], []];
    for (let index = 0; index <= 5; index += 1) {
      for (const version of index % 2 ? [1, 0] : [0, 1]) {
        const tick = performance.now();
        const timed = spawnSync("/usr/bin/time", ["-l", [baseline, candidate][version],
          ...options, "--count", ...query], { encoding: "utf8" });
        assert.equal(timed.status, 0, timed.stderr);
        const rss = Number(timed.stderr.match(/(\d+)\s+maximum resident set size/)[1]);
        if (index > 0) samples[version].push({ elapsed: performance.now() - tick, rss, count: Number(timed.stdout.trim()) });
      }
    }
    report[name] = { result, bytes: Buffer.byteLength(source), hash: createHash("sha256").update(source).digest("hex"), samples };
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(report, null, 2));
