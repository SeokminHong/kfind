import { createHash } from "node:crypto";
import { once } from "node:events";
import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";

const [root, countText, size] = process.argv.slice(2);
const count = Number(countText);
if (!root || !Number.isSafeInteger(count) || count < 1 || !["short", "medium", "long"].includes(size)) {
  throw new Error("usage: node corpus.mjs KOREAN_DOCS ROWS short|medium|long");
}
async function files(path) {
  const paths = [];
  for (const entry of await readdir(path, { withFileTypes: true })) {
    const name = join(path, entry.name);
    if (entry.isDirectory()) paths.push(...await files(name));
    else if (entry.isFile() && entry.name.endsWith(".md")) paths.push(name);
  }
  return paths.sort();
}
const sources = await files(root);
const pool = [];
for (const path of sources) {
  const text = await readFile(path, "utf8");
  const parts = size === "short" ? text.split("\n")
    : size === "medium" ? text.split(/\n\s*\n/) : [text];
  const valid = parts.filter(part => /[가-힣]/.test(part) && part.length >= 30);
  pool.push(...valid);
}
if (pool.length === 0) throw new Error("no Korean content");
const digest = createHash("sha256");
let bytes = 0;
for (let row = 0; row < count; row++) {
  const first = pool[(row * 1297) % pool.length];
  const second = pool[(row * 719 + Math.floor(row / pool.length)) % pool.length];
  let body = size === "medium" && row % 4 !== 0 ? first + "\n\n" + second : first;
  if (row % 8 === 5) body = body.normalize("NFD");
  if (row % 997 === 0) body += "\n\nkfind-rare-probe";
  bytes += Buffer.byteLength(body);
  const line = JSON.stringify(body) + "\n";
  digest.update(line);
  if (!process.stdout.write(line)) await once(process.stdout, "drain");
}
console.error(JSON.stringify({ count, bytes, size, documents: sources.length, samples: pool.length, sha256: digest.digest("hex") }));
