import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { init } from 'echarts';

const [directory] = process.argv.slice(2);
const chartDirectory = join(directory, 'charts');
const readJson = async (file) => JSON.parse(await readFile(file, 'utf8'));
const [
  labels,
  morphology,
  search,
  workflows,
  dubeolsik,
  naturalParticles,
  integration,
] = await Promise.all([
  readJson(
    new URL('../src/components/mdx/benchmark-labels.json', import.meta.url),
  ),
  readJson(join(directory, 'site-morphology.json')),
  readJson(join(directory, 'site-search-baseline.json')),
  readJson(join(directory, 'site-search-workflows.json')),
  readJson(join(directory, 'site-dubeolsik.json')),
  readJson(join(directory, 'site-natural-particle-survey.json')),
  readJson(join(directory, 'site-main-integration.json')),
]);
const themes = {
  light: {
    colors: ['#1f5fbf', '#18794e', '#303e53'],
    text: '#5f6b7a',
    line: '#c7cdd5',
  },
  dark: {
    colors: ['#91c3ff', '#84dfb0', '#edf2f7'],
    text: '#bec9d8',
    line: '#68788b',
  },
};
const modes = ['Raw', 'Contract-adjusted'];
const width = 344;

await mkdir(chartDirectory, { recursive: true });
const renders = [];

for (const [theme, palette] of Object.entries(themes)) {
  for (const locale of Object.keys(labels.axes)) {
    const save = (name, height, options) => {
      renders.push(
        render(
          join(chartDirectory, `${name}-${locale}-${theme}.svg`),
          height,
          palette,
          options,
        ),
      );
    };

    const publicComparators = [
      'native-inflection-smart',
      'native-exploratory',
      'native-frame',
      'kiwi-scan',
      'mecab-ko-scan',
      'komoran-scan',
      'garu-scan',
      'lindera-scan',
    ];
    const finalCanonical = publicComparators.map((adapter) =>
      integration.workloads.canonical.find((row) => row.adapter === adapter),
    );
    save(
      'integration-canonical',
      70 + finalCanonical.length * 28,
      bars(
        finalCanonical.map(({ adapter }) => labels.integration[adapter]),
        [
          {
            name: modes[0],
            data: finalCanonical.map(
              ({ raw }) => Math.round(raw.f1 * 10_000) / 100,
            ),
          },
          {
            name: modes[1],
            data: finalCanonical.map(
              ({ adjusted }) => Math.round(adjusted.f1 * 10_000) / 100,
            ),
          },
        ],
        '%',
        100,
      ),
    );

    for (const [key, comparison] of Object.entries(
      morphology.profile_comparisons,
    )) {
      const names = comparison.profiles.map(
        (profile) => labels.morphology[profile] ?? profile,
      );
      const raw = comparison.profiles.map(
        (profile) => comparison.quality[profile].overall.f1_percent,
      );
      const adjusted = comparison.profiles.map(
        (profile, index) =>
          comparison.quality[profile].contract_adjusted?.overall
            .contract_f1_percent ?? raw[index],
      );
      save(
        key,
        70 + names.length * 28,
        bars(
          names,
          [
            { name: modes[0], data: raw },
            { name: modes[1], data: adjusted },
          ],
          '%',
          100,
        ),
      );
    }
    save(
      'dubeolsik',
      126,
      bars(
        labels.dubeolsik[locale],
        [
          {
            name: modes[0],
            data: [dubeolsik.baseline.rawF1, dubeolsik.keyboard.rawF1],
          },
          {
            name: modes[1],
            data: [
              dubeolsik.baseline.adjustedF1,
              dubeolsik.keyboard.adjustedF1,
            ],
          },
        ],
        '%',
        100,
      ),
    );
    save(
      'natural-particle-survey',
      126,
      bars(
        labels.naturalParticleSurvey[locale],
        [
          {
            name: modes[0],
            data: [
              naturalParticles.baseline.rawF1,
              naturalParticles.candidate.rawF1,
            ],
          },
          {
            name: modes[1],
            data: [
              naturalParticles.baseline.adjustedF1,
              naturalParticles.candidate.adjustedF1,
            ],
          },
        ],
        '%',
        100,
      ),
    );
    const qualityNames = search.quality.map(
      (row) => labels.search[locale][row.id] ?? row.id,
    );
    save(
      'search-quality',
      70 + qualityNames.length * 28,
      bars(
        qualityNames,
        [
          {
            name: modes[0],
            data: search.quality.map((row) => row.raw.f1_percent),
          },
          {
            name: modes[1],
            data: search.quality.map((row) => row.contract_adjusted.f1_percent),
          },
        ],
        '%',
        100,
      ),
    );
    const durationNames = search.performance.methods.map(
      (row) => labels.search[locale][row.id] ?? row.id,
    );
    save(
      'search-duration',
      45 + durationNames.length * 24,
      bars(
        durationNames,
        [{ data: search.performance.methods.map((row) => row.median_ms) }],
        ' ms',
        undefined,
      ),
    );

    for (const key of ['sizeScaling', 'repeated']) {
      const series = workflows[key].map(({ adapter, points }, index) => ({
        type: 'line',
        name: labels.workflows[adapter],
        data: points,
        symbol: ['circle', 'rect', 'diamond'][index],
        symbolSize: 6,
        lineStyle: { type: ['solid', 'dashed', 'dotted'][index], width: 2 },
      }));
      save(
        key,
        246,
        cartesian(labels.axes[locale][key], ['log', 'log'], series, true),
      );
    }
    save(
      'distribution',
      216,
      cartesian(
        labels.axes[locale].distribution,
        ['log', 'value'],
        [
          {
            type: 'line',
            data: workflows.distribution,
            showSymbol: false,
            lineStyle: { width: 2 },
          },
        ],
        false,
      ),
    );

    const scatter = workflows.precisionRecall.flatMap(
      ({ adapter, points }, index) =>
        points.map((point, panel) => ({
          type: 'scatter',
          name: labels.workflows[adapter],
          data: [point],
          symbol: panel === 0 ? 'circle' : 'emptyCircle',
          symbolSize: panel === 0 ? 6 : 11,
          itemStyle: { color: palette.colors[index], opacity: 1 },
        })),
    );
    const options = cartesian(
      labels.axes[locale].precisionRecall,
      ['value', 'value'],
      scatter,
      true,
    );
    const minimumRecall = Math.min(...scatter.map(({ data }) => data[0][0]));
    const minimumPrecision = Math.min(...scatter.map(({ data }) => data[0][1]));
    Object.assign(options.xAxis, {
      min: Math.floor(minimumRecall / 5) * 5,
      max: 101,
    });
    Object.assign(options.yAxis, {
      min: Math.floor(minimumPrecision),
      max: 100.5,
    });
    // Leave a margin around points on the precision/recall boundaries.
    options.grid.top = 17;
    save('precisionRecall', 246, options);
  }
}

