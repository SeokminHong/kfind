import { readFileSync } from 'node:fs';

const cases = [
  ['256 MiB 여러 줄 Literal count', 'literal', undefined],
  ['4 MiB 밀집 Auto 상세 JSON', 'detail', 'auto'],
  ['4 MiB 밀집 Text 상세 JSON', 'detail', 'text'],
];
const read = file => readFileSync(new URL(`./${file}.jsonl`, import.meta.url), 'utf8')
  .trimEnd().split('\n').map(JSON.parse);
const sources = { literal: read('literal'), detail: read('detail') };
const width = 780;
const height = 340;
const origin = 274;
const scale = 1.55;
const rows = cases.flatMap(([label, file, scope], index) => {
  const samples = sources[file].filter(row => row.round > 0 && row.workload.scope === scope);
  const top = 82 + index * 74;
  return [
    `<text x="18" y="${top + 18}">${label}</text>`,
    ...['baseline', 'candidate'].map((build, row) => {
      const values = samples.filter(sample => sample.build === build).map(sample => sample.rss).sort((a, b) => a - b);
      const value = values[Math.floor(values.length / 2)] / 1024 ** 2;
      const y = top + row * 25;
      const length = value * scale;
      return `<rect x="${origin}" y="${y}" width="${length.toFixed(2)}" height="18" rx="2" fill="${row ? '#097d76' : '#576b8a'}"/><text x="${(origin + length + 6).toFixed(2)}" y="${y + 14}">${value.toFixed(2)}</text>`;
    }),
  ];
});
console.log(`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img" aria-labelledby="title">
<title id="title">검색 워크로드의 최대 RSS 중앙값</title>
<rect width="${width}" height="${height}" fill="#fff"/>
<g font-family="system-ui, sans-serif" font-size="14" fill="#182232">
<text x="18" y="29" font-size="19" font-weight="700">검색 워크로드의 최대 RSS 중앙값</text>
<rect x="18" y="45" width="13" height="13" fill="#576b8a"/><text x="38" y="57">감사 기준</text>
<rect x="120" y="45" width="13" height="13" fill="#097d76"/><text x="140" y="57">후보</text>
<path d="M${origin} 75 V303 H${origin + 300 * scale}" stroke="#afbbcb" fill="none"/>
${rows.join('\n')}
${[0, 100, 200, 300].map(n => `<text x="${origin + n * scale}" y="325" text-anchor="middle">${n}${n === 300 ? ' MiB' : ''}</text>`).join('\n')}
</g>
</svg>`);
