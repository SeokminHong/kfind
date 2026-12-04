import { readFileSync } from "node:fs";

const { observations } = JSON.parse(readFileSync(process.argv[2], "utf8"));
const median = (values) => values.toSorted((a, b) => a - b)[Math.floor(values.length / 2)];
const x = (index) => 125 + index * 145;
const y = (mib) => (245 - mib / 4).toFixed(2);
const levels = [0, 200, 400, 600, 800];
const series = (build, color) => {
  const points = observations.map(({ runs }, index) => [
    x(index),
    y(median(runs[build].map(({ rss }) => rss)) / 1024 ** 2),
  ]);
  return `  <g stroke="${color}" fill="${color}">
    <polyline points="${points.map(([cx, cy]) => `${cx},${cy}`).join(" ")}" stroke-width="3" fill="none"/>
${points.map(([cx, cy]) => `    <circle cx="${cx}" cy="${cy}" r="4"/>`).join("\n")}
  </g>`;
};

console.log(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 680 280">
  <rect width="680" height="280" rx="12" fill="#f7fafc"/>
  <g stroke="#dbe6ea" fill="none">
${levels.map((level) => `    <path d="M72 ${y(level)}H630"/>`).join("\n")}
  </g>
  <g fill="#183846" font-family="system-ui,sans-serif" font-size="14">
    <text x="35" y="29">MiB</text>
    <g text-anchor="end">
${levels.map((level) => `      <text x="61" y="${Number(y(level)) + 5}">${level}</text>`).join("\n")}
    </g>
    <g text-anchor="middle">
${observations.map(({ threads }, index) => `      <text x="${x(index)}" y="266">${threads}</text>`).join("\n")}
    </g>
  </g>
${series("baseline", "#287297")}
${series("candidate", "#a24226")}
</svg>`);
