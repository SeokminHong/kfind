import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";

const [dependency, binding, input, output] = process.argv.slice(2);
if (!output)
  throw new Error(
    "usage: browser.mjs PLAYWRIGHT_PACKAGE WASM_DIR TEXT OUTPUT.json",
  );
const require = createRequire(import.meta.url);
const { chromium } = require(resolve(dependency));
const js = readFileSync(join(binding, "kfind.js"));
const wasm = readFileSync(join(binding, "kfind_bg.wasm"));
const text = readFileSync(input);
const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

async function measure(body) {
  const now = () => performance.now();
  const start = now();
  const response = await fetch("/kfind_bg.wasm");
  const bytes = await response.arrayBuffer();
  const fetched = now();
  const module = await WebAssembly.compile(bytes);
  const compiled = now();
  const binding = await import("/kfind.js");
  const loaded = now();
  const exports = binding.initSync({ module });
  const instantiated = now();
  const engine = new binding.Kfind();
  const initialized = now();
  const matcher = engine.compile("보다", {
    boundary: "any",
    pos: "verb",
    normalization: "canonical",
  });
  const prepared = now();
  const memory_at_init = exports.memory.buffer.byteLength;
  let hits;
  const samples_ms = [];
  for (let sample = 0; sample < 201; sample++) {
    const before = now();
    const found = matcher.findAll(body);
    samples_ms.push(now() - before);
    if (sample === 0) hits = found.map(({ start, end }) => [start, end]);
    else if (found.length !== hits.length)
      throw new Error("unstable hit count");
  }
  const memory_after_search = exports.memory.buffer.byteLength;
  matcher.free();
  engine.free();
  return {
    stages_ms: {
      fetch: fetched - start,
      compile: compiled - fetched,
      binding: loaded - compiled,
      instantiate: instantiated - loaded,
      engine: initialized - instantiated,
      query_compile: prepared - initialized,
    },
    samples_ms,
    hits,
    memory_at_init,
    memory_after_search,
    memory_after_free: exports.memory.buffer.byteLength,
  };
}

const worker = `onmessage = async ({ data }) => {
  try { postMessage(await (${measure.toString()})(data)); }
  catch (error) { postMessage({ error: error.stack }); }
};`;
const routes = new Map([
  [
    "/",
    [
      "text/html; charset=utf-8",
      "<!doctype html><title>kfind benchmark</title>",
    ],
  ],
  ["/kfind.js", ["text/javascript", js]],
  ["/kfind_bg.wasm", ["application/wasm", wasm]],
  ["/input", ["text/plain; charset=utf-8", text]],
  ["/worker.js", ["text/javascript", worker]],
]);
const server = createServer((request, response) => {
  const route = routes.get(request.url);
  if (!route) {
    response.writeHead(404).end();
    return;
  }
  response
    .writeHead(200, { "Content-Type": route[0], "Cache-Control": "no-store" })
    .end(route[1]);
});
await new Promise((ready, reject) =>
  server.once("error", reject).listen(0, "127.0.0.1", ready),
);
const origin = `http://127.0.0.1:${server.address().port}`;
const runs = [];
try {
  for (let iteration = 0; iteration < 6; iteration++) {
    const order = iteration % 2 ? ["worker", "main"] : ["main", "worker"];
    for (const mode of order) {
      const browser = await chromium.launch({
        channel: "chrome",
        headless: true,
      });
      try {
        const page = await browser.newPage();
        await page.goto(origin);
        await page.addScriptTag({
          content: `globalThis.measure = ${measure.toString()};`,
        });
        const report = await page.evaluate(async (mode) => {
          const body = await (await fetch("/input")).text();
          if (mode === "main") return globalThis.measure(body);
          const worker = new Worker("/worker.js");
          try {
            const start = performance.now();
            const result = await new Promise((resolve, reject) => {
              worker.onmessage = ({ data }) =>
                data.error ? reject(new Error(data.error)) : resolve(data);
              worker.onerror = reject;
              worker.postMessage(body);
            });
            return {
              ...result,
              worker_round_trip_ms: performance.now() - start,
            };
          } finally {
            worker.terminate();
          }
        }, mode);
        runs.push({ iteration, mode, browser: browser.version(), ...report });
      } finally {
        await browser.close();
      }
    }
  }
  const expected = JSON.stringify(runs[0].hits);
  if (runs.some((run) => JSON.stringify(run.hits) !== expected)) {
    throw new Error("browser modes returned different spans");
  }
  const dependencies = {
    playwright: require(resolve(dependency, "package.json")).version,
  };
  writeFileSync(
    output,
    JSON.stringify({
      dependencies,
      wasm_bytes: wasm.length,
      wasm_sha256: sha256(wasm),
      binding_sha256: sha256(js),
      source_bytes: text.length,
      source_sha256: sha256(text),
      coordinate: "utf16",
      runs,
    }) + "\n",
  );
} finally {
  await new Promise((closed, reject) =>
    server.close((error) => (error ? reject(error) : closed())),
  );
}
