import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [before, after, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(before && after && resources, "usage: node measure.mjs BASELINE CANDIDATE RESOURCE_DIR");
const directory = mkdtempSync(join(tmpdir(), "kfind-presentation-budget-"));
const query = "n:사용자 v:검증하다";
const physical = "사용자가 입력을 검증했다.";
const styled = "**사용자**가 입력을 검증**했다**.";
const mixed = Array.from({ length: 46_000 }, (_, index) =>
  `- [ ] ${styled} [문서][ref-${index}]\n> \`본문\`과 ~~검사~~\n\n[ref-${index}]: https://example.org/guide-${index}\n\n`,
).join("");
const cases = [
  ["single-line", `${styled} ${physical} `.repeat(100_000), 1, 1, 1],
  ["long-paragraph", "**" + "입력 자료와 검색 대상 그리고 문서\n".repeat(250_000) + physical,
    1, 1, 1],
  ["complex-references", mixed + physical, 1, 46_001, 1],
  ["unclosed", "<!-- 설명이 이어집니다.\n" + `${physical}\n`.repeat(270_000), 1, 270_000, 270_000],
  ["four-long-lines", `${styled} ${physical} `.repeat(100_000), 4, 4, 4],
];
const result = {};
try {
  for (const [name, source, copies, beforeCount, afterCount] of cases) {
    const paths = Array.from({ length: copies }, (_, index) =>
      join(directory, `${name}-${index}.md`));
    for (const path of paths) writeFileSync(path, source);
    const samples = [[], []];
    const args = ["--data-dir", resources, "--count", "--threads", String(copies)];
    for (let round = 0; round <= 5; round += 1) {
      for (const index of round % 2 ? [1, 0] : [0, 1]) {
        const start = performance.now();
        const trial = spawnSync("/usr/bin/time", ["-l", [before, after][index], ...args,
          "--", query, ...paths], { encoding: "utf8" });
        assert.equal(trial.status, index === 0 ? 0 : 2, trial.stderr);
        const notices = trial.stderr.split("\n").filter((line) => line.endsWith(": presentation-limit"));
        assert.equal(notices.length, index === 0 ? 0 : copies, name);
        const count = trial.stdout.trim().split("\n")
          .reduce((total, line) => total + Number(line.split(":").at(-1)), 0);
        assert.equal(count, index === 0 ? beforeCount : afterCount, name);
        if (round) samples[index].push({
          ms: performance.now() - start,
          rss: Number(trial.stderr.match(/(\d+)\s+maximum resident set size/)[1]),
          count,
        });
      }
    }
    result[name] = {
      copies,
      bytes: Buffer.byteLength(source),
      sha256: createHash("sha256").update(source).digest("hex"),
      samples,
    };
  }
} finally {
  rmSync(directory, { force: true, recursive: true });
}
console.log(JSON.stringify(result, null, 2));
