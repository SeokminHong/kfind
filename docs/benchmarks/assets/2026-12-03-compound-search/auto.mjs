import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const paths = process.argv.slice(2);
assert.equal(paths.length, 2, "usage: node auto.mjs BASE_PACKAGE CANDIDATE_PACKAGE");
const engines = await Promise.all(paths.map(async (path) => {
  const { createKfind } = await import(pathToFileURL(resolve(path, "node.js")));
  return createKfind();
}));
const query = "n:사용자 ".repeat(24).trimEnd();
const phrase = "사용자가 ".repeat(24).trimEnd();
const inputs = {
  dense: `${phrase}.\n`.repeat(2400),
  sparse: `${"모듈을 읽었다.\n".repeat(2500)}${phrase}.\n`.repeat(2),
};
const report = {};
const matchers = engines.map((engine) => engine.compile(query, { fuzzy: true, precise: true, maxGap: 8 }));
try {
  for (const [density, input] of Object.entries(inputs)) {
    const operations = {};
    for (const [name, limit] of [["first", 1], ["limited", 16], ["all", undefined]]) {
      const raw = matchers[0].search(input, { limit, scope: "raw" });
      for (const matcher of matchers) {
        assert.deepEqual(matcher.search(input, { limit, scope: "raw" }), raw);
        assert.deepEqual(matcher.search(input, { limit, scope: "auto" }), raw);
      }
      const data = [[], []];
      for (let sample = 0; sample <= 5; sample += 1) {
        for (const index of sample % 2 ? [1, 0] : [0, 1]) {
          const start = performance.now();
          matchers[index].search(input, { limit, scope: "auto" });
          if (sample > 0) data[index].push(performance.now() - start);
        }
      }
      operations[name] = { matches: raw.matches.length, data };
    }
    report[density] = { bytes: Buffer.byteLength(input), sha256: createHash("sha256").update(input).digest("hex"), operations };
  }
} finally {
  matchers.forEach((matcher) => matcher.free());
  engines.forEach((engine) => engine.free());
}
console.log(JSON.stringify(report, null, 2));
