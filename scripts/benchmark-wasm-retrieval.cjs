const assert = require("node:assert/strict");
const { performance } = require("node:perf_hooks");
const { resolve } = require("node:path");

const [binding] = process.argv.slice(2);
if (!binding) throw new Error("usage: benchmark-wasm-retrieval.cjs WASM_BINDING");
const { Kfind } = require(resolve(binding));
const engine = new Kfind();
const query = "(n:사과 | n:배) v:먹다";
const options = { boundary: "any", normalization: "canonical" };
const prepared = engine.compile(query, options);
const body = "😀 사과를 먹었다.";

function benchmark(name, call) {
  for (let index = 0; index < 500; index++) call();
  const samples = [];
  for (let index = 0; index < 2000; index++) {
    const start = performance.now();
    call();
    samples.push((performance.now() - start) * 1000);
  }
  samples.sort((left, right) => left - right);
  console.log(
    JSON.stringify({ workload: name, p50Us: samples[999], p95Us: samples[1899] }),
  );
}

const matches = prepared.findAllWithDiagnostics(body).matches;
assert.deepEqual(matches.map(hit => hit.queryAtomIndices), [[0, 2]]);
benchmark("compile", () => engine.compile(query, options).free());
benchmark("verify", () => prepared.findAllWithDiagnostics(body));
if (typeof prepared.candidatePlan === "function") {
  const plan = prepared.candidatePlan();
  assert.equal(plan.version, 1);
  assert.ok(plan.nodes.length > 2);
  benchmark("candidatePlan", () => prepared.candidatePlan());
}
prepared.free();
engine.free();
