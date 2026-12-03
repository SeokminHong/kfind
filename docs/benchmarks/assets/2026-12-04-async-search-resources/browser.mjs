const report = document.querySelector("#report");
const phases = [];
const longTasks = [];
const recordTasks = (entries) => {
  longTasks.push(...entries.map(({ startTime, duration }) => ({ startTime, duration })));
};
const observer = new PerformanceObserver((list) => {
  recordTasks(list.getEntries());
});
observer.observe({ type: "longtask", buffered: true });

async function phase(name, operation) {
  const offset = performance.getEntriesByType("resource").length;
  const startTime = performance.now();
  const result = await operation();
  const duration = performance.now() - startTime;
  const requests = performance.getEntriesByType("resource").slice(offset)
    .filter(({ name }) => /\.(?:bin|tsv|kfc|kfpf|wasm)$/.test(name))
    .map(({ name, transferSize, encodedBodySize, decodedBodySize, responseEnd, startTime }) => ({
      name: new URL(name).pathname.split("/").pop(),
      transferSize, encodedBodySize, decodedBodySize, duration: responseEnd - startTime,
    }));
  phases.push({ name, startTime, duration, requests });
  return result;
}

try {
  const module = await phase("wasm-import", () => import("@kfind/kfind"));
  const engine = await phase("create", () => module.createKfind());
  try {
    const literal = await phase("literal", () => engine.search("🙂 안내소", "안내소", { mode: "literal" }));
    const exact = await phase("exact", () => engine.search("길을 걸었다.", "v:걷다", { mode: "exact" }));
    const text = "🙂 답이 아니다면 고친다.";
    const options = { fuzzy: true, precise: true };
    const matcher = await phase("first-advanced-compile", () => engine.compile("adj:아니다", options));
    try {
      const recovered = await phase("advanced-search", () => matcher.search(text));
      const repeated = await phase("second-advanced-compile", () => engine.compile("adj:아니다", options));
      repeated.free();
      if (literal.matches.length !== 1 || exact.matches.length !== 1 ||
          recovered.matches.length !== 1 || !recovered.matches[0].recovered) {
        throw new Error("unexpected search results");
      }
    } finally {
      matcher.free();
    }
  } finally {
    engine.free();
  }
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  recordTasks(observer.takeRecords());
  observer.disconnect();
  report.textContent = JSON.stringify({ phases, longTasks });
} catch (error) {
  report.textContent = JSON.stringify({ error: String(error) });
}
