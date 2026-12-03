import { readFileSync, writeFileSync } from "node:fs";

const file = (name) => new URL(name, import.meta.url);
const observations = JSON.parse(readFileSync(file("observations.json"), "utf8"));
const median = (values) => values.toSorted((left, right) => left - right)[2];
const groups = [
  ["complex-references", "exact"],
  ["four-long-lines", "baseline"],
];
const peak = (name, build) =>
  median(observations[name].samples[build].map(({ rss }) => rss / 1024 ** 2));

for (const [lang, title, labels, builds] of [
  [
    "ko", "Markdown 검색 최대 RSS (MiB)",
    ["복합 Markdown · 전체 46,001개 일치", "8.2 MB 단일 행 4개 · 동시 검색"],
    [["완전 파서", "후보"], ["main · 원문 일치", "후보 · 원문 및 표현 일치"]],
  ],
  [
    "en", "Markdown search peak RSS (MiB)",
    ["Mixed Markdown · all 46,001 matches", "Four concurrent 8.2 MB single-line files"],
    [["Full parser", "Candidate"], ["Main · physical matches", "Candidate · physical and formatted matches"]],
  ],
]) {
  const bars = groups.map(([name, baseline], group) => {
    const top = 57 + group * 105;
    const rows = [baseline, "candidate"].map((build, index) => {
      const value = peak(name, build);
      const y = top + 12 + index * 30;
      const width = value * 0.64;
      const fill = index === 0 ? "#66778e" : "#1b716e";
      return `<text x="16" y="${y + 15}">${builds[group][index]}</text>
      <rect x="306" y="${y}" width="${width.toFixed(2)}" height="20" rx="3" fill="${fill}"/>
      <text x="${(316 + width).toFixed(2)}" y="${y + 15}">${value.toFixed(1)}</text>`;
    }).join("\n");
    return `<text x="16" y="${top}" font-weight="600">${labels[group]}</text>\n${rows}`;
  }).join("\n");
  writeFileSync(file(`peak-rss-${lang}.svg`), `<svg xmlns="http://www.w3.org/2000/svg" width="744" height="254" viewBox="0 0 744 254" role="img">
  <title>${title}</title>
  <rect width="744" height="254" rx="10" fill="#f5f7fb"/>
  <g font-family="system-ui, sans-serif" fill="#162639" font-size="14">
    <text x="16" y="29" font-size="19" font-weight="700">${title}</text>
    ${bars}
  </g>
</svg>
`);
}
