import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { exercise, workloads } from "./platform-workloads.mjs";

const [packageDirectory, nativePath, resources, browserReport] = process.argv.slice(2);
assert(packageDirectory && nativePath && resources,
  "usage: node platform-node.mjs PACKAGE_DIR NATIVE_BINARY RESOURCE_DIR [BROWSER_REPORT]");
const load = (path) => import(pathToFileURL(resolve(packageDirectory, path)));
const originalInstance = WebAssembly.Instance;
let memory;
let createKfind;
try {
  // The generated Node binding instantiates its WASM module during import.
  WebAssembly.Instance = class extends originalInstance {
    constructor(...args) {
      super(...args);
      memory = this.exports.memory;
    }
  };
  ({ createKfind } = await load("node.js"));
} finally {
  WebAssembly.Instance = originalInstance;
}
const report = await exercise(createKfind);
report.versions = process.versions;
report.maxRssBytes = process.resourceUsage().maxRSS * 1024;
assert(memory instanceof WebAssembly.Memory);
report.linearMemory = memory.buffer.byteLength;
const directory = mkdtempSync(join(tmpdir(), "kfind-integration-"));

const shape = (atom, core, token, coreFragments, tokenFragments, edits) => ({
  atom, core, token, coreFragments, tokenFragments, edits,
});
const sortRanges = (atoms) => atoms.map((atom) => JSON.stringify(atom)).sort();
const span = ({ start, end }, convert) => [convert(start), convert(end)];

try {
  for (const [name, text, query, policy, source] of workloads) {
    const path = join(directory, `${name}.${source.extension ?? (source.scope === "comments" ? "rs" : "txt")}`);
    writeFileSync(path, text);
    const flags = [];
    if (policy.mode) flags.push(`--${policy.mode}`);
    if (source.scope !== "auto") flags.push(`--${source.scope}`);
    for (const feature of ["fuzzy", "precise", "derived"]) {
      if (policy[feature]) flags.push(`--${feature}`);
    }
    const result = spawnSync(resolve(nativePath), ["--json", "--data-dir", resolve(resources), ...flags, "--", query, path], {
      encoding: "utf8",
    });
    assert.equal(result.status, 0, `${name}: ${result.stderr}`);
    const native = result.stdout.trimEnd().split("\n").map((record) => JSON.parse(record));
    const nativeAtoms = native.flatMap((record) => {
      assert.equal(record.offset_unit, "utf8-bytes");
      const offset = (index) => record.absolute_byte_offset + index;
      return record.spans.map((atom) => shape(atom.atom,
        span(atom.core, offset), span(atom.token, offset),
        (atom.core_fragments ?? []).map((range) => span(range, offset)),
        (atom.token_fragments ?? []).map((range) => span(range, offset)),
        source.details ? (atom.recoveries ?? []).map((edit) =>
          [edit.rule, edit.cost, edit.observed, edit.corrected, edit.absolute_source_edits.map((range) => span(range, (value) => value))]) : []));
    });
    const bytes = (index) => Buffer.byteLength(text.slice(0, index));
    const outcome = report.outcomes[name];
    const nodeAtoms = outcome.result.matches.flatMap((match) => match.atoms.map((atom, index) => {
      const queryAtom = match.queryAtomIndices?.[index] ?? index;
      return shape(queryAtom, span(atom.core, bytes), span(atom.token, bytes),
        (atom.coreFragments ?? []).map((range) => span(range, bytes)),
        (atom.tokenFragments ?? []).map((range) => span(range, bytes)),
        (match.recoveries ?? []).filter((edit) => edit.queryAtomIndex === queryAtom).map((edit) =>
          [edit.rule, edit.cost, edit.observed, edit.corrected, edit.sourceEdits.map((range) => span(range, bytes))]));
    }));
    assert.deepEqual(sortRanges(nodeAtoms), sortRanges(nativeAtoms), name);
    outcome.nativeAtomCount = nativeAtoms.length;
    outcome.sha256 = createHash("sha256").update(text).digest("hex");
  }
  if (browserReport) {
    const browser = JSON.parse(readFileSync(browserReport, "utf8"));
    for (const [name, outcome] of Object.entries(report.outcomes)) {
      assert.deepEqual(browser.outcomes[name].result, outcome.result, name);
    }
    report.browser = browser;
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(report, null, 2));
