import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { resolve } from "node:path";

const [directory, path] = process.argv.slice(2);
const { Kfind } = createRequire(import.meta.url)(resolve(directory, "kfind.js"));
const engine = new Kfind();
const bytes = readFileSync(path);
const start = performance.now();
engine.loadComponentResource(bytes);
console.log(JSON.stringify({ elapsed: performance.now() - start, loaded: engine.componentResourceLoaded }));
engine.free();
