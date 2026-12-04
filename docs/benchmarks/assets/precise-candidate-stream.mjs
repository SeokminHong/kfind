import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map((entry) => resolve(entry));
assert(baseline && candidate && resources, "usage: node precise-candidate-stream.mjs BASELINE CANDIDATE RESOURCES");
const mode = process.argv[5] ?? "precise";
const largeRecovery = mode === "settled-recovery-large";
const fuzzyOnly = mode === "settled-fuzzy" || mode === "settled-fuzzy-auto";
const recovery = mode === "settled-recovery" || largeRecovery || fuzzyOnly;
const compound = "n:사용자 v:검증하다";
const compoundRaw = (sizes) => sizes.map((mib) => [mib, "--raw", compound]);
const workloads = {
  precise: [...compoundRaw([1, 4, 8, 16]), [8, "--raw", "v:검증하다"], [8, null, compound]],
  settled: compoundRaw([8, 16, 64, 256]),
  "settled-recovery": compoundRaw([1, 4, 8, 16]),
  "settled-recovery-large": compoundRaw([64, 256]),
  "settled-fuzzy": [4, 16, 64, 256].map((mib) => [mib, "--raw", "adj:아니다"]),
  "settled-fuzzy-auto": [[16, null, "adj:아니다"], [64, null, "adj:아니다"]],
};
assert(Object.hasOwn(workloads, mode), `unknown workload: ${mode}`);
const directory = mkdtempSync(join(tmpdir(), "kfind-precise-"));
const unit = fuzzyOnly ? "아니다면" + "가".repeat(256) + " " : "사용자가 입력을 검증했다 ";
const builds = largeRecovery ? [["candidate", candidate]] : [["baseline", baseline], ["candidate", candidate]];
const features = [...(recovery ? ["--fuzzy"] : []), ...(fuzzyOnly ? [] : ["--precise"])];
const observations = [];
try {
  for (const [mib, scope, query] of workloads[mode]) {
    const source = Buffer.from(unit.repeat(Math.floor(mib * 1024 ** 2 / Buffer.byteLength(unit))));
    const path = join(directory, "dense.txt");
    writeFileSync(path, source);
    const runs = { baseline: [], candidate: [] };
    const rounds = mib >= 64 ? 1 : 5;
    for (let round = Number(rounds === 1); round <= rounds; round += 1) {
      for (const [label, binary] of round % 2 ? builds.toReversed() : builds) {
        const start = performance.now();
        const { status, stdout, stderr, error } = spawnSync(
          "/usr/bin/time",
          ["-l", binary, "--data-dir", resources, ...(scope ? [scope] : []), ...features, "--count", "--", query, path],
          { encoding: "utf8" },
        );
        const ms = performance.now() - start;
        assert.ifError(error);
        assert.equal(status, 2, stderr);
        assert.equal(stdout, fuzzyOnly ? "0\n" : "1\n");
        const diagnostic = stderr.split("\n")[0].replace(path, "dense.txt");
        assert.equal(diagnostic, "kfind: dense.txt: verification-limit");
        const rss = Number(stderr.match(/(\d+)\s+maximum resident set size/)[1]);
        if (round) runs[label].push({ ms, rss, status, count: Number(stdout), diagnostic });
      }
    }
    observations.push({
      mib, scope, query, ...(recovery ? { fuzzy: true } : {}), sourceBytes: source.length,
      sourceSha256: createHash("sha256").update(source).digest("hex"),
      runs,
    });
  }
  console.log(JSON.stringify(observations, null, 2));
} finally {
  rmSync(directory, { recursive: true, force: true });
}
