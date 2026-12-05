import assert from "node:assert/strict";
import { readFile, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";

const require = createRequire(
  new URL("../../site/package.json", import.meta.url),
);
const echarts = require("echarts");
const [input, outputDirectory] = process.argv.slice(2);
assert(input && outputDirectory, "render.mjs INPUT_JSON OUTPUT_DIRECTORY");
const report = JSON.parse(await readFile(input, "utf8"));
const percentile = (values, quantile) => {
  const sorted = values.toSorted((a, b) => a - b);
  return sorted[Math.max(0, Math.ceil(sorted.length * quantile) - 1)];
};
const stats = (values) => ({
  min: Math.min(...values),
  median: percentile(values, 0.5),
  p95: percentile(values, 0.95),
  p99: percentile(values, 0.99),
  max: Math.max(...values),
});
const rows = report.rows.map((row) => ({
  mib: row.mib,
  codec: row.codec,
  encoding: row.encoding,
  workload: row.workload,
  status: row.status,
  builds: Object.fromEntries(
    Object.entries(row.observations).map(([build, samples]) => {
      if (samples.length === 0) return [build, null];
      assert.equal(samples.length, report.runs);
      const wall = stats(samples.map((sample) => sample.wall_ms));
      const firstOutput = samples
        .map((sample) => sample.first_output_ms)
        .filter((value) => value !== null);
      return [
        build,
        {
          wall_ms: wall,
          first_output_ms: firstOutput.length ? stats(firstOutput) : null,
          peak_rss_mib: stats(
            samples.map((sample) => sample.peak_rss_bytes / 1024 ** 2),
          ),
          decoded_mib_per_second:
            row.status[build] === "complete"
              ? row.decoded_utf8_bytes / 1024 ** 2 / (wall.median / 1000)
              : null,
        },
      ];
    }),
  ),
}));
const summary = {
  input,
  percentile_method: "nearest-rank",
  samples: report.runs,
  rows,
};
await writeFile(
  join(outputDirectory, "summary.json"),
  JSON.stringify(summary, null, 2) + "\n",
);
const table = [
  "| MiB | 원문 인코딩 / 지정 | 검색 | 기준 ms | 후보 ms | 증감 | 후보 MiB/s | 후보 RSS MiB |",
  "| ---: | --- | --- | ---: | ---: | ---: | ---: | ---: |",
  ...rows.map((row) => {
    const baseline = row.builds.baseline;
    const candidate = row.builds.candidate;
    const complete =
      row.status.baseline === "complete" && row.status.candidate === "complete";
    const delta = complete
      ? (
          (candidate.wall_ms.median / baseline.wall_ms.median - 1) *
          100
        ).toFixed(2) + "%"
      : "—";
    const time = (build) =>
      row.status[build] === "complete"
        ? row.builds[build].wall_ms.median.toFixed(2)
        : row.status[build];
    return `| ${row.mib} | ${row.codec} / ${row.encoding} | ${row.workload} | ${time("baseline")} | ${time("candidate")} | ${delta} | ${candidate?.decoded_mib_per_second?.toFixed(2) ?? "—"} | ${candidate?.peak_rss_mib.median.toFixed(2) ?? "—"} |`;
  }),
];
await writeFile(join(outputDirectory, "table.md"), table.join("\n") + "\n");
for (const [workload, title] of [
  ["literal-missing", "256 MiB Literal 미적중"],
  ["smart-auto-count", "256 MiB Smart Auto count"],
  ["smart-raw-count", "256 MiB 품사 Smart Raw count"],
]) {
  const selected = rows.filter(
    (row) => row.mib === 256 && row.workload === workload,
  );
  assert.equal(selected.length, 5);
  const chart = echarts.init(null, null, {
    renderer: "svg",
    ssr: true,
    width: 850,
    height: 420,
  });
  chart.setOption({
    animation: false,
    title: {
      text: title,
      subtext: "Windows · 예열 1회 / 새 프로세스 5회 중앙값 · 작은 값이 빠름",
      left: 18,
    },
    color: ["#64748b", "#087f8c"],
    legend: { data: ["기준", "후보"], top: 65 },
    grid: { left: 180, right: 90, top: 110, bottom: 55 },
    xAxis: { type: "value", name: "ms", nameLocation: "end" },
    yAxis: {
      type: "category",
      inverse: true,
      data: selected.map((row) => `${row.codec} / ${row.encoding}`),
    },
    series: ["baseline", "candidate"].map((build, index) => ({
      name: index === 0 ? "기준" : "후보",
      type: "bar",
      data: selected.map((row) =>
        row.status[build] === "complete"
          ? row.builds[build].wall_ms.median
          : null,
      ),
      label: {
        show: true,
        position: "right",
        formatter: (value) => Number(value.value).toFixed(2),
      },
    })),
    graphic: [
      {
        type: "text",
        left: 18,
        bottom: 10,
        style: {
          text: "빈 기준 막대: input-error 또는 미지원. 실패 시간은 처리량 비교에서 제외.",
          fill: "#475569",
          fontSize: 12,
        },
      },
    ],
  });
  if (!selected.some((row) => Object.values(row.status).includes("complete"))) {
    chart.clear();
    chart.setOption({
      title: { text: title, left: 18 },
      graphic: [
        {
          type: "text",
          left: "center",
          top: "middle",
          style: {
            text: "완료한 실행 없음\n입력 오류와 미지원 조건은 시간·처리량 비교에서 제외합니다.",
            textAlign: "center",
            lineHeight: 28,
            fontSize: 17,
            fill: "#475569",
          },
        },
      ],
    });
  }
  const svg = chart.renderToSVGString();
  await writeFile(join(outputDirectory, `${workload}.svg`), svg);
  chart.dispose();
}
console.log(
  `생성 완료: ${rows.length}행, 통계·표와 SVG 3개 (${dirname(input)})`,
);