await Promise.all(renders);

function bars(names, series, suffix, maximum) {
  const paired = series.length > 1;
  return {
    grid: { left: 162, right: 26, top: 8, bottom: paired ? 54 : 31 },
    legend: { show: paired, bottom: 2, selectedMode: false },
    xAxis: {
      type: 'value',
      min: 0,
      max: maximum,
      splitNumber: 3,
      interval: maximum === 100 ? 25 : undefined,
      axisLabel: { formatter: `{value}${suffix}`, hideOverlap: true },
    },
    yAxis: {
      type: 'category',
      inverse: true,
      data: names,
      axisTick: { show: false },
      axisLabel: { interval: 0 },
    },
    series: series.map((row) => ({
      ...row,
      type: 'bar',
      barMaxWidth: paired ? 8 : 12,
    })),
  };
}

function plotAxis(name, type, gap) {
  return {
    type,
    name,
    nameLocation: 'middle',
    nameGap: gap,
    nameTextStyle: { fontSize: 13 },
    axisLabel: { hideOverlap: true },
    splitNumber: 4,
  };
}

function cartesian(axes, types, series, legend) {
  return {
    grid: { top: 16, left: 68, right: 26, bottom: legend ? 73 : 50 },
    legend: { show: legend, bottom: 4, selectedMode: false },
    xAxis: plotAxis(axes[0], types[0], 33),
    yAxis: plotAxis(axes[1], types[1], 38),
    series,
  };
}

async function render(file, height, palette, options) {
  const chart = init(null, null, { renderer: 'svg', ssr: true, width, height });
  for (const axis of [options.xAxis, options.yAxis]) {
    axis.axisLabel = { ...axis.axisLabel, color: palette.text, fontSize: 12 };
    axis.axisLine = { show: true, lineStyle: { color: palette.text } };
    axis.axisTick = { show: false };
    axis.splitLine = { lineStyle: { color: palette.line } };
  }
  chart.setOption({
    ...options,
    animation: false,
    color: palette.colors,
    textStyle: { color: palette.text, fontFamily: 'system-ui, sans-serif' },
    legend: {
      ...options.legend,
      textStyle: { color: palette.text, fontSize: 12 },
    },
  });
  const svg = chart.renderToSVGString();
  chart.dispose();
  await writeFile(file, `${svg}\n`);
}
