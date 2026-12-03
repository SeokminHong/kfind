import { createReadStream } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { createGunzip } from 'node:zlib';

const [source, output] = process.argv.slice(2);
const report = JSON.parse(await readFile(join(source, 'report.json'), 'utf8'));
const { quality, repeat, scale } = report.cohorts;
const native = 'native-inflection-any';
const scalingAdapters = ['literal-scan', native];
const repeatedAdapters = [native, 'kiwi-scan', 'kiwi-sqlite'];
const qualityAdapters = ['native-inflection-smart', native, 'kiwi-scan'];

function rowsFor(cohort, adapter, match) {
  const rows = cohort.rows.filter(
    (row) => row.version && row.adapter === adapter && match(row.dataset),
  );
  if (rows.length === 0) {
    throw new Error(`Missing chart cohort for ${adapter}`);
  }
  return rows;
}

const splitMixed = (dataset) =>
  dataset.layout === 'split' && dataset.pattern === 'mixed';
const milliseconds = (ns) => ns / 1e6;
const sizeScaling = scalingAdapters.map((adapter) => ({
  adapter,
  points: rowsFor(scale, adapter, splitMixed)
    .map((row) => [
      row.dataset.bytes / 2 ** 20,
      milliseconds(row.query_median_ns.median),
    ])
    .sort(([left], [right]) => left - right),
}));

const repeated = repeatedAdapters.map((adapter) => {
  const [row] = rowsFor(repeat, adapter, splitMixed);
  return {
    adapter,
    points: Object.entries(row.prefix_ns).map(([count, stats]) => [
      Number(count),
      milliseconds(stats.median),
    ]),
  };
});

const precisionRecall = qualityAdapters.map((adapter) => {
  const [row] = rowsFor(
    quality,
    adapter,
    (dataset) => dataset.name === 'canonical',
  );
  const { raw, contract_adjusted: adjusted } = row.quality;
  const panels = [raw, adjusted];
  return {
    adapter,
    points: panels.map(({ recall, precision }) => [
      recall * 100,
      precision * 100,
    ]),
    metrics: panels.map(({ tp, fp, tn, fn, f1 }) => ({
      counts: [tp, fp, tn, fn],
      f1: f1 * 100,
    })),
  };
});

// The empirical CDF uses timed queries from successful measured processes.
// One decisive point per observed latency keeps the step function lossless.
const observations = createInterface({
  input: createReadStream(join(source, 'observations.jsonl.gz')).pipe(
    createGunzip(),
  ),
  crlfDelay: Infinity,
});
const frequencies = new Map();
let sampleCount = 0;
let processes = 0;
for await (const line of observations) {
  const observation = JSON.parse(line);
  if (
    observation.cohort !== 'repeat' ||
    observation.adapter.name !== native ||
    !splitMixed(observation.dataset) ||
    observation.iteration === 0 ||
    observation.status !== 'ok'
  ) {
    continue;
  }
  processes += 1;
  for (const sample of observation.samples) {
    if (sample.total_ns > 0) {
      frequencies.set(
        sample.total_ns,
        (frequencies.get(sample.total_ns) ?? 0) + 1,
      );
      sampleCount += 1;
    }
  }
}
if (sampleCount === 0) {
  throw new Error('Missing timed queries for the latency distribution');
}
const sorted = [...frequencies].sort(([left], [right]) => left - right);
let cumulativeCount = 0;
const distribution = sorted.flatMap(([ns, count]) => {
  const before = (100 * cumulativeCount) / sampleCount;
  cumulativeCount += count;
  return [
    [ns / 1e3, before],
    [ns / 1e3, (100 * cumulativeCount) / sampleCount],
  ];
});
const [repeatRow] = rowsFor(repeat, native, splitMixed);

await writeFile(
  output,
  `${JSON.stringify({
    sizeScaling,
    repeated,
    precisionRecall,
    distribution,
    sampleCount,
    processes,
    repeatedBytes: repeatRow.dataset.bytes,
    repeatedDocuments: repeatRow.dataset.documents,
  })}\n`,
);
