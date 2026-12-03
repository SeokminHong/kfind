import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";

const [directory, resourceDirectory] = process.argv.slice(2);
assert(directory && resourceDirectory, "usage: node measure.mjs WASM_NODE_DIR RESOURCE_DIR");
const require = createRequire(import.meta.url);
const digest = (value) => createHash("sha256").update(value).digest("hex");
const NativeInstance = WebAssembly.Instance;
let memory;
const importStart = performance.now();
WebAssembly.Instance = new Proxy(NativeInstance, {
  construct(target, arguments_) {
    const instance = Reflect.construct(target, arguments_);
    memory = instance.exports.memory;
    return instance;
  },
});
let Kfind;
try {
  ({ Kfind } = require(resolve(directory, "kfind.js")));
} finally {
  WebAssembly.Instance = NativeInstance;
}
const startup = performance.now() - importStart;
assert(memory instanceof WebAssembly.Memory);
const resources = {
  fullPos: readFileSync(join(resourceDirectory, "lexicon.bin")),
  component: readFileSync(join(resourceDirectory, "morphology-component-compact.kfc")),
  enrichedPredicates: readFileSync(join(resourceDirectory, "predicates.enriched.tsv"), "utf8"),
};
const resourceStart = performance.now();
const engine = Kfind.withResources(resources);
const initialization = performance.now() - resourceStart;
const afterInitialization = memory.buffer.byteLength;
const sources = [
  ["raw", "사용자가 입력을 검증했다.\n".repeat(2_500), { scope: "raw" }],
  ["markdown", "🙂 **사용자**가 입력을 검증**했다**.\n\n".repeat(2_500), { extension: "md" }],
  ["comments", "/// 🙂 **사용자**가 입력을 검증**했다**.\n".repeat(2_500),
    { scope: "comments", extension: "rs" }],
];
const report = { startup, initialization, afterInitialization, workloads: {} };
try {
  const matcher = engine.compileSearch("n:사용자 v:검증하다");
  try {
    for (const [label, text, view] of sources) {
      for (const details of [false, true]) {
        const times = [];
        let hash;
        for (let run = 0; run <= 5; run += 1) {
          const start = performance.now();
          const output = matcher.search(text, { ...view, details });
          const elapsed = performance.now() - start;
          assert.equal(output.matches.length, 2_500);
          const result = digest(JSON.stringify(output));
          if (hash) assert.equal(result, hash);
          hash = result;
          if (run > 0) times.push(elapsed);
        }
        report.workloads[`${label}-${details ? "details" : "basic"}`] = {
          times, hash, inputSha256: digest(text), memory: memory.buffer.byteLength,
        };
      }
    }
  } finally {
    matcher.free();
  }
} finally {
  engine.free();
}
report.retained = memory.buffer.byteLength;
console.log(JSON.stringify(report));
