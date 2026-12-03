// Run beside an installed @kfind/kfind and sqlite-index.mjs.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { Kfind } from "@kfind/kfind/expert";
import { componentResourceFileUrl, enrichedPredicatesFileUrl, fullPosFileUrl } from "@kfind/kfind/assets";
import { candidateMatch, openIndex } from "./sqlite-index.mjs";

const [path, countText, repeatsText] = process.argv.slice(2);
const count = Number(countText);
const repeats = Number(repeatsText);
if (!path || !Number.isSafeInteger(count) || !Number.isSafeInteger(repeats) || count < 1 || repeats < 1) {
  throw new Error("usage: node measure-sqlite.mjs SCALE_DB ROWS REPEATS");
}
const start = performance.now();
const resources = {
  fullPos: readFileSync(fullPosFileUrl),
  enrichedPredicates: readFileSync(enrichedPredicatesFileUrl, "utf8"),
  component: readFileSync(componentResourceFileUrl),
};
const resourcesMs = performance.now() - start;
const engineStart = performance.now();
const engine = Kfind.withResources(resources);
const engineMs = performance.now() - engineStart;
const source = new DatabaseSync(path, { readOnly: true });
const db = new DatabaseSync(":memory:");
const scope = { tenant: 1, fields: ["body"] };
try {
  db.exec(`CREATE TABLE documents(id INTEGER PRIMARY KEY, tenant INTEGER NOT NULL,
            revision INTEGER NOT NULL, title TEXT, body TEXT); BEGIN`);
  const insert = db.prepare("INSERT INTO documents VALUES (?,1,1,NULL,?)");
  for (const row of source.prepare("SELECT id, body FROM documents WHERE id BETWEEN 1 AND ? ORDER BY id").iterate(count)) {
    insert.run(row.id, row.body);
  }
  db.exec("COMMIT");
  assert.equal(db.prepare("SELECT count(*) AS n FROM documents").get().n, count);
  const index = openIndex(db);
  const indexStart = performance.now();
  index.install();
  const indexMs = performance.now() - indexStart;
  const write = { id: 0, tenant: 1, revision: 1, title: "API 서버", body: "사용자의 권한을 확인했습니다." };
  const writes = [];
  for (let i = 0; i < 6; i++) {
    const insertStart = performance.now();
    index.save(write);
    const updateStart = performance.now();
    index.save({ ...write, revision: 2, body: "데이터를 처리하고 새 리소스를 만들었다." });
    const deleteStart = performance.now();
    index.remove(write.id);
    writes.push([updateStart - insertStart, deleteStart - updateStart, performance.now() - deleteStart]);
  }
  console.log(JSON.stringify({ rows: count, resourcesMs, engineMs, indexMs, writes }));
  const queries = ["쿠버네티스", "컨테이너 이미지", "사용하다", "만들다", "리소스 관리", "권한 확인하다", "API 서버", "프로비저닝"];
  for (const query of queries) {
    const matcher = engine.compile(query);
    try {
      const plan = matcher.candidatePlan();
      for (let repeat = 0; repeat < repeats; repeat++) {
        const planStart = performance.now();
        const match = candidateMatch(plan);
        const planMs = performance.now() - planStart;
        const results = [];
        for (const mode of ["indexed", "scan"]) {
          const searchStart = performance.now();
          let candidates = 0;
          let bytes = 0;
          const hits = [];
          for (const row of index.retrieve(mode === "indexed" ? plan : { version: 0 }, scope)) {
            candidates++;
            bytes += Buffer.byteLength(row.body);
            const matches = matcher.findAllWithDiagnostics(row.body).matches;
            if (matches.length) hits.push([row.id, matches]);
          }
          const elapsedMs = performance.now() - searchStart;
          results.push(hits);
          console.log(JSON.stringify({ query, repeat, mode, elapsedMs, planMs, candidates, bytes,
            nodes: plan.nodes.length, matchBytes: match?.length ?? 0, matched: hits.length }));
        }
        assert.deepEqual(results[0], results[1], query);
      }
    } finally {
      matcher.free();
    }
  }
} finally {
  db.close();
  source.close();
  engine.free();
}
