const fs = require("node:fs");
const path = require("node:path");
const crypto = require("node:crypto");

const [modulePath, inputPath, query, pos, policy, normalization = "nfc"] = process.argv.slice(2);
const input = fs.readFileSync(inputPath);
const text = input.toString("utf8");
const component = process.env.KFIND_COMPONENT_RESOURCE
  ? fs.readFileSync(process.env.KFIND_COMPONENT_RESOURCE)
  : undefined;
const started = performance.now();
// Capture the memory of the same wasm-bindgen Node instance used for search.
const NativeInstance = WebAssembly.Instance;
let memory;
let pkg;
try {
  WebAssembly.Instance = class extends NativeInstance {
    constructor(module, imports) {
      super(module, imports);
      memory = this.exports.memory;
    }
  };
  pkg = require(path.resolve(modulePath));
} finally {
  WebAssembly.Instance = NativeInstance;
}
if (!(memory instanceof WebAssembly.Memory)) throw new Error("WASM memory export unavailable");
const engine = component ? pkg.Kfind.withResources({ component }) : new pkg.Kfind();
const initialized = performance.now();
const options = { pos, normalization };
const matcher = policy === "standard"
  ? engine.compile(query, options)
  : engine.compileRobust(query, policy, options);
const compiled = performance.now();
const search = policy === "standard"
  ? () => matcher.findAll(text).length
  : () => matcher.findAll(text).matches.length;
const firstStarted = performance.now();
const count = search();
const firstMs = performance.now() - firstStarted;
const latencies = [];
for (let run = 0; run < 21; run += 1) {
  const sample = performance.now();
  if (search() !== count) throw new Error("unstable match count");
  latencies.push(performance.now() - sample);
}
latencies.sort((a, b) => a - b);
console.log(JSON.stringify({
  policy,
  query,
  pos,
  normalization,
  inputBytes: input.length,
  sha256: crypto.createHash("sha256").update(input).digest("hex"),
  matches: count,
  initializationMs: initialized - started,
  compileMs: compiled - initialized,
  firstMs,
  p50Ms: latencies[10],
  p95Ms: latencies[19],
  maxRssKiB: process.resourceUsage().maxRSS,
  wasmMemoryBytes: memory.buffer.byteLength,
}));
matcher.free();
engine.free();
