import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [directory, resource, filename] = process.argv.slice(2);
const wasm = await import(pathToFileURL(resolve(directory, "kfind.js")));
const module = readFileSync(resolve(directory, "kfind_bg.wasm"));
const text = readFileSync(filename, "utf8");
const component = readFileSync(resource);
const started = performance.now();
const { memory } = wasm.initSync({ module });
const engine = wasm.Kfind.withResources({ component });
const initialized = performance.now();
const matcher = engine.compileRobust("v:읽다", "exploratory");
const compiled = performance.now();
const first = matcher.findAll(text);
const firstMs = performance.now() - compiled;
const readings = [];
for (let index = 0; index < 21; index++) {
  const at = performance.now();
  const { matches } = matcher.findAll(text);
  readings.push(performance.now() - at);
  if (matches.length !== first.matches.length) {
    throw new Error("Repeated search changed the match count");
  }
}
readings.sort((a, b) => a - b);
const desk = engine.compileRobust("n:안내소", "exploratory");
const corrected = desk.findAll("🙂 아낸소에서 기다렸다.").matches.length;
console.log(
  JSON.stringify({
    initializationMs: initialized - started,
    compileMs: compiled - initialized,
    firstMs,
    p50Ms: readings[10],
    p95Ms: readings[19],
    matches: first.matches.length,
    corrected,
    moduleBytes: module.length,
    linearMemoryBytes: memory.buffer.byteLength,
  }),
);
desk.free();
matcher.free();
engine.free();
