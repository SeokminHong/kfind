import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [exact, baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
assert(exact && baseline && candidate && resources, "usage: node measure.mjs EXACT MAIN CANDIDATE RESOURCE_DIR");
const directory = mkdtempSync(join(tmpdir(), "kfind-local-markdown-"));
const query = "n:사용자 v:검증하다";
const physical = "사용자가 입력을 검증했다.";
const styled = "**사용자**가 입력을 검증**했다**.";
const mixed = Array.from({ length: 46_000 }, (_, index) =>
  `- [ ] ${styled} [문서][ref-${index}]\n> \`본문\`과 ~~검사~~\n\n[ref-${index}]: https://example.org/guide-${index}\n\n`,
).join("") + physical;
const long = `${styled} ${physical} `.repeat(100_000);
const plain = `${physical}\n`.repeat(100_000);
const workloads = [
  ["complex-references", mixed, 1],
  ["single-line", long, 1],
  ["four-long-lines", long, 4],
  ["four-long-lines-raw", long, 4, ".md", "--raw"],
  ["plain-auto", plain, 1, ".txt"],
  ["plain-raw", plain, 1, ".txt", "--raw"],
];
const hash = (value) => createHash("sha256").update(value).digest("hex");
const report = {};
const args = ["--data-dir", resources];

try {
  for (const [name, source, copies, extension = ".md", scope] of workloads) {
    const paths = Array.from({ length: copies }, (_, index) => join(directory, `${name}-${index}${extension}`));
    for (const path of paths) writeFileSync(path, source);
    const builds = [["baseline", baseline], ["candidate", candidate]];
    if (name === "complex-references") builds.push(["exact", exact]);
    const samples = Object.fromEntries(builds.map(([key]) => [key, []]));
    for (let round = 0; round <= 5; round += 1) {
      for (let slot = 0; slot < builds.length; slot += 1) {
        const [key, bin] = builds[(round + slot) % builds.length];
        const start = performance.now();
        const run = spawnSync("/usr/bin/time", ["-l", bin, ...args, "--count",
          ...(scope ? [scope] : []), "--threads", String(copies), "--", query, ...paths], { encoding: "utf8" });
        const ms = performance.now() - start;
        assert.equal(run.status, extension === ".md" && !scope && key !== "exact" ? 2 : 0, run.stderr);
        const rss = Number(run.stderr.match(/(\d+)\s+maximum resident set size/)[1]);
        const count = run.stdout.trim().split("\n")
          .reduce((total, line) => total + Number(line.split(":").at(-1)), 0);
        assert.equal(count, name === "complex-references"
          ? key === "baseline" ? 1 : 46_001
          : extension === ".txt" ? 100_000 : copies, name);
        if (round) samples[key].push({ ms, rss, count });
      }
    }
    report[name] = { bytes: Buffer.byteLength(source), sha256: hash(source), copies, samples };
    if (name === "complex-references") {
      const run = (bin) => {
        const result = spawnSync(bin, [...args, "--json", "--", query, ...paths], {
          encoding: "utf8",
          maxBuffer: 128 * 1024 * 1024,
        });
        assert.equal(result.status, bin === exact ? 0 : 2, result.stderr);
        return result.stdout.trim().split("\n").filter(Boolean).map((line) => {
          const { absolute_byte_offset: offset, spans } = JSON.parse(line);
          const absolute = ({ start, end }) => [offset + start, offset + end];
          return JSON.stringify(spans.map((atom) => [
            atom.atom, absolute(atom.core), absolute(atom.token),
            (atom.core_fragments ?? [atom.core]).map(absolute),
            (atom.token_fragments ?? [atom.token]).map(absolute),
          ]));
        });
      };
      const gold = run(exact);
      const before = run(baseline);
      const after = run(candidate);
      assert.equal(gold.length, 46_001);
      assert.equal(before.length, 1);
      assert.deepEqual(after, gold);
      assert(after.includes(before[0]));
      report[name].coordinates = {
        exact: gold.length, baseline: before.length, candidate: after.length,
        recovered: gold.length - before.length, missing: 0, added: 0,
        sha256: hash(after.join("\n")),
      };
    }
  }
} finally {
  rmSync(directory, { force: true, recursive: true });
}
console.log(JSON.stringify(report, null, 2));
