import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";

const [binaryArg, dataArg, mode = "score"] = process.argv.slice(2);
assert(binaryArg && dataArg && ["score", "inspect", "documents", "comment-documents"].includes(mode),
  "usage: node natural-corrections-2.mjs KFIND DATA_DIR [score|inspect|documents|comment-documents]");
const binary = resolve(binaryArg);
const dataDir = resolve(dataArg);
const hash = (data) => createHash("sha256").update(data).digest("hex");
const commentDocuments = mode === "comment-documents";
const manifest = readFileSync(new URL(commentDocuments ? "natural-source-comments-2.tsv" : "natural-corrections-2.tsv",
  import.meta.url), "utf8");
const [header, ...rows] = manifest.trimEnd().split("\n");
const keys = header.split("\t");
const annotations = mode === "documents" || commentDocuments
  ? readFileSync(new URL(commentDocuments ? "natural-source-comments-documents-2.tsv" : "natural-corrections-documents-2.tsv",
    import.meta.url), "utf8")
  : undefined;
const documentGold = annotations?.trimEnd().split("\n").slice(1).map((row) => row.split("\t"));
const sources = new Map();
const reports = [];

async function readSource(repo, revision, path) {
  const url = `https://raw.githubusercontent.com/${repo}/${revision}/${path}`;
  if (!sources.has(url)) {
    const response = await fetch(url);
    assert(response.ok, `${url}: HTTP ${response.status}`);
    const bytes = Buffer.from(await response.arrayBuffer());
    sources.set(url, { hash: hash(bytes), text: bytes.toString("utf8") });
  }
  return sources.get(url);
}

function sourceLine(text, anchor) {
  const lines = text.split(/\r?\n/);
  const indexes = lines.flatMap((line, index) => line.includes(anchor) ? [index] : []);
  assert.equal(indexes.length, 1, anchor);
  return { text: lines[indexes[0]], line: indexes[0] + 1 };
}

function goldRanges(text, anchor, targetSpan, additional) {
  const bytes = Buffer.from(text);
  const span = targetSpan || anchor.split(" ")[0];
  assert(anchor.startsWith(span), span);
  const target = Buffer.from(span);
  const start = bytes.indexOf(Buffer.from(anchor));
  assert(start >= 0, anchor);
  const ranges = [`${start}:${start + target.length}`];
  for (const token of additional.split(" ").filter(Boolean)) {
    const match = Buffer.from(token);
    let offset = -1;
    while ((offset = bytes.indexOf(match, offset + 1)) >= 0) {
      ranges.push(`${offset}:${offset + match.length}`);
    }
  }
  return new Set(ranges);
}

function documentRanges(text, annotations) {
  const offsets = [];
  let start = 0;
  const lines = text.split("\n");
  for (const line of lines) {
    offsets.push(start);
    start += Buffer.byteLength(line) + 1;
  }
  return new Set(annotations.flatMap(([, , lineNumber, token]) => {
    const index = Number(lineNumber) - 1;
    const bytes = Buffer.from(lines[index]);
    const word = Buffer.from(token);
    const spans = [];
    let offset = -1;
    while ((offset = bytes.indexOf(word, offset + 1)) >= 0) {
      const begin = offsets[index] + offset;
      spans.push(`${begin}:${begin + word.length}`);
    }
    assert(spans.length > 0, `${lineNumber}: ${token}`);
    return spans;
  }));
}

function search(text, query, options, file) {
  const result = spawnSync(binary, ["--data-dir", dataDir, file ? "--comments" : "--raw", "--json",
    ...options, "--", query, file ?? "-"], { input: file ? undefined : text, encoding: "utf8" });
  assert([0, 1, 2].includes(result.status) && (result.status !== 2 || result.stdout),
    result.stderr || String(result.error));
  const candidates = result.stdout.split("\n").filter(Boolean).flatMap((line) => {
    const record = JSON.parse(line);
    return record.spans.map(({ token }) =>
      `${record.absolute_byte_offset + token.start}:${record.absolute_byte_offset + token.end}`);
  });
  return { ranges: new Set(candidates), diagnostics: result.stderr.trim() };
}

