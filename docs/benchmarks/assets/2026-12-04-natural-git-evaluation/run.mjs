import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const packages = process.argv.slice(2);
assert(packages.length > 0, "usage: node run.mjs PACKAGE_DIR [PACKAGE_DIR ...]");
const fixture = JSON.parse(await readFile(new URL("./cases.json", import.meta.url), "utf8"));
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const policies = [
  ["smart", {}],
  ["fuzzy", { fuzzy: true }],
  ["fuzzy-precise", { fuzzy: true, precise: true }],
];
const sources = new Map();
for (const entry of fixture.cases) {
  for (const phase of ["before", "after"]) {
    const spec = entry[phase];
    const response = await fetch(`https://raw.githubusercontent.com/${entry.repository}/${spec.revision}/${entry.path}`);
    assert(response.ok, `${entry.id}-${phase}: HTTP ${response.status}`);
    const bytes = Buffer.from(await response.arrayBuffer());
    assert.equal(digest(bytes), spec.sha256, `${entry.id}-${phase}`);
    const source = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    sources.set(`${entry.id}-${phase}`, source);
  }
}
const jobs = fixture.cases.flatMap((item) => ["before", "after"].map((phase) => ({
  id: `${item.id}-${phase}`, item, phase, query: item.query, gold: item.expected,
})));
for (const { source, query } of fixture.negatives) {
  const item = fixture.cases.find(({ id }) => id === source);
  for (const phase of ["before", "after"]) {
    jobs.push({ id: `${source}-${phase}-negative`, item, phase, query, gold: [] });
  }
}

const spanKey = (span) => span.join(":");
const overlaps = ([a, b], [c, d]) => a < d && c < b;
const ratio = (n, d) => d > 0 ? n / d : null;
const confusion = (tp, fp, tn, fn) => ({
  tp, fp, tn, fn,
  precision: ratio(tp, tp + fp),
  recall: ratio(tp, tp + fn),
  f1: ratio(2 * tp, 2 * tp + fp + fn),
});
const sum = (rows, project) => rows.reduce((count, row) => count + project(row), 0);
function quality(rows) {
  const spans = confusion(sum(rows, (row) => row.tp.length), sum(rows, (row) => row.fp.length),
    sum(rows, (row) => Number(row.gold.length === 0 && row.predicted.length === 0)),
    sum(rows, (row) => row.fn.length));
  const documents = confusion(
    sum(rows, (row) => Number(row.gold.length > 0 && row.predicted.length > 0)),
    sum(rows, (row) => Number(row.gold.length === 0 && row.predicted.length > 0)),
    sum(rows, (row) => Number(row.gold.length === 0 && row.predicted.length === 0)),
    sum(rows, (row) => Number(row.gold.length > 0 && row.predicted.length === 0)),
  );
  const metrics = { documents, spans };
  return {
    raw: metrics, contractAdjusted: metrics, reviewed: 0,
    verificationComplete: ratio(sum(rows, (row) => Number(row.verification === "complete")), rows.length),
  };
}

const engines = [];
for (const directory of packages) {
  const { createKfind } = await import(pathToFileURL(resolve(directory, "node.js")));
  const engine = await createKfind();
  const rows = {};
  const results = {};
  try {
    for (const [name, policy] of policies) {
      rows[name] = [];
      for (const { id, item, phase, query, gold } of jobs) {
        const source = sources.get(`${item.id}-${phase}`);
        const extension = item.path.split(".").at(-1);
        const result = await engine.search(source, query, { ...policy, scope: item.scope, extension });
        const bytes = (offset) => Buffer.byteLength(source.slice(0, offset));
        const predicted = result.matches.map(({ start, end }) => [bytes(start), bytes(end)]);
        const expected = new Set(gold.map(spanKey));
        const received = new Set(predicted.map(spanKey));
        assert.equal(received.size, predicted.length, `${id} duplicated range`);
        rows[name].push({
          id, case: item.id, phase, query, gold, predicted,
          errorKind: gold.length ? item.errorKind : null,
          target: gold.length ? item.target : null,
          verification: result.progress.verification,
          tp: predicted.filter((range) => expected.has(spanKey(range))),
          fp: predicted.filter((range) => !expected.has(spanKey(range))),
          fn: gold.filter((range) => !received.has(spanKey(range))),
        });
      }
      results[name] = Object.fromEntries(["before", "after"].map((phase) => [
        phase, quality(rows[name].filter((row) => row.phase === phase)),
      ]));
    }
    const baseline = new Map(rows.smart.map((row) => [row.id, row]));
    const recovery = {};
    for (const name of ["fuzzy", "fuzzy-precise"]) {
      const noisy = rows[name].filter((row) => row.phase === "before");
      const targets = noisy.filter((row) => row.target);
      const categories = Object.fromEntries([...new Set(targets.map((row) => row.errorKind))]
        .map((kind) => {
          const cases = targets.filter((row) => row.errorKind === kind);
          return [kind, { total: cases.length, exact: sum(cases, (row) =>
            Number(row.tp.some((span) => spanKey(span) === spanKey(row.target)))) }];
        }));
      let recoveredFn = 0;
      let newFn = 0;
      let newFp = 0;
      let newExact = 0;
      let partialToExact = 0;
      for (const row of noisy) {
        const prior = baseline.get(row.id);
        const priorFn = new Set(prior.fn.map(spanKey));
        const priorFp = new Set(prior.fp.map(spanKey));
        const gained = row.tp.filter((span) => priorFn.has(spanKey(span)));
        recoveredFn += gained.length;
        newExact += gained.length;
        newFn += row.fn.filter((span) => !priorFn.has(spanKey(span))).length;
        newFp += row.fp.filter((span) => !priorFp.has(spanKey(span))).length;
        partialToExact += gained.filter((span) => prior.fp.some((other) => overlaps(span, other))).length;
      }
      const groups = Object.values(categories);
      recovery[name] = {
        categories, recoveredFn, newFn, newFp, partialToExact,
        newReturnPrecision: ratio(newExact, newExact + newFp),
        baselineFnRecovery: ratio(recoveredFn, sum(noisy, (row) => baseline.get(row.id).fn.length)),
        targetMicroRecall: ratio(sum(groups, (group) => group.exact), targets.length),
        targetMacroRecall: ratio(sum(groups, (group) => group.exact / group.total), groups.length),
      };
    }
    engines.push({ results, recovery, rows });
  } finally {
    engine.free();
  }
}
console.log(JSON.stringify({ engines }, null, 2));
