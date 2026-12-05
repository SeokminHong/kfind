import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';

const args = process.argv.slice(2);
if (args.length > 1 || (args.length === 1 && args[0] !== '--check')) {
  throw new Error(
    'usage: node site/scripts/export-integration-benchmarks.mjs [--check]',
  );
}
const check = args.includes('--check');
const root = new URL('../../docs/benchmarks/', import.meta.url);
const asset = 'assets/2026-12-05-p2-m1/';
const source = (path) => new URL(path, root);
const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');
const [report, labels, natural100, natural1024] = await Promise.all([
  readFile(source(`${asset}integrated-quality/report.json`)),
  readFile(
    new URL('../src/components/mdx/benchmark-labels.json', import.meta.url),
  ),
  readFile(
    source(`${asset}integrated-regression/natural-100mib.jsonl`),
    'utf8',
  ),
  readFile(source(`${asset}integrated-regression/natural-1gib.jsonl`), 'utf8'),
]);
const rawReport = JSON.parse(report);
const names = JSON.parse(labels).integration;
const adapters = Object.keys(names);
const comparators = [
  'native-inflection-smart',
  'native-exploratory',
  'native-frame',
  ...adapters.filter(
    (name) => name.endsWith('-scan') && name !== 'literal-scan',
  ),
];

function ranked(workload) {
  const rows = rawReport.rows.filter((row) => row.dataset.name === workload);
  const indexed = new Map(rows.map((row) => [row.adapter, row]));
  if (indexed.size !== rows.length || indexed.size !== adapters.length) {
    throw new Error(`adapter labels do not match ${workload} report`);
  }
  return adapters.map((adapter) => {
    const row = indexed.get(adapter);
    if (!row?.quality || row.observations_failed || row.inconsistent_results) {
      throw new Error(`invalid ${workload} observation for ${adapter}`);
    }
    return row;
  });
}

const displayQuality = ({ tp, fp, tn, fn, precision, recall, f1 }) => ({
  tp,
  fp,
  tn,
  fn,
  precision,
  recall,
  f1,
});
const workloads = Object.fromEntries(
  ['canonical', 'query-matrix', 'robust'].map((name) => [
    name,
    ranked(name).map(({ adapter, quality }) => ({
      adapter,
      raw: displayQuality(quality.raw),
      adjusted: displayQuality(quality.contract_adjusted),
      reviewed: quality.reviewed_cases,
    })),
  ]),
);
const performance = ranked('canonical').map((row) => ({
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
  revision: rawReport.product_revision,
  sha256: sha256(report),
  sources: {
    labels: sha256(labels),
    natural100: sha256(natural100),
    natural1024: sha256(natural1024),
  },
  labels: names,
  comparators,
  workloads,
  performance,
};

const xml = (value) =>
  String(value)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
function graph(title, unit, series, rows, sourceHash) {
  const max = Math.max(...rows.flatMap(({ values }) => values));
  const width = 820;
  const left = 187;
  const height = 99 + rows.length * 49;
  const text = (x, y, label, size = 14) =>
    `<text x="${x}" y="${y}" font-size="${size}">${xml(label)}</text>`;
  const legend = series
    .map(({ name, color }, index) => {
      const x = left + index * 180;
      return `<rect x="${x}" y="47" width="12" height="12" fill="${color}"/>${text(x + 19, 58, name)}`;
    })
    .join('\n');
  const bars = rows
    .map(({ label, values }, index) => {
      const top = 75 + index * 49;
      const group = values.map((value, column) => {
        const w = Math.round((value / max) * (width - left - 90));
        const y = top + column * 18;
        return `<rect x="${left}" y="${y}" width="${w}" height="14" fill="${series[column].color}"/>${text(left + w + 7, y + 12, value.toFixed(unit === '%' ? 2 : 0), 12)}`;
      });
      return [text(15, top + 22, label), ...group].join('\n');
    })
    .join('\n');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" role="img"><title>${xml(title)}</title>\n<desc>Source SHA-256 ${sourceHash}. Values in ${xml(unit)}.</desc>\n<rect width="100%" height="100%" fill="#fff"/>\n<g font-family="system-ui, sans-serif" fill="#172842">\n${text(15, 31, `${title} (${unit})`, 19)}\n${legend}\n${bars}\n</g>\n</svg>\n`;
}

const canonical = workloads.canonical;
const canonicalChart = graph(
  'Canonical search F1',
  '%',
  [
    { name: 'Raw', color: '#3460a7' },
    { name: 'Contract-adjusted', color: '#24776d' },
  ],
  comparators.map((adapter) => {
    const row = canonical.find((entry) => entry.adapter === adapter);
    return {
      label: names[adapter],
      values: [row.raw.f1 * 100, row.adjusted.f1 * 100],
    };
  }),
  snapshot.sha256,
);

function throughput(observations, name, mib) {
  const rows = observations
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line));
  return ['literal', 'raw'].map((mode) => ({
    label: `${name} · ${mode === 'literal' ? 'Literal' : 'Smart'}`,
    values: ['baseline', 'candidate'].map((build) => {
      const selected = rows.filter(
        (row) => row.mode === mode && row.build === build && row.round > 0,
      );
      if (
        selected.length !== 5 ||
        selected.some((row) => row.exit !== 0 || row.mib !== mib)
      ) {
        throw new Error(
          `incomplete throughput measurements for ${name}/${mode}/${build}`,
        );
      }
      const values = selected.map(
        (row) => row.input.bytes / 2 ** 20 / (row.ms / 1000),
      );
      return values.sort((a, b) => a - b)[2];
    }),
  }));
}

const naturalChart = graph(
  'Korean Wikipedia Raw count throughput',
  'MiB/s',
  [
    { name: 'f9176857', color: '#687691' },
    { name: '8df91f27', color: '#24776d' },
  ],
  [
    ...throughput(natural100, '100 MiB', 100),
    ...throughput(natural1024, '1 GiB', 1024),
  ],
  `${snapshot.sources.natural100}, ${snapshot.sources.natural1024}`,
);

const outputs = [
  ['site-main-integration.json', `${JSON.stringify(snapshot, null, 2)}\n`],
  [`${asset}integrated-quality/canonical-f1.svg`, canonicalChart],
  [`${asset}integrated-regression/natural-scale.svg`, naturalChart],
];
await Promise.all(
  outputs.map(async ([path, bytes]) => {
    if (check) {
      if ((await readFile(source(path), 'utf8')) !== bytes) {
        throw new Error(
          `${path} differs from its sources; regenerate with ${import.meta.url}`,
        );
      }
    } else {
      await writeFile(source(path), bytes);
    }
  }),
);
