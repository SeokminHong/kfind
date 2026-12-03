import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { brotliCompressSync, constants, gzipSync } from "node:zlib";

const [profile, dir, featureTree, reportPath] = process.argv.slice(2);
const contextual = profile === "contextual";
const cargoFeatures = {};
for (const line of featureTree.split("\n")) {
  const [pkg, features] = line.replace(/ \(\*\)$/, "").split("|");
  if (pkg.startsWith("kfind")) {
    cargoFeatures[pkg.split(" ")[0]] = features.split(",").filter(Boolean);
  }
}
assert.equal(cargoFeatures["kfind-wasm"].includes("contextual-evidence"), contextual);
for (const [pkg, feature] of [
  ["kfind", "contextual-evidence"],
  ["kfind", "robust"],
  ["kfind-matcher", "contextual-evidence"],
  ["kfind-matcher", "robust"],
  ["kfind-morph", "syntax-diagnostics"],
]) {
  assert.equal(cargoFeatures[pkg].includes(feature), true, `${pkg}: ${feature}`);
}

const artifacts = {};
const require = createRequire(import.meta.url);
const compressedSizes = new Map();
const brotliQuality = 6;
const externalHeaders = [
  "KFCMPLT\0\x05\0\0\0", "KFCMPLT\0\x06\0\0\0", "KFCMPLT\0\x07\0\0\0",
  "KFPOS\0\x01\0",
].map((header) => Buffer.from(header));
const frameMagic = Buffer.from("KFPF1\0");
externalHeaders.push(Buffer.concat([frameMagic, Buffer.from(
  "a8ab7d044d4f6341e0f217db63f38f4d18beed3e1f153130f6cb4e9494fea1d6", "hex",
)]));
const binaryPath = "generated/kfind_bg.wasm";
const binary = readFileSync(join(dir, binaryPath));
for (const [target, subdir] of [["bundler", "generated"], ["nodejs", "node"]]) {
  const files = {};
  const directory = join(dir, subdir);
  const names = ["kfind.js", "kfind.d.ts", "kfind_bg.wasm.d.ts"];
  if (target === "bundler") names.push("kfind_bg.js");
  for (const [name, bytes] of [
    ...names.map((name) => [name, readFileSync(join(directory, name))]),
    ["kfind_bg.wasm", binary],
  ]) {
    files[name] = {
      bytes: bytes.length,
      sha256: createHash("sha256").update(bytes).digest("hex"),
    };
    if (name === "kfind_bg.wasm") {
      const hash = files[name].sha256;
      if (!compressedSizes.has(hash)) {
        compressedSizes.set(hash, {
          gzipBytes: gzipSync(bytes).length,
          brotliBytes: brotliCompressSync(bytes, {
            params: { [constants.BROTLI_PARAM_QUALITY]: brotliQuality },
          }).length,
        });
      }
      Object.assign(files[name], compressedSizes.get(hash));
    }
  }
  for (const header of externalHeaders) {
    assert.ok(!binary.includes(header), `${target}: embedded resource ${header.toString("hex")}`);
  }
  if (!contextual) assert.ok(!binary.includes(frameMagic), `${target}: frame decoder in Core`);
  const declarations = readFileSync(join(directory, "kfind.d.ts"), "utf8");
  const declaredNames = [...declarations.matchAll(/^export (?:class|function|type|interface|const) (\w+)/gm)]
    .map((match) => match[1]);
  const declaredExports = [...new Set(declaredNames)].sort();
  const entry = join(directory, "kfind.js");
  const bundleExports = target === "bundler"
    ? readFileSync(entry, "utf8").match(/export\s*\{([^}]+)\}\s*from "\.\/kfind_bg\.js"/)[1]
      .split(",").map((name) => name.trim()).filter(Boolean)
    : Object.keys(require(entry)).filter((name) => !name.startsWith("__"));
  const exports = bundleExports.sort();
  const wasmExports = WebAssembly.Module.exports(new WebAssembly.Module(binary))
    .map(({ name }) => name).sort();
  for (const name of ["ContextualMatcher", "PredicateFrameResource"]) {
    assert.equal(exports.includes(name), contextual, `${target}: ${name}`);
    assert.equal(declaredExports.includes(name), contextual, `${target} types: ${name}`);
  }
  assert.equal(/\bcompileContextual\(/.test(declarations), contextual);
  assert.equal(wasmExports.includes("kfind_compileContextual"), contextual);
  artifacts[target] = { binaryPath, exports, declaredExports, wasmExports, files };
}
assert.deepEqual(artifacts.bundler.exports, artifacts.nodejs.exports);
assert.deepEqual(artifacts.bundler.declaredExports, artifacts.nodejs.declaredExports);

const command = (file, ...args) => execFileSync(file, args, { encoding: "utf8" }).trim();
const resources = {
  component: { formats: [5, 6, 7], engineVersion: "exact" },
  fullPos: { format: "KFPOS/1", optional: true },
  enrichedPredicates: { format: "TSV", optional: true },
};
if (contextual) resources.predicateFrames = { format: "KFPF1", optional: true };
const report = {
  profile,
  revision: command("git", "rev-parse", "HEAD"),
  engineVersion: command("node", "-p", "require('./packages/kfind/package.json').version"),
  cargoFeatures,
  rust: command("rustc", "--version"),
  wasmPack: command("wasm-pack", "--version"),
  node: process.version,
  compression: { zlib: process.versions.zlib, brotli: process.versions.brotli, brotliQuality },
  resources,
  artifacts,
};
writeFileSync(reportPath, JSON.stringify(report, null, 2) + "\n");
