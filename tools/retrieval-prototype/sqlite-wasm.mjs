import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { DatabaseSync } from "node:sqlite";
import { Kfind } from "@kfind/kfind/expert";
import { componentResourceFileUrl, enrichedPredicatesFileUrl, fullPosFileUrl } from "@kfind/kfind/assets";
import { checkRetrieval } from "./conformance.mjs";
import { highlight, searchPage } from "./search-page.mjs";
import { openIndex } from "./sqlite-index.mjs";

async function loadEngine() {
  const [fullPos, enrichedPredicates, component] = await Promise.all([
    readFile(fullPosFileUrl),
    readFile(enrichedPredicatesFileUrl, "utf8"),
    readFile(componentResourceFileUrl),
  ]);
  const withoutComponent = Kfind.withResources({ fullPos, enrichedPredicates });
  try {
    assert.throws(() => withoutComponent.compile("권한 확인하다"), /component resource is required/);
  } finally {
    withoutComponent.free();
  }
  return Kfind.withResources({ fullPos, enrichedPredicates, component });
}

const fixture = JSON.parse(await readFile(new URL("./smart-fixture.json", import.meta.url), "utf8"));
const engine = await loadEngine();
const db = new DatabaseSync(":memory:");
const scope = { tenant: 1, fields: ["title", "body"] };

try {
  db.exec(`CREATE TABLE documents(id INTEGER PRIMARY KEY, tenant INTEGER NOT NULL,
            revision INTEGER NOT NULL, title TEXT, body TEXT);`);
  const insert = db.prepare("INSERT INTO documents VALUES (?, ?, ?, ?, ?)");
  for (const doc of fixture.documents) insert.run(doc.id, doc.tenant, doc.revision, doc.title, doc.body);
  const index = openIndex(db);
  index.install();
  const initial = await checkRetrieval(engine, fixture, scope, index.retrieve);
  for (const query of ["사용자", "권한 확인하다", "만들다", "검색하다"]) {
    assert.equal(initial.find(run => run.text === query)?.indexed, true, query);
  }

  const updated = { ...fixture.documents[0], revision: 2, body: "새 API 요청을 만들었다." };
  index.save(updated);
  index.remove(5);
  const current = { ...fixture, documents: fixture.documents.filter(document => document.id !== 5)
    .map(document => document.id === updated.id ? updated : document) };
  await checkRetrieval(engine, current, scope, index.retrieve);
  await checkRetrieval(engine, current, scope, (_, scoped) => index.retrieve({ version: 0 }, scoped));
  await assert.rejects(checkRetrieval(engine, current, scope, function* () {
    return { exhausted: false };
  }), /did not finish/);
  await assert.rejects(checkRetrieval(engine, current, scope, function* () {
    yield { id: updated.id, field: "body", revision: 1, body: updated.body };
    return { exhausted: true };
  }), /wrong scope or original revision/);
  await assert.rejects(checkRetrieval(engine, current, scope, function* () {
    const outside = fixture.documents.find(doc => doc.tenant !== scope.tenant);
    yield { id: outside.id, field: "body", revision: outside.revision, body: outside.body };
    return { exhausted: true };
  }), /wrong scope or original revision/);
  // Both literal anchors are present, but a newline prevents the phrase from matching.
  const separated = { id: 10, tenant: 1, revision: 1, title: null, body: "데이터\n처리" };
  await assert.rejects(checkRetrieval(engine, {
    queries: [{ text: "데이터 처리" }], documents: [separated],
  }, scope, function* () { return { exhausted: true }; }), /required candidate missing/);

  index.save({ id: 9, tenant: 1, revision: 1, title: null, body: "가".repeat(90) + "권한" });
  // Hold the same read snapshot for all pages of this search.
  db.exec("BEGIN");
  try {
    const matcher = engine.compile("권한");
    try {
      const full = searchPage(matcher, index.retrieve, scope, { limit: 100 });
      const first = searchPage(matcher, index.retrieve, scope, { limit: 1 });
      const second = searchPage(matcher, index.retrieve, scope, { limit: 100, after: first.cursor });
      assert.equal(first.status, "page");
      assert.equal(second.status, "exhausted");
      assert.deepEqual([...first.hits, ...second.hits], full.hits);
      assert.equal(full.structuralVerificationIncomplete, true);
      assert.equal(searchPage(matcher, index.retrieve, scope, {
        limit: 1, signal: AbortSignal.abort(),
      }).status, "cancelled");
      const controller = new AbortController();
      const interrupted = searchPage(matcher, function* (...args) {
        const candidates = index.retrieve(...args);
        try {
          yield candidates.next().value;
          controller.abort();
          return candidates.next().value;
        } finally {
          candidates.return();
        }
      }, scope, { limit: 100, signal: controller.signal });
      assert.equal(interrupted.status, "cancelled");
      assert.equal(interrupted.hits.length, 1);
      const [hit] = full.hits;
      console.log(highlight(hit.body, hit.matches[0]));
    } finally {
      matcher.free();
    }
  } finally {
    db.exec("ROLLBACK");
  }
  assert.throws(() => engine.compile("("), /failed to compile query/);
  console.log(`Verified ${fixture.queries.length} Smart queries, indexed predicates, paging and diagnostics`);
} finally {
  db.close();
  engine.free();
}
