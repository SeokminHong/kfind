import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [baseline, candidate, resources, memoryPackage] = process.argv.slice(2).map((path) => path === "-" ? undefined : resolve(path));
assert(baseline && candidate && resources, "usage: node reference-regions.mjs BASELINE CANDIDATE RESOURCE_DIR [MEMORY_PACKAGE] [BASELINE_STATUS]");
const baselineStatus = Number(process.argv[6] ?? 2);
const source = Array.from({ length: 46_000 }, (_, index) =>
  `- [ ] **사용자**가 입력을 검증**했다**. [문서][ref-${index}]\n> \`본문\`과 ~~검사~~\n\n[ref-${index}]: https://example.org/guide-${index}\n\n`,
).join("") + "사용자가 입력을 검증했다.";
const query = "n:사용자 v:검증하다";
const digest = (value) => createHash("sha256").update(value).digest("hex");
const directory = mkdtempSync(join(tmpdir(), "kfind-reference-regions-"));
const path = join(directory, "links.md");
const builds = [["baseline", baseline, baselineStatus], ["candidate", candidate, 0]];
const report = { bytes: Buffer.byteLength(source), sha256: digest(source), transports: {} };
try {
  writeFileSync(path, source);
  for (const transport of ["file", "stdin"]) {
    const target = transport === "file" ? path : "-";
    const options = { encoding: "utf8", input: transport === "stdin" ? source : undefined, maxBuffer: 128 * 1024 ** 2 };
    const samples = { baseline: [], candidate: [] };
    const coordinates = [];
    for (const [, binary, status] of builds) {
      const run = spawnSync(binary, ["--data-dir", resources, "--json", "--", query, target], options);
      assert.ifError(run.error);
      assert.equal(run.status, status, run.stderr);
      coordinates.push(run.stdout.trimEnd().split("\n").map((line) => {
        const { absolute_byte_offset: offset, spans } = JSON.parse(line);
        const absolute = ({ start, end }) => [offset + start, offset + end];
        return spans.map(({ atom, core, token, core_fragments, token_fragments }) => [
          atom, absolute(core), absolute(token),
          (core_fragments ?? [core]).map(absolute), (token_fragments ?? [token]).map(absolute),
        ]);
      }));
    }
    assert.equal(coordinates[0].length, 46_001);
    assert.deepEqual(coordinates[0], coordinates[1]);
    for (let round = 0; round <= 5; round += 1) {
      for (const [label, binary, status] of round % 2 ? builds.toReversed() : builds) {
        const start = performance.now();
        const run = spawnSync("/usr/bin/time", ["-l", binary, "--data-dir", resources, "--count", "--", query, target], options);
        const ms = performance.now() - start;
        assert.ifError(run.error);
        assert.equal(run.status, status, run.stderr);
        assert.equal(run.stdout.trim(), "46001");
        const rss = Number(run.stderr.match(/(\d+)\s+maximum resident set size/)[1]);
        if (round) samples[label].push({ ms, rss, status });
      }
    }
    report.transports[transport] = { ranges: coordinates[1].length, coordinatesSha256: digest(coordinates[1].map((entry) => JSON.stringify(entry)).join("\n")), samples };
  }
  assert.equal(report.transports.file.coordinatesSha256, report.transports.stdin.coordinatesSha256);
  if (memoryPackage) {
    const { createKfind } = await import(pathToFileURL(join(memoryPackage, "node.js")));
    const engine = await createKfind();
    try {
      const offsets = new Uint32Array(source.length + 1);
      let chars = 0;
      let bytes = 0;
      for (const scalar of source) {
        offsets[chars] = bytes;
        chars += scalar.length;
        bytes += Buffer.byteLength(scalar);
      }
      offsets[chars] = bytes;
      const absolute = ({ start, end }) => [offsets[start], offsets[end]];
      report.memory = {};
      for (const extension of ["md", ""]) {
        const result = await engine.search(source, query, { extension, details: true });
        assert.equal(result.progress.enumeration, "complete");
        assert.equal(result.progress.presentationLimited, false);
        assert.equal(result.matches.length, 46_001);
        const coordinates = result.matches.map(({ atoms, queryAtomIndices }) => atoms.map((atom, index) => [
          queryAtomIndices?.[index] ?? index, absolute(atom.core), absolute(atom.token),
          (atom.coreFragments ?? [atom.core]).map(absolute), (atom.tokenFragments ?? [atom.token]).map(absolute),
        ]));
        const coordinatesSha256 = digest(coordinates.map((entry) => JSON.stringify(entry)).join("\n"));
        assert.equal(coordinatesSha256, report.transports.file.coordinatesSha256);
        report.memory[extension || "unhinted"] = { ranges: result.matches.length, coordinatesSha256 };
      }
    } finally {
      engine.free();
    }
  }
} finally {
  rmSync(directory, { force: true, recursive: true });
}
console.log(JSON.stringify(report, null, 2));
