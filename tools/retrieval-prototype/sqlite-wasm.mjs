import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { DatabaseSync } from "node:sqlite";
import { Kfind } from "@kfind/kfind";
import { componentResourceFileUrl, enrichedPredicatesFileUrl } from "@kfind/kfind/assets";
import { checkRetrieval } from "./conformance.mjs";

const [fullPosPath] = process.argv.slice(2);
if (!fullPosPath) throw new Error("usage: node sqlite-wasm.mjs FULL_POS_LEXICON");
const fullPos = await readFile(fullPosPath);
const enrichedPredicates = await readFile(enrichedPredicatesFileUrl, "utf8");
const withoutComponent = Kfind.withResources({ fullPos, enrichedPredicates });
try {
  assert.throws(() => withoutComponent.compile("권한 확인하다"), /component resource is required/);
} finally {
  withoutComponent.free();
}
const engine = Kfind.withResources({
  fullPos,
  enrichedPredicates,
  component: await readFile(componentResourceFileUrl),
});
const fixture = JSON.parse(await readFile(new URL("./smart-fixture.json", import.meta.url), "utf8"));
const db = new DatabaseSync(":memory:");
const fields = ["title", "body"];
const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });

// This application uses scalar unigrams as a deliberately small reference index.
// Each exact term is necessary; field identity is part of the posting key.
function install() {
  db.exec(`PRAGMA foreign_keys = ON;
    CREATE TABLE documents(id INTEGER PRIMARY KEY, tenant INTEGER NOT NULL,
            revision INTEGER NOT NULL, title TEXT, body TEXT);
    CREATE TABLE postings(field TEXT, term INTEGER, id INTEGER REFERENCES documents ON DELETE CASCADE,
                          PRIMARY KEY(field, term, id)) WITHOUT ROWID;
    CREATE INDEX posting_document ON postings(id);`);
}

function save(document) {
  db.exec("BEGIN IMMEDIATE");
  try {
    db.prepare(`INSERT INTO documents VALUES (?, ?, ?, ?, ?)
      ON CONFLICT(id) DO UPDATE SET tenant=excluded.tenant, revision=excluded.revision,
        title=excluded.title, body=excluded.body`)
      .run(document.id, document.tenant, document.revision, document.title, document.body);
    db.prepare("DELETE FROM postings WHERE id=?").run(document.id);
    const insert = db.prepare("INSERT INTO postings VALUES (?, ?, ?)");
    for (const field of fields) {
      for (const scalar of new Set(document[field] ?? "")) {
        insert.run(field, scalar.codePointAt(0), document.id);
      }
    }
    db.exec("COMMIT");
  } catch (error) {
    db.exec("ROLLBACK");
    throw error;
  }
}

function candidateSql(plan, field) {
  // The example bounds SQL size. An unsupported plan scans the authorized scope.
  if (plan.version !== 1 || plan.nodes.length > 40) return { sql: "", values: [] };
  const nodes = [];
  const values = [];
  for (const node of plan.nodes) {
    let query;
    switch (node.kind) {
      case "all": query = "SELECT id FROM documents"; break;
      case "none": query = "SELECT id FROM documents WHERE 0"; break;
      case "contains":
        query = "SELECT id FROM postings WHERE field=? AND term=?";
        values.push(field, node.text.codePointAt(0));
        break;
      case "and": case "or":
        query = node.children.map(child => `SELECT id FROM n${child}`)
          .join(node.kind === "and" ? " INTERSECT " : " UNION ");
        break;
      default: return { sql: "", values: [] };
    }
    nodes.push(`n${nodes.length} AS (${query})`);
  }
  return { sql: `WITH ${nodes.join(",")}`, values };
}

function* retrieve(plan, scope, signal) {
  db.exec("BEGIN");
  try {
    for (const field of scope.fields) {
      assert.ok(fields.includes(field), "field outside the application schema");
      const { sql, values } = candidateSql(plan, field);
      const restriction = sql ? `AND id IN (SELECT id FROM n${plan.root})` : "";
      const page = db.prepare(`${sql}
        SELECT id, revision, CAST(${field} AS BLOB) AS body FROM documents
        WHERE tenant=? AND (? IS NULL OR id>?) AND ${field} IS NOT NULL ${restriction}
        ORDER BY id LIMIT ?`);
      let cursor = null;
      while (true) {
        signal?.throwIfAborted();
        const rows = page.all(...values, scope.tenant, cursor, cursor, scope.batchSize);
        if (!rows.length) break;
        for (const row of rows) {
          signal?.throwIfAborted();
          cursor = row.id;
          yield { id: row.id, field, revision: row.revision, body: decoder.decode(row.body) };
        }
      }
    }
    return { exhausted: true };
  } finally {
    db.exec("ROLLBACK");
  }
}

try {
  install();
  for (const document of fixture.documents) save(document);
  const scope = { tenant: 1, fields, batchSize: 2 };
  await checkRetrieval(engine, fixture, scope, retrieve);
  const updated = { ...fixture.documents[0], revision: 2, body: "새 API 요청을 만들었다." };
  save(updated);
  db.prepare("DELETE FROM documents WHERE id=?").run(5);
  const current = { ...fixture, documents: fixture.documents.filter(document => document.id !== 5)
    .map(document => document.id === updated.id ? updated : document) };
  await checkRetrieval(engine, current, scope, retrieve);
  await checkRetrieval(engine, current, scope, (_, scoped) => retrieve({ version: 0 }, scoped));
  const aborted = AbortSignal.abort(new Error("search cancelled"));
  await assert.rejects(checkRetrieval(engine, current, scope, (plan, scoped) =>
    retrieve(plan, scoped, aborted)), /search cancelled/);
  await assert.rejects(checkRetrieval(engine, current, scope, function* () {
    return { exhausted: false };
  }), /did not finish/);
  await assert.rejects(checkRetrieval(engine, current, scope, function* () {
    yield { id: updated.id, field: "body", revision: 1, body: updated.body };
    return { exhausted: true };
  }), /wrong scope or original revision/);
  console.log(`Verified ${fixture.queries.length} Smart queries before and after updates, fallback and cancellation`);
} finally {
  db.close();
  engine.free();
}
