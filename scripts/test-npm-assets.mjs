import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { readFile, stat } from "node:fs/promises";
import { createServer } from "node:http";

import { createKfind } from "@kfind/kfind";

import {
  componentResourceFileUrl,
  enrichedPredicatesFileUrl,
  fullPosFileUrl,
} from "@kfind/kfind/assets";

const componentResourcePath = "/morphology-component-compact.kfc";
const enrichedSourcePath = process.argv[2];
const componentChecksumPath = process.argv[3];
const fullPosChecksumPath = process.argv[4];
assert(
  enrichedSourcePath && componentChecksumPath && fullPosChecksumPath,
  "usage: test-npm-assets.mjs ENRICHED_SOURCE COMPONENT_CHECKSUM FULL_POS_CHECKSUM",
);

assert.equal(componentResourceFileUrl.protocol, "file:");
assert.equal(enrichedPredicatesFileUrl.protocol, "file:");
assert.equal(fullPosFileUrl.protocol, "file:");

const engine = await createKfind();
try {
  const source = "🙂 사용자의 입력을 검증했다.";
  const query = "n:사용자 v:검증하다";
  const matcher = engine.compile(query);
  try {
    const result = engine.search(source, query, { limit: 1 });
    assert.deepEqual(result, matcher.search(source, { limit: 1 }));
    assert.equal(source.slice(result.matches[0].start, result.matches[0].end), "사용자의 입력을 검증했다");
    assert.equal(result.limitReached, false);

    const comment = "// 🙂 **사용자**의 입력을\n// 검증**했다**.";
    const comments = matcher.search(comment, { scope: "comments", extension: "ts" });
    assert.equal(comments.matches.length, 1);
    assert.equal(comments.matches[0].atoms[1].tokenFragments.length, 2);
  } finally {
    matcher.free();
  }
  assert.throws(() => engine.compile("검증", { mode: "literal", derived: true }), /literal search/);
  assert.throws(() => engine.compile("검증", { scope: "comments" }), /scope/);
  assert.throws(() => engine.search(source, query, { unknown: true }), /unknown/);
  const nfd = "걸었다".normalize("NFD");
  assert.equal(engine.search(nfd, "v:걷다", { mode: "exact" }).matches[0].end, nfd.length);
  const recoverySource = "/// 답이 아니라면 고친다.\n\n/// 🙂 답이 아니**다면** 고친다.\n";
  const recovered = engine.search(recoverySource, "adj:아니다", { fuzzy: true, precise: true, scope: "comments", extension: "rs" });
  assert.equal(recovered.status, "complete");
  assert.equal(recovered.matches.length, 2);
  assert.equal(recovered.matches[0].recovered, undefined);
  assert.equal(recovered.matches[1].recovered, true);
  assert.equal(recovered.matches[1].fragments.map(({ start, end }) => recoverySource.slice(start, end)).join(""), "아니다면");
} finally {
  engine.free();
}
assert.equal(
  createHash("sha256").update(await readFile(fullPosFileUrl)).digest("hex"),
  (await readFile(fullPosChecksumPath, "utf8")).trim(),
);

const componentResourceStat = await stat(componentResourceFileUrl);
const componentChecksum = (await readFile(componentChecksumPath, "utf8")).trim();

assert.deepEqual(
  await readFile(enrichedPredicatesFileUrl),
  await readFile(enrichedSourcePath),
);

const server = createServer((request, response) => {
  if (request.url !== componentResourcePath) {
    response.writeHead(404).end();
    return;
  }

  response.writeHead(200, {
    "Content-Length": componentResourceStat.size,
    "Content-Type": "application/octet-stream",
    "X-Content-Type-Options": "nosniff",
  });

  const stream = createReadStream(componentResourceFileUrl);
  stream.on("error", (error) => {
    response.destroy(error);
  });
  stream.pipe(response);
});

await new Promise((resolve, reject) => {
  server.once("error", reject);
  server.listen(0, "127.0.0.1", resolve);
});

try {
  const address = server.address();
  assert(address !== null && typeof address !== "string");

  const response = await fetch(
    `http://127.0.0.1:${address.port}${componentResourcePath}`,
  );
  assert.equal(response.status, 200);
  assert.equal(
    response.headers.get("content-type"),
    "application/octet-stream",
  );
  assert.equal(
    Number(response.headers.get("content-length")),
    componentResourceStat.size,
  );

  let streamedBytes = 0;
  const streamedHash = createHash("sha256");
  assert(response.body !== null);
  for await (const chunk of response.body) {
    streamedBytes += chunk.byteLength;
    streamedHash.update(chunk);
  }
  assert.equal(streamedBytes, componentResourceStat.size);
  assert.equal(streamedHash.digest("hex"), componentChecksum);
} finally {
  await new Promise((resolve, reject) => {
    server.close((error) => {
      if (error === undefined) {
        resolve();
      } else {
        reject(error);
      }
    });
  });
}

console.log(
  `npm asset resolver streamed ${componentResourceStat.size} component bytes`,
);
