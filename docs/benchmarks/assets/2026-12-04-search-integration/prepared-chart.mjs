import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";

const [input, output, locale = "ko"] = process.argv.slice(2);
assert(input && output && (locale === "ko" || locale === "en"),
  "usage: node prepared-chart.mjs CANONICAL_REPORT OUTPUT_SVG [ko|en]");
const [title, baseline, candidate] = locale === "ko"
  ? ["Canonical 1,000 · 준비된 Native 검색 지연", "기준", "후보"]
  : ["Canonical 1,000 · Prepared native search latency", "Baseline", "Candidate"];
const { profiles } = JSON.parse(readFileSync(input, "utf8"));
const groups = [
  ["smart", "Smart"],
  ["advanced", "Fuzzy + Precise"],
];
const barStart = 170;
const barWidth = 430;
const colors = ["#55708d", "#087e74"];
const measurements = ["p95", "p99"];
const median = (values) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];
const blocks = groups.map(([key, label], panel) => {
  const versions = profiles[key];
  assert.equal(versions.length, 2);
  const rows = measurements.map((metric) =>
    versions.map((runs) => median(runs.slice(1).map(({ prepared }) => prepared[metric])) / 1000));
  assert(rows.flat().every(Number.isFinite));
  const max = Math.max(...rows.flat());
  const order = 10 ** Math.floor(Math.log10(max));
  const axisMax = Math.ceil(max / order) * order;
  const top = 80 + panel * 148;
  const axis = `<line x1="${barStart}" x2="${barStart + barWidth}" y1="${top + 101}" y2="${top + 101}" stroke="#64748b"/>
    <text x="${barStart}" y="${top + 119}">0</text>
    <text x="${barStart + barWidth}" y="${top + 119}" text-anchor="end">${axisMax} µs</text>`;
  const bars = rows.map((versions, row) => {
    const y = top + 30 + row * 34;
    const series = versions.map((value, version) => {
      const width = Math.round(value / axisMax * barWidth);
      const offset = y + version * 14;
      return `<rect x="${barStart}" y="${offset}" width="${width}" height="10" fill="${colors[version]}"/>
      <text x="${barStart + width + 5}" y="${offset + 9}">${value.toFixed(1)}</text>`;
    }).join("\n");
    return `<text x="30" y="${y + 13}">${measurements[row]}</text>\n${series}`;
  }).join("\n");
  return `<text x="24" y="${top + 16}" font-size="15" font-weight="700">${label}</text>
  ${bars}
  ${axis}`;
});
writeFileSync(output, `<svg xmlns="http://www.w3.org/2000/svg" width="720" height="378" viewBox="0 0 720 378" role="img" aria-labelledby="title">
  <title id="title">${title}</title>
  <rect width="720" height="378" rx="14" fill="#f7fafc"/>
  <g fill="#16263b" font-family="system-ui, sans-serif" font-size="12">
    <text x="24" y="35" font-size="19" font-weight="700">${title}</text>
    <rect x="25" y="51" width="12" height="10" fill="${colors[0]}"/><text x="42" y="60">${baseline}</text>
    <rect x="105" y="51" width="12" height="10" fill="${colors[1]}"/><text x="122" y="60">${candidate}</text>
    ${blocks.join("\n")}
  </g>
</svg>
`);
