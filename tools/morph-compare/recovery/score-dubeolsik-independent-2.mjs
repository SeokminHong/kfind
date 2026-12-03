import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const [binary, resources, fixture] = process.argv.slice(2).map((entry) => resolve(entry));
assert(binary && resources && fixture, "usage: node score-dubeolsik-independent-2.mjs KFIND DATA_DIR FIXTURE");
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const source = readFileSync(fixture);
const seeds = new Map();
const pos = { noun: "n", verb: "v", adjective: "adj" };
for (const line of source.toString("utf8").trimEnd().split("\n")) {
  const row = JSON.parse(line);
  const bytes = Buffer.from(row.text);
  if (!seeds.has(row.seed)) {
    const before = bytes.subarray(0, row.gold_byte_start).toString("utf8");
    const after = bytes.subarray(row.gold_byte_end).toString("utf8");
    seeds.set(row.seed, {
      query: `${pos[row.pos]}:${row.query}`,
      rows: [{
        id: `${row.seed}:clean`,
        error: "clean",
        text: before + row.standard + after,
        gold_byte_start: row.gold_byte_start,
        gold_byte_end: row.gold_byte_start + Buffer.byteLength(row.standard),
      }],
    });
  }
  seeds.get(row.seed).rows.push(row);
}

const policies = { smart: [], fuzzy: ["--fuzzy"], precise: ["--precise"], combined: ["--fuzzy", "--precise"] };
const evidence = [];
for (const { query, rows } of seeds.values()) {
  const input = rows.map(({ text }) => text).join("\n") + "\n";
  const positions = rows.map((row) => ({ ...row, matches: {} }));
  for (const [policy, options] of Object.entries(policies)) {
    const result = spawnSync(binary, ["--data-dir", resources, "--raw", "--line-number", "--json",
      ...options, "--", query, "-"], { input, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
    assert([0, 1, 2].includes(result.status) && (result.status !== 2 || result.stdout),
      result.stderr || String(result.error));
    for (const position of positions) position.matches[policy] = [];
    for (const line of result.stdout.trimEnd().split("\n").filter(Boolean)) {
      const record = JSON.parse(line);
      const row = positions[record.line - 1];
      assert.equal(record.text, row.text);
      row.matches[policy].push(...record.spans.map(({ token }) => [token.start, token.end]));
    }
  }
  evidence.push(...positions);
}

function summarize(rows, policy) {
  let tp = 0;
  let fp = 0;
  let recovered = 0;
  let newlyMissed = 0;
  let newFalsePositives = 0;
  for (const row of rows) {
    const gold = `${row.gold_byte_start}:${row.gold_byte_end}`;
    const previous = new Set(row.matches.smart.map((span) => span.join(":")));
    const actual = new Set(row.matches[policy].map((span) => span.join(":")));
    tp += Number(actual.has(gold));
    recovered += Number(actual.has(gold) && !previous.has(gold));
    newlyMissed += Number(previous.has(gold) && !actual.has(gold));
    for (const range of actual) {
      if (range === gold) continue;
      fp += 1;
      newFalsePositives += Number(!previous.has(range));
    }
  }
  const precision = tp + fp ? tp / (tp + fp) : 0;
  const recall = rows.length ? tp / rows.length : 0;
  const f1 = precision + recall ? 2 * precision * recall / (precision + recall) : 0;
  const raw = { tp, fp, tn: 0, fn: rows.length - tp, precision, recall, f1 };
  return { raw, contractAdjusted: raw, contractReviews: 0, recovered, newlyMissed, newFalsePositives };
}

const clean = evidence.filter(({ error }) => error === "clean");
const noisy = evidence.filter(({ error }) => error !== "clean");
const kinds = [...new Set(noisy.map(({ error }) => error))];
const quality = Object.fromEntries(Object.keys(policies).map((policy) => {
  const byKind = Object.fromEntries(kinds.map((kind) =>
    [kind, summarize(noisy.filter(({ error }) => error === kind), policy)]));
  const macroAverage = Object.fromEntries(["precision", "recall", "f1"].map((field) =>
    [field, Object.values(byKind).reduce((sum, result) => sum + result.raw[field], 0) / kinds.length]));
  return [policy, { clean: summarize(clean, policy), micro: summarize(noisy, policy), macroAverage, byKind }];
}));
console.log(JSON.stringify({ fixture: digest(source), quality, evidence }, null, 2));