for (const row of rows) {
  const values = row.split("\t");
  const entry = Object.fromEntries(keys.map((key, index) => [key, values[index] ?? ""]));
  const entries = documentGold?.filter(([id]) => id === entry.id);
  if (entries?.length === 0) continue;
  const before = await readSource(entry.repo, entry.before_revision, entry.path);
  const after = await readSource(entry.repo, entry.after_revision, entry.path);
  const tests = [];
  for (const [name, source, anchor, span] of [
    ["observed", before, entry.observed, entry.observed_span],
    ["corrected", after, entry.corrected, entry.corrected_span],
  ]) {
    const line = sourceLine(source.text, anchor);
    const target = entries
      ? documentRanges(source.text, entries.filter(([, version]) => version === name))
      : goldRanges(line.text, anchor, span, entry.additional_tokens);
    const matches = {};
    if (mode !== "inspect") {
      const directory = commentDocuments ? mkdtempSync(join(tmpdir(), "kfind-comment-eval-")) : undefined;
      const file = directory ? join(directory, basename(entry.path)) : undefined;
      try {
        if (file) writeFileSync(file, source.text);
        for (const [policy, options] of [
          ["smart", []], ["fuzzy", ["--fuzzy"]], ["precise", ["--precise"]],
          ["combined", ["--fuzzy", "--precise"]],
        ]) {
          const result = search(entries ? source.text : line.text, `${entry.pos}:${entry.query}`, options, file);
          matches[policy] = { ranges: [...result.ranges], diagnostics: result.diagnostics };
        }
      } finally {
        if (directory) rmSync(directory, { recursive: true, force: true });
      }
    }
    tests.push({ name, line: line.line, sourceHash: source.hash, gold: [...target], matches });
  }
  const source = entry.pr ? `pull/${entry.pr}` : `commit/${entry.after_revision}`;
  reports.push({ id: entry.id, kind: entry.kind, source: `https://github.com/${entry.repo}/${source}`, tests });
}

function metrics(rows, policy) {
  let tp = 0;
  let fp = 0;
  let fn = 0;
  let tn = 0;
  let recovered = 0;
  let newlyMissed = 0;
  let newFalsePositives = 0;
  for (const { gold, matches } of rows) {
    const expected = new Set(gold);
    const actual = new Set(matches[policy].ranges);
    const baseline = new Set(matches.smart.ranges);
    for (const range of expected) {
      if (actual.has(range)) {
        tp += 1;
        if (!baseline.has(range)) recovered += 1;
      } else {
        fn += 1;
        if (baseline.has(range)) newlyMissed += 1;
      }
    }
    for (const range of actual) {
      if (!expected.has(range)) {
        fp += 1;
        if (!baseline.has(range)) newFalsePositives += 1;
      }
    }
    if (!actual.size && !expected.size) tn += 1;
  }
  const precision = tp + fp ? tp / (tp + fp) : 0;
  const recall = tp + fn ? tp / (tp + fn) : 0;
  const f1 = precision + recall ? 2 * precision * recall / (precision + recall) : 0;
  const raw = { tp, fp, tn, fn, precision, recall, f1 };
  return { raw, contractAdjusted: raw, contractReviews: 0, recovered, newlyMissed, newFalsePositives };
}

const quality = {};
if (mode !== "inspect") {
  const policies = ["smart", "fuzzy", "precise", "combined"];
  for (const version of ["observed", "corrected"]) {
    const kinds = [...new Set(reports.map((item) => item.kind))];
    quality[version] = Object.fromEntries(policies.map((policy) => {
      const rows = (subset) => reports
        .filter(({ kind }) => subset.includes(kind))
        .flatMap(({ tests }) => tests.filter(({ name }) => name === version));
      const byKind = Object.fromEntries(kinds.map((kind) => [kind, metrics(rows([kind]), policy)]));
      const macroAverage = {};
      for (const metric of ["precision", "recall", "f1"]) {
        macroAverage[metric] = Object.values(byKind).reduce((sum, result) => sum + result.raw[metric], 0) / kinds.length;
      }
      return [policy, { micro: metrics(rows(kinds), policy), macroAverage, byKind }];
    }));
  }
}

console.log(JSON.stringify({
  unit: commentDocuments ? "source-comments" : mode === "documents" ? "document" : "line",
  fixture: hash(manifest), annotations: annotations && hash(annotations), quality, reports,
}, null, 2));
