import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { resolve } from "node:path";
import { setTimeout } from "node:timers/promises";

const [baseline, candidate, resources] = process.argv.slice(2).map((entry) => resolve(entry));
assert(baseline && candidate && resources, "usage: node cancel-stream-input.mjs BASELINE CANDIDATE RESOURCES");
const tailChunk = Buffer.from(("x".repeat(255) + "\n").repeat(256));
const prefix = Buffer.from("길을 걸어 갔다.\n");
const tailChunks = 256 * 1024 ** 2 / tailChunk.length;
const hash = createHash("sha256").update(prefix);
for (let index = 0; index < tailChunks; index++) hash.update(tailChunk);

async function run(binary, scope) {
  const start = performance.now();
  const child = spawn(binary, ["--data-dir", resources, ...scope, "--", "v:걷다", "-"]);
  const stderr = [];
  child.stdin.on("error", () => {});
  child.stderr.on("data", (data) => stderr.push(data));
  child.stdout.destroy();
  const exited = once(child, "close");
  const write = (bytes) => new Promise((accept) => child.stdin.write(bytes, (error) => accept(!error)));
  let accepted = await write(Buffer.concat([prefix, tailChunk])) ? prefix.length + tailChunk.length : 0;

  // Give the first matching record time to reach the closed consumer. The
  // next chunk releases a decoder that was already waiting on a read.
  await setTimeout(100);
  for (let index = 1; index < tailChunks && accepted > 0; index++) {
    if (!(await write(tailChunk))) break;
    accepted += tailChunk.length;
  }
  child.stdin.end();
  const [status, signal] = await exited;
  const ms = performance.now() - start;
  assert.equal(signal, null);
  assert.equal(status, 0, Buffer.concat(stderr).toString("utf8"));
  assert.equal(stderr.length, 0);
  return { accepted, status, ms };
}

const observations = [];
for (const [name, scope] of [["Raw", ["--raw"]], ["Auto", []]]) {
  const runs = { baseline: [], candidate: [] };
  const builds = [["baseline", baseline], ["candidate", candidate]];
  for (let round = 0; round <= 5; round++) {
    for (const [label, binary] of round % 2 ? builds.toReversed() : builds) {
      const observation = await run(binary, scope);
      if (round) runs[label].push(observation);
    }
  }
  observations.push({ name, runs });
}
console.log(JSON.stringify({
  sourceBytes: prefix.length + tailChunk.length * tailChunks,
  sourceSha256: hash.digest("hex"),
  observations,
}, null, 2));
