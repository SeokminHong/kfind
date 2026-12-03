import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const [fixturePath, corpusPath, filesPath, platformPath] = process.argv.slice(2);
assert(fixturePath && corpusPath && filesPath && platformPath,
  "usage: node summarize.mjs FIXTURES CORPUS FILES PLATFORMS");
const read = (path) => JSON.parse(readFileSync(path, "utf8"));
const fixtures = read(fixturePath);
const corpus = read(corpusPath);
const files = read(filesPath);
const platform = read(platformPath);
assert.equal(fixtures.environment.revision, corpus.environment.revision);
for (const row of [...fixtures.rows, ...corpus.rows]) {
  assert(!row.inconsistent_results && row.observations_failed === 0, `${row.adapter} ${row.dataset.name}`);
}

const decimal = (value, divisor = 1) => value === null || value === undefined ? "—" : (value / divisor).toFixed(3);
const stats = (items) => {
  const sorted = items.slice().sort((left, right) => left - right);
  return [sorted[Math.floor(sorted.length / 2)], sorted[0], sorted.at(-1)];
};
const range = (items, scale = 1) => {
  const [middle, min, max] = stats(items);
  return `${decimal(middle, scale)} [${decimal(min, scale)}, ${decimal(max, scale)}]`;
};
const spans = ({ tp, fp, tn, fn, precision, recall, f1 }) =>
  `${tp}/${fp}/${tn ?? "—"}/${fn} · ${[precision, recall, f1].map((value) => (100 * value).toFixed(2)).join("/")}`;
const names = new Set(["native-inflection-smart", "native-smart-untagged", "native-exploratory", "native-frame-fuzzy", "native-literal",
  "kiwi-scan", "garu-scan", "komoran-scan", "mecab-ko-scan", "lindera-scan"]);
for (const row of fixtures.rows.filter((entry) => names.has(entry.adapter))) {
  const q = row.quality;
  console.log([row.dataset.name, row.adapter, spans(q.raw), spans(q.contract_adjusted), q.reviewed_cases,
    q.annotated_positive_occurrences, q.exact_annotated_recall, q.exact_occurrence && spans(q.exact_occurrence)].join(" | "));
}
console.log("\nNative and external setup · ms, process ms, query p50 / p95 / p99 µs");
for (const row of fixtures.rows.filter((entry) => entry.dataset.name === "canonical" && names.has(entry.adapter))) {
  const stat = (field, scale = 1e6) => decimal(row[field]?.median, scale);
  const stage = (field) => decimal(row.stages_ns[field]?.median, 1e6);
  console.log([row.adapter, stage("resource_read"), stage("initialization"), stage("document_tokenize"),
    stage("document_span_projection"), stat("process_total_ns"), stat("first_query_ns"),
    ["query_median_ns", "query_p95_ns", "query_p99_ns"].map((field) => stat(field, 1e3)).join(" / "),
    stat("peak_rss_bytes", 1024 ** 2), stat("queries_per_second", 1)].join(" | "));
}
console.log("\nFiles · ms, MiB");
for (const [name, job] of Object.entries(files.jobs)) {
  console.log([name, job.counts, range(job.samples.map((sample) => sample.elapsed)),
    range(job.samples.map((sample) => sample.rss), 1024 ** 2), job.diagnostics.join(" · ")].join(" | "));
}
console.log("\nPlatforms · ms");
for (const [name, outcome] of Object.entries(platform.outcomes)) {
  const browser = platform.browser.outcomes[name];
  console.log([name, outcome.nativeAtomCount,
    [outcome.firstCompile, browser.firstCompile].map((value) => decimal(value)).join(" / "),
    [outcome.search, browser.search].map((value) => decimal(value)).join(" / "),
    outcome.repeated.map((value) => decimal(value)).join(" / "), browser.repeated.map((value) => decimal(value)).join(" / "),
  ].join(" | "));
}
