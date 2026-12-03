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

const shape = (atom, core, token, coreFragments, tokenFragments, edits, precision) => ({
  atom, core, token, coreFragments, tokenFragments, edits, precision,
});
const sortRanges = (atoms) => atoms.map((atom) => JSON.stringify(atom)).sort();
const span = ({ start, end }, convert) => [convert(start), convert(end)];
const identity = (value) => value;
const decision = (evaluation, convert, native) => evaluation ? [
  evaluation.verification,
  evaluation.alternatives.map((entry) => [
    entry.role, entry.predicate ?? null, (native ? entry.predicate_pos : entry.predicatePos) ?? null,
    (native ? entry.supports_query_origin : entry.supportsQueryOrigin) ?? null,
    native ? entry.frame_support : entry.frameSupport,
    (native ? entry.absolute_subjects : entry.subjects).map((parts) => parts.map((range) => span(range, convert))),
    (native ? entry.absolute_objects : entry.objects).map((parts) => parts.map((range) => span(range, convert))),
  ]),
] : null;

try {
  for (const [name, text, query, policy, source, expectedVerification = "complete"] of workloads) {
    const path = join(directory, `${name}.${source.extension ?? (source.scope === "comments" ? "rs" : "txt")}`);
    writeFileSync(path, text);
    const flags = [];
    if (policy.mode) flags.push(`--${policy.mode}`);
    if (source.scope !== "auto") flags.push(`--${source.scope}`);
    for (const feature of ["fuzzy", "precise", "derived"]) {
      if (policy[feature]) flags.push(`--${feature}`);
    }
    const result = spawnSync(resolve(nativePath), ["--json", "--line-number", "--column", "--data-dir", resolve(resources), ...flags, "--", query, path], {
      encoding: "utf8",
    });
    assert.equal(result.status, expectedVerification === "complete" ? 0 : 2, `${name}: ${result.stderr}`);
    if (expectedVerification !== "complete") assert(result.stderr.includes(expectedVerification));
    const native = result.stdout.trimEnd().split("\n").map((record) => JSON.parse(record));
    const utf8 = Buffer.from(text);
    const nativeAtoms = native.flatMap((record) => {
      assert.equal(record.offset_unit, "utf8-bytes");
      assert.equal(record.line, utf8.subarray(0, record.absolute_byte_offset).toString("utf8").split("\n").length);
      assert.equal(record.column, [...Buffer.from(record.text).subarray(0, record.spans[0].token.start).toString("utf8")].length + 1);
      const offset = (index) => record.absolute_byte_offset + index;
      const spans = record.spans.concat(source.details
        ? (record.alternate_analyses ?? []).flatMap((analysis) => analysis.spans)
        : []);
      return spans.map((atom) => shape(atom.atom,
        span(atom.core, offset), span(atom.token, offset),
        (atom.core_fragments ?? []).map((range) => span(range, offset)),
        (atom.token_fragments ?? []).map((range) => span(range, offset)),
        source.details ? (atom.recoveries ?? []).map((edit) =>
          [edit.rule, edit.cost, edit.observed, edit.corrected, edit.absolute_source_edits.map((range) => span(range, identity))]) : [],
        source.details ? decision(atom.precision, identity, true) : null));
    });
    const bytes = (index) => Buffer.byteLength(text.slice(0, index));
    const outcome = report.outcomes[name];
    const analyses = outcome.result.matches.flatMap((match) => [match, ...(match.alternatives ?? [])]);
    const nodeAtoms = analyses.flatMap((match) => match.atoms.map((atom, index) => {
      const queryAtom = match.queryAtomIndices?.[index] ?? index;
      return shape(queryAtom, span(atom.core, bytes), span(atom.token, bytes),
        (atom.coreFragments ?? []).map((range) => span(range, bytes)),
        (atom.tokenFragments ?? []).map((range) => span(range, bytes)),
        (match.recoveries ?? []).filter((edit) => edit.queryAtomIndex === queryAtom).map((edit) =>
          [edit.rule, edit.cost, edit.observed, edit.corrected, edit.sourceEdits.map((range) => span(range, bytes))]),
        decision(match.precision?.find((item) => item.queryAtomIndex === queryAtom), bytes, false));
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
    assert.equal(browser.large.returnSha256, report.large.returnSha256);
    report.browser = browser;
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
console.log(JSON.stringify(report, null, 2));
