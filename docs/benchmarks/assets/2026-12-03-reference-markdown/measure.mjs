import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(baseline && candidate && resources, "usage: node measure.mjs BASELINE CANDIDATE DATA_DIR");
const directory = mkdtempSync(join(tmpdir(), "kfind-markdown-references-"));
const repeated = "**사용자**의 [입력][input]을 검증**했다**.\n";
const sources = {
  dense: repeated.repeat(295_000) + "\n[input]: /input\n",
  sparse: ("일반 문장을 기록한다.\n".repeat(20_000) + repeated).repeat(25) + "\n[input]: /input\n",
  mixed: "설명[^foot].\n\n" + repeated.repeat(1700) +
    "다른 [링크](https://example.org).\n\n[input]: /input\n[^foot]: 한국어 주석\n",
};
const report = {};
try {
  for (const [name, source] of Object.entries(sources)) {
    const file = join(directory, `${name}.md`);
    writeFileSync(file, source);
    const resultPath = join(directory, "output.jsonl");
    const options = ["--data-dir", resources, "--text", "--max-gap", "8"];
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
