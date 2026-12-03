import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";

const [reportPath, corpusPath, output] = process.argv.slice(2);
assert(reportPath && corpusPath && output, "usage: node site-snapshot.mjs FIXTURE_REPORT CORPUS_REPORT SITE_JSON");
const source = readFileSync(reportPath);
const report = JSON.parse(source);
const corpus = JSON.parse(readFileSync(corpusPath));
assert(report.environment.revision?.match(/^[a-f0-9]{40}$/));
assert.equal(corpus.environment.revision, report.environment.revision);
const workloads = {};
const toSummary = ({ tp, fp, tn, fn, precision, recall, f1 }) => ({ tp, fp, tn, fn, precision, recall, f1 });
for (const name of ["canonical", "query-matrix", "robust"]) {
  const rows = report.rows.filter((row) => row.dataset.name === name);
  assert(rows.length > 0, name);
  workloads[name] = rows.map((row) => {
    assert.equal(row.observations_failed, 0, `${name} ${row.adapter}`);
    assert(row.quality && !row.inconsistent_results, `${name} ${row.adapter}`);
    const { raw, contract_adjusted: adjusted, reviewed_cases: reviewed } = row.quality;
    return { adapter: row.adapter, raw: toSummary(raw), adjusted: toSummary(adjusted), reviewed };
  });
}
const performance = report.rows.filter((row) => row.dataset.name === "canonical").map((row) => ({
  adapter: row.adapter,
  process: row.process_total_ns?.median ?? null,
  init: row.stages_ns?.initialization?.median ?? null,
  first: row.first_query_ns?.median ?? null,
  p50: row.query_median_ns?.median ?? null,
  p95: row.query_p95_ns?.median ?? null,
  p99: row.query_p99_ns?.median ?? null,
  rss: row.peak_rss_bytes?.median ?? null,
}));
const snapshot = {
  revision: report.environment.revision,
  sha256: createHash("sha256").update(source).digest("hex"),
  workloads,
  performance,
};
writeFileSync(output, `${JSON.stringify(snapshot, null, 2)}\n`);
