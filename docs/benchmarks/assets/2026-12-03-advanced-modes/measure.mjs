import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { resolve } from "node:path";

const [baseline, candidate, resources] = process.argv.slice(2).map((path) => resolve(path));
const query = "adj:아니다";
const accented = "답이 아니다면 고친다. 그것은 아무것도아니다면 검토한다.";
const mixed = `${accented}\n${accented.normalize("NFD")}\n`;
const policyCases = [
  [["--exact", "--fuzzy"], ["아니다면", "아니다면".normalize("NFD")]],
  [["--exact", "--fuzzy", "--precise"], ["아니다면", "아니다면".normalize("NFD")]],
  [["--broad", "--fuzzy"], null],
];
function run(binary, text, flags, output, expression = query) {
  const start = performance.now();
  const process = spawnSync(binary, ["--data-dir", resources, "--raw", ...flags, output, "--",
    expression, "-"], { input: text, encoding: "utf8" });
  return { process, elapsed: performance.now() - start };
}
function surfaces(result) {
  assert.equal(result.status, 0, result.stderr);
  return result.stdout.trim().split("\n").flatMap((line) => JSON.parse(line).spans.map(({ surface }) => surface));
}
for (const [flags, expected] of policyCases) {
  const before = run(baseline, mixed, flags, "--json").process;
  assert.equal(before.status, 2);
  const after = run(candidate, mixed, flags, "--json").process;
  if (expected) assert.deepEqual(surfaces(after), expected);
  else assert.equal(after.status, 2);
}
const standard = "길을 걸었다. 한발짝걸었다. 함께 걸었다.\n";
for (const [boundary, expected] of [
  ["--exact", ["걸었다", "걸었다"]],
  ["--broad", ["걸었다", "걸었다", "걸었다"]],
]) {
  const flags = [boundary, "--precise"];
  const before = run(baseline, standard, flags, "--json", "v:걷다").process;
  assert.equal(before.status, 2);
  assert.deepEqual(surfaces(run(candidate, standard, flags, "--json", "v:걷다").process), expected);
}

const samples = {};
for (const [name, flags, source, expression] of [
  ["smart-exact-form", [], standard.repeat(1000), "v:걷다"],
  ["smart-fuzzy", ["--fuzzy"], mixed.repeat(200), query],
  ["smart-precise", ["--precise"], standard.repeat(1000), "v:걷다"],
  ["smart-combined", ["--fuzzy", "--precise"], mixed.repeat(200), query],
]) {
  assert.deepEqual(run(baseline, source, flags, "--json", expression).process.stdout,
    run(candidate, source, flags, "--json", expression).process.stdout);
  const times = [[], []];
  for (let step = 0; step <= 5; step += 1) {
    for (const index of step % 2 ? [1, 0] : [0, 1]) {
      const result = run([baseline, candidate][index], source, flags, "--count", expression);
      assert.equal(result.process.status, 0, result.process.stderr);
      if (step > 0) times[index].push(result.elapsed);
    }
  }
  samples[name] = { bytes: Buffer.byteLength(source), sha256: createHash("sha256").update(source).digest("hex"), times };
}
console.log(JSON.stringify(samples, null, 2));
