import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { once } from "node:events";

const [binary, resourceDirectory, reportPath] = process.argv.slice(2).map((path) => resolve(path));
assert(binary && resourceDirectory && reportPath, "usage: node profile-native.mjs BINARY RESOURCE_DIR SAMPLE_OUTPUT");
const directory = mkdtempSync(join(tmpdir(), "kfind-native-profile-"));
const input = "🙂 사용자의 입력을 검증**했다**. 답이 아니**다면** 문서를 고친다.\n".repeat(340_000);
const path = join(directory, "profile.md");
writeFileSync(path, input);
const args = ["--text", "--fuzzy", "--precise", "--json", "--data-dir", resourceDirectory,
  "--", "(n:사용자 v:검증하다) | (adj:아니다 v:고치다)", path];
try {
  const process = spawn(binary, args, { stdio: ["ignore", "ignore", "inherit"] });
  const exit = once(process, "exit");
  const sample = spawn("/usr/bin/sample", [String(process.pid), "3", "1", "-file", reportPath], { stdio: "inherit" });
  const [sampleCode] = await once(sample, "exit");
  const [processCode] = await exit;
  assert.equal(processCode, 0);
  assert.equal(sampleCode, 0);
  console.log(JSON.stringify({ bytes: Buffer.byteLength(input), sha256: createHash("sha256").update(input).digest("hex"), seconds: 3, intervalMs: 1 }));
} finally {
  rmSync(directory, { recursive: true, force: true });
}
