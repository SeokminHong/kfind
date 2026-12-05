import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [resources, corpus, ...builds] = process.argv.slice(2);
assert(resources && corpus && builds.length, "usage: node p2-smart-cli.mjs RESOURCES CORPUS REVISION=BINARY [...]");
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const fixture = readFileSync(corpus);
const directory = mkdtempSync(join(tmpdir(), "kfind-p2-smart-"));
const inputs = {
  "wiki.txt": fixture,
  "quoted.md": Buffer.from(fixture.toString("utf8").split("\n").map(line => line && `> ${line}`).join("\n")),
};
const variants = builds.map((build) => {
  const [revision, binary] = build.split(/=(.*)/, 2);
  assert.match(revision, /^[a-f0-9]{40}$/);
  assert(binary);
  const path = resolve(binary);
  return { revision, path, sha256: sha(readFileSync(path)) };
});
const identity = ["lexicon.bin", "morphology-component-compact.kfc", "krdict.kfpf"]
  .map((name) => [name, sha(readFileSync(join(resources, name)))]);
const queries = ["n:한국", "v:되다", "n:한국 v:되다", "n:췩쟉"];
const scopes = [
  ["raw", "wiki.txt", ["--raw"]],
  ["auto", "wiki.txt", []],
  ["auto-markdown", "quoted.md", []],
];
console.log(JSON.stringify({
  inputs: Object.entries(inputs).map(([name, data]) => ({ name, bytes: data.length, sha256: sha(data) })),
  variants, resources: Object.fromEntries(identity),
  system: spawnSync("sw_vers", [], { encoding: "utf8" }).stdout.trim(),
  cpu: spawnSync("sysctl", ["-n", "machdep.cpu.brand_string"], { encoding: "utf8" }).stdout.trim(),
  node: process.version,
}));

try {
  for (const [name, data] of Object.entries(inputs)) writeFileSync(join(directory, name), data);
  for (const query of queries) {
    for (const [scope, file, options] of scopes) {
      const args = ["--data-dir", resolve(resources), "--threads", "1",
        "--no-filename", "--no-pager", ...options, "--json", "--", query, file];
      let expected;
      for (let round = 0; round <= 5; round++) {
        for (const { path, revision } of round % 2 ? variants.toReversed() : variants) {
          const start = performance.now();
          const result = spawnSync("/usr/bin/time", ["-l", path, ...args],
            { cwd: directory, maxBuffer: 64 * 1024 ** 2 });
          const elapsedMs = performance.now() - start;
          assert.ifError(result.error);
          assert.match(String(result.status), /^[01]$/, result.stderr.toString());
          const diagnostics = result.stderr.toString();
          const rss = Number(diagnostics.match(/(\d+)\s+maximum resident set size/)?.[1]);
          assert(rss > 0, diagnostics);
          const contract = { status: result.status, bytes: result.stdout.length, sha256: sha(result.stdout) };
          expected ??= contract;
          assert.deepEqual(contract, expected, `${scope}: ${query}`);
          console.log(JSON.stringify({ revision, scope, file, query, round, elapsedMs, rss, ...contract }));
        }
      }
    }
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
