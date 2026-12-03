import assert from "node:assert/strict";
import { readFileSync, unlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const directory = process.argv[2];
assert(directory, "usage: node share-wasm-module.mjs PACKAGE_DIR");
const shared = join(directory, "generated", "kfind_bg.wasm");
const duplicate = join(directory, "node", "kfind_bg.wasm");
assert(readFileSync(shared).equals(readFileSync(duplicate)),
  "Node.js and bundler targets must contain identical WASM bytes");

const nodeEntry = join(directory, "node", "kfind.js");
const source = readFileSync(nodeEntry, "utf8");
const local = 'const wasmPath = `${__dirname}/kfind_bg.wasm`;';
assert.equal(source.split(local).length, 2, "unexpected wasm-bindgen Node.js loader");
writeFileSync(nodeEntry, source.replace(local, 'const wasmPath = `${__dirname}/../generated/kfind_bg.wasm`;'));
unlinkSync(duplicate);
