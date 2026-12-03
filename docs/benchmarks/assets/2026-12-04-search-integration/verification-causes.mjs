import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [archive, directory] = process.argv.slice(2);
assert(archive && directory, "usage: node verification-causes.mjs ARCHIVE PACKAGE_DIR");
const input = spawnSync("tar", ["-xOzf", archive, "fixtures/canonical.jsonl"], {
  encoding: "utf8", maxBuffer: 4_000_000,
});
assert.equal(input.status, 0, input.stderr);
const { createKfind } = await import(pathToFileURL(resolve(directory, "node.js")));
const engine = await createKfind();
const cases = input.stdout.trimEnd().split("\n").map((line) => JSON.parse(line));
const tags = {
  noun: "n", verb: "v", adjective: "adj", adverb: "adv",
  determiner: "det", pronoun: "pro", numeral: "num",
};
const incomplete = [];
try {
  for (const { id, text, pos, query } of cases) {
    assert(tags[pos], pos);
    const tagged = `${tags[pos]}:${query}`;
    const matcher = await engine.compile(tagged, { fuzzy: true, precise: true });
    try {
      const { progress } = matcher.search(text, { scope: "raw" });
      if (progress.verification !== "complete") {
        const initial = matcher.search("", { scope: "raw", limit: 0 }).progress.verification;
        const detailed = matcher.search(text, { scope: "raw", details: true });
        assert.deepEqual(detailed.progress, progress);
        const fuzzy = await engine.search(text, tagged, { scope: "raw", fuzzy: true });
        const precise = await engine.search(text, tagged, { scope: "raw", precise: true });
        incomplete.push({ id, query, initial, observed: progress.verification,
          fuzzy: fuzzy.progress.verification, precise: precise.progress.verification,
          details: detailed.matches.flatMap(({ precision }) =>
            (precision ?? []).map(({ verification }) => verification)) });
      }
    } finally {
      matcher.free();
    }
  }
} finally {
  engine.free();
}
console.log(JSON.stringify({ cases: cases.length, incomplete }, null, 2));
