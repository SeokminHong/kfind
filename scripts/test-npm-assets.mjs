import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { cp, mkdir, mkdtemp, readFile, rm, stat } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

import * as kfind from "@kfind/kfind";

const { createKfind } = kfind;
assert.deepEqual(Object.keys(kfind), ["createKfind"]);

import {
  componentResourceFileUrl,
  enrichedPredicatesFileUrl,
  fullPosFileUrl,
  predicateFramesFileUrl,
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

const isolated = await mkdtemp(join(tmpdir(), "kfind-lazy-assets-"));
try {
  const installed = new URL("../", componentResourceFileUrl);
  for (const name of ["package.json", "node.js", "search.js", "assets.js", "node"]) {
    await cp(new URL(name, installed), join(isolated, name), { recursive: true });
  }
  await mkdir(join(isolated, "generated"));
  await cp(new URL("generated/kfind_bg.wasm", installed), join(isolated, "generated", "kfind_bg.wasm"));
  const assets = join(isolated, "assets");
  await mkdir(assets);
  const { createKfind: createIsolatedEngine } = await import(pathToFileURL(join(isolated, "node.js")));
  const lazy = await createIsolatedEngine();
  try {
    const literal = await lazy.search("🙂 **사용자**", "**사용자**", { mode: "literal" });
    assert.equal(literal.matches.length, 1);
    await assert.rejects(lazy.compile("v:걷다", { mode: "exact" }), { code: "ENOENT" });
    await cp(fullPosFileUrl, join(assets, "full-pos.bin"));
    await cp(enrichedPredicatesFileUrl, join(assets, "predicates.enriched.tsv"));
    assert.equal((await lazy.search("길을 걸었다.", "v:걷다", { mode: "exact" })).matches.length, 1);
    await assert.rejects(lazy.compile("adv:매우"), { code: "ENOENT" });
    assert.equal((await lazy.search("config=npm", "lit:npm", { mode: "broad" })).matches.length, 1);
    const broad = { mode: "broad" };
    const optionalQuery = "pro:우리";
    const optionalSource = "울 아이가 먼저 나왔어요. 울 것 같다. 울타리를 고쳤다.";
    await assert.rejects(lazy.compile(optionalQuery, broad), { code: "ENOENT" });
    await assert.rejects(lazy.compile("안내소", { fuzzy: true }), { code: "ENOENT" });
    await assert.rejects(
      lazy.compile("v:걷다", { mode: "broad", fuzzy: true }),
      { name: "UnsupportedSearchOptions" },
    );
    const component = join(assets, "morphology-component-compact.kfc");
    await cp(componentResourceFileUrl, component);
    const cold = await lazy.search(optionalSource, optionalQuery, broad);
    assert.deepEqual(cold.matches.map(({ start, end }) => optionalSource.slice(start, end)), ["울"]);
    const afterAnotherQuery = await createIsolatedEngine();
    try {
      assert.equal((await afterAnotherQuery.search("매우 빠르다.", "adv:매우")).matches.length, 1);
      const prepared = await afterAnotherQuery.compile(optionalQuery, broad);
      try {
        assert.deepEqual(prepared.search(optionalSource), cold);
        assert.deepEqual(prepared.search(optionalSource), cold);
      } finally {
        prepared.free();
      }
      assert.deepEqual(await afterAnotherQuery.search(optionalSource, optionalQuery, broad), cold);
    } finally {
      afterAnotherQuery.free();
    }
    const precise = { precise: true };
    await assert.rejects(lazy.compile("v:검증하다", precise), { code: "ENOENT" });
    const frames = join(assets, "krdict.kfpf");
    await cp(predicateFramesFileUrl, frames);
    const checked = await lazy.search("검증했다.", "v:검증하다", precise);
    assert.equal(checked.matches.length, 1);
    assert.equal(checked.progress.precisionProfile, "syntax-and-frames");
    await rm(component);
    await rm(frames);
    assert.deepEqual(await lazy.search("검증했다.", "v:검증하다", precise), checked);
  } finally {
    lazy.free();
  }
} finally {
  await rm(isolated, { recursive: true, force: true });
}

const engine = await createKfind();
try {
  const source = "🙂 사용자의 입력을 검증했다.";
  const query = "n:사용자 v:검증하다";
  const matcher = await engine.compile(query);
  try {
    const result = await engine.search(source, query, { limit: 1 });
    assert.deepEqual(result, matcher.search(source, { limit: 1 }));
    assert.equal(source.slice(result.matches[0].start, result.matches[0].end), "사용자의 입력을 검증했다");
    assert.deepEqual(result.progress, {
      enumeration: "limited", verification: "complete", presentationLimited: false,
    });

    const comment = "// 🙂 **사용자**의 입력을\n// 검증**했다**.";
    const comments = matcher.search(comment, { scope: "comments", extension: "ts" });
    assert.equal(comments.matches.length, 1);
    assert.equal(comments.matches[0].atoms[1].tokenFragments.length, 2);
  } finally {
    matcher.free();
  }
  await assert.rejects(engine.compile("검증", { mode: "literal", derived: true }), /literal search/);
  await assert.rejects(engine.compile("검증", { scope: "comments" }), /scope/);
  await assert.rejects(engine.search(source, query, { unknown: true }), /unknown/);
  assert.deepEqual(
    await engine.search(source, query, {
      mode: undefined, derived: undefined, fuzzy: undefined, precise: undefined,
      scope: undefined, extension: undefined, maxGap: undefined, limit: undefined,
    }),
    await engine.search(source, query),
  );
  const nfd = "걸었다".normalize("NFD");
  assert.equal((await engine.search(nfd, "v:걷다", { mode: "exact" })).matches[0].end, nfd.length);
  const recoverySource = "/// 답이 아니라면 고친다.\n\n/// 🙂 답이 아니**다면** 고친다.\n";
  const recovered = await engine.search(recoverySource, "adj:아니다", { fuzzy: true, precise: true, scope: "comments", extension: "rs" });
  assert.deepEqual(recovered.progress, {
    enumeration: "complete", verification: "complete", presentationLimited: false,
    precisionProfile: "syntax-and-frames",
  });
  assert.equal(recovered.matches.length, 2);
  assert.equal(recovered.matches[0].recovered, undefined);
  assert.equal(recovered.matches[1].recovered, true);
  assert.equal(recovered.matches[1].fragments.map(({ start, end }) => recoverySource.slice(start, end)).join(""), "아니다면");
  const recoveredDetails = (await engine.search(recoverySource, "adj:아니다 (v:고치다 | v:걷다)", {
    fuzzy: true, precise: true, scope: "comments", extension: "rs", details: true,
  })).matches[1];
  assert.equal(recovered.matches[1].recoveries, undefined);
  assert.equal(recovered.matches[1].atoms[0].origins, undefined);
  assert.equal(recoveredDetails.recoveries.length, 1);
  const [detail] = recoveredDetails.recoveries;
  assert.equal(detail.queryAtomIndex, 0);
  assert.equal(detail.observed, "아니다면");
  assert.equal(detail.corrected, "아니라면");
  assert.equal(detail.sourceEdits.map(({ start, end }) => recoverySource.slice(start, end)).join(""), "다");
  assert.equal(recoveredDetails.atoms[0].origins[0].pos, "adjective");
  const recoveryMatcher = await engine.compile("adj:아니다", { fuzzy: true, precise: true });
  try {
    const options = { scope: "comments", extension: "rs" };
    assert.deepEqual(recoveryMatcher.search(recoverySource, options), recovered);
    const limited = recoveryMatcher.search(recoverySource, { ...options, limit: 1 });
    assert.deepEqual(limited.matches, recovered.matches.slice(0, 1));
    assert.equal(limited.progress.enumeration, "limited");
    assert.deepEqual(recoveryMatcher.searchFirst(recoverySource, options), limited);
    const visited = [];
    const progress = recoveryMatcher.visitMatches(recoverySource, (match) => {
      visited.push(match);
    }, options);
    assert.deepEqual(visited, recovered.matches);
    assert.deepEqual(progress, recovered.progress);
    assert.deepEqual(recoveryMatcher.visitMatches(recoverySource, () => false, options), {
      enumeration: "stopped", verification: "complete", presentationLimited: false,
      precisionProfile: "syntax-and-frames",
    });
    const stopWithError = new Error("visitor stopped");
    let calls = 0;
    assert.throws(() => recoveryMatcher.visitMatches(recoverySource, () => {
      calls += 1;
      throw stopWithError;
    }, options), (error) => error === stopWithError);
    assert.equal(calls, 1);
    assert.equal(typeof recoveryMatcher.findAll, "undefined");
    assert.equal(typeof recoveryMatcher.findAllStructured, "undefined");
  } finally {
    recoveryMatcher.free();
  }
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
