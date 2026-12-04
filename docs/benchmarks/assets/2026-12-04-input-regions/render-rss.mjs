import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";

const data = JSON.parse(readFileSync(new URL("./scaling.json", import.meta.url), "utf8"));
const median = (values) => values.toSorted((a, b) => a - b)[Math.floor(values.length / 2)];
const peaks = (key) => data
  .filter(({ shape, scope }) => shape === "long" && scope === "auto")
  .map(({ size, observations }) => {
    const byKey = observations[key];
    assert(byKey.every(({ status }) => status === 0));
    return { size, mib: median(byKey.map(({ rss }) => rss)) / 1024 ** 2 };
  });
const baseline = peaks("baseline");
const candidate = peaks("candidate");
assert.deepEqual(candidate.map(({ size }) => size), [1, 4, 16, 64, 256]);

const x = (index) => 102 + 129 * index;
const y = (mib) => 257 - 215 * mib / 500;
const axis = [0, 100, 200, 300, 400, 500].map((mib) =>
  `<path d="M77 ${y(mib)}H645" stroke="#dbe6ea"/><text x="67" y="${y(mib) + 4}" text-anchor="end">${mib}</text>`,
).join("");
const ticks = baseline.map(({ size }, i) =>
  `<text x="${x(i)}" y="276" text-anchor="middle">${size}</text>`,
).join("");
const series = (rows, stroke) => {
  const points = rows.map(({ mib }, i) => `${x(i)},${y(mib).toFixed(2)}`).join(" ");
  return `<polyline fill="none" stroke="${stroke}" stroke-width="3.5" points="${points}"/>`
    + rows.map(({ mib }, i) => `<circle cx="${x(i)}" cy="${y(mib)}" r="4" fill="${stroke}"/>`).join("");
};
for (const [locale, title, label, oldLabel, newLabel] of [
  ["ko", "Auto 단일 행 count 최대 RSS", "단일 행 크기 (MiB)", "기준 main", "지역 입력"],
  ["en", "Peak RSS for Auto count on a single line", "Single-line input size (MiB)", "Baseline main", "Regional input"],
]) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 680 320" role="img" aria-labelledby="title">
<title id="title">${title}</title>
<rect width="680" height="320" rx="12" fill="#f7fafc"/>
<g fill="#183846" font-family="system-ui,sans-serif" font-size="13">
<text x="32" y="25" font-size="17" font-weight="600">${title}</text>
<text x="15" y="44">MiB</text>
${axis}${ticks}
${series(baseline, "#287297")}${series(candidate, "#a24226")}
<circle cx="113" cy="66" r="4" fill="#287297"/><text x="124" y="71">${oldLabel}</text>
<circle cx="113" cy="86" r="4" fill="#a24226"/><text x="124" y="91">${newLabel}</text>
<text x="366" y="304" text-anchor="middle">${label}</text>
</g>
</svg>
`;
  writeFileSync(new URL(`./single-line-rss-${locale}.svg`, import.meta.url), svg);
}
