import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createRequire } from "node:module";
import { resolve } from "node:path";

const [binding, psql = "psql"] = process.argv.slice(2);
if (!binding) throw new Error("usage: node postgres-retrieval-probe.mjs BINDING_JS [PSQL]");
const { Kfind } = createRequire(import.meta.url)(resolve(binding));
const engine = new Kfind();
const revision = 7;
const originals = new Map([
  ["kr-1", "길을 걸었다."],
  ["kr-2", "😀 사과를 먹었다."],
  ["kr-3", "배도 먹자."],
  ["kr-4", "사과를 먹었다."],
  ["kr-5", "배\n먹었다."],
  ["kr-6", "검색인수검증과 targetneedle."],
  ["kr-7", "퍼센트 %_! 문장."],
  ["kr-8", "앞\0뒤!"],
  ["kr-9", "사과 문장을 영어와 함께 보관한다."],
].map(([id, body]) => [id, { body, revision }]));

const matchers = [
  "(n:사과 | n:배) v:먹다", "v:걷다", "lit:걸었", "lit:검색인수검증",
  "lit:targetneedle", 'lit:"%_!"', 'lit:"앞\0뒤"', "j:이",
].map(query => [query, engine.compile(query, { boundary: "any", normalization: "canonical" })]);

function runSql(sql) {
  return new Promise((done, fail) => {
    const child = spawn(psql, ["-XqAt", "-v", "ON_ERROR_STOP=1", "-d", "postgres"]);
    let output = "";
    let errors = "";
    child.stdout.setEncoding("utf8").on("data", data => output += data);
    child.stderr.setEncoding("utf8").on("data", data => errors += data);
    child.on("error", fail);
    child.stdin.on("error", fail);
    child.on("close", code => code === 0 ? done(output) : fail(new Error(errors)));
    child.stdin.end(sql);
  });
}

const hex = text => Buffer.from(text, "utf8").toString("hex");
const bind = values => `\\bind ${values.map(value => `'${value}'`).join(" ")}\n\\g\n`;
const ids = new Set(originals.keys());
const probes = new Map();
for (const [, matcher] of matchers) {
  for (const node of matcher.candidatePlan().nodes) {
    if (node.kind === "contains" && !node.text.includes("\0")) {
      if (!probes.has(node.text)) probes.set(node.text, probes.size);
    }
  }
}

const predicate = `body LIKE '%' || replace(replace(replace(convert_from(decode($1,'hex'),'UTF8'), '!', '!!'), '%', '!%'), '_', '!_') || '%' ESCAPE '!'`;
let sql = `CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE TEMP TABLE retrieval_probe(id text PRIMARY KEY, revision integer, body text COLLATE "C");
`;
for (const [id, document] of originals) {
  sql += `INSERT INTO retrieval_probe VALUES (
    convert_from(decode($1,'hex'),'UTF8'), $2::integer,
    CASE WHEN $3='null' THEN NULL ELSE convert_from(decode($3,'hex'),'UTF8') END
  )\n` + bind([hex(id), document.revision, document.body.includes("\0") ? "null" : hex(document.body)]);
}
sql += `CREATE INDEX retrieval_probe_gin ON retrieval_probe USING gin(body gin_trgm_ops);
ANALYZE retrieval_probe;
SET enable_seqscan = off;
EXPLAIN (COSTS OFF) SELECT id FROM retrieval_probe WHERE ${predicate}\n`
  + bind([hex("targetneedle")]);
for (const [text, index] of probes) {
  sql += `SELECT $2 || '|' || id || '|' || revision FROM retrieval_probe WHERE ${predicate}
    UNION ALL SELECT $2 || '|' || id || '|' || revision FROM retrieval_probe WHERE body IS NULL\n`
    + bind([hex(text), index]);
}
const output = await runSql(sql);
assert.match(output, /Bitmap Index Scan on retrieval_probe_gin/);
const hits = new Map([...probes.values()].map(index => [index, new Map()]));
for (const line of output.trim().split("\n")) {
  const match = /^(\d+)\|([^|]+)\|(\d+)$/.exec(line);
  if (match) hits.get(Number(match[1])).set(match[2], Number(match[3]));
}
const candidateRevisions = new Map([...ids].map(id => [id, revision]));
function retrieve(plan) {
  assert.equal(plan.version, 1);
  const sets = [];
  for (const node of plan.nodes) {
    switch (node.kind) {
      case "all": sets.push(new Map(candidateRevisions)); break;
      case "none": sets.push(new Map()); break;
      case "contains": sets.push(
        node.text.includes("\0") ? new Map(candidateRevisions) : hits.get(probes.get(node.text)),
      ); break;
      case "and":
      case "or": {
        const children = node.children.map(child => sets[child]);
        const entries = children.flatMap(child => [...child]);
        sets.push(new Map(node.kind === "or" ? entries :
          entries.filter(([id]) => children.every(child => child.has(id)))));
        break;
      }
      default: throw new Error("unsupported candidate node");
    }
  }
  return sets[plan.root];
}
async function verify(candidates, source, matcher) {
  const results = [];
  for (const [id, indexRevision] of candidates) {
    const document = await Promise.resolve(source.get(id));
    if (!document || document.revision !== indexRevision) throw new Error("inconsistent snapshot");
    const result = matcher.findAllWithDiagnostics(document.body);
    if (result.matches.length) results.push({ id, ...result });
  }
  return results.sort((a, b) => a.id.localeCompare(b.id));
}
for (const [query, matcher] of matchers) {
  const candidates = retrieve(matcher.candidatePlan());
  const direct = await verify(candidateRevisions, originals, matcher);
  for (const { id } of direct) assert.ok(candidates.has(id), `omitted ${id} for ${query}`);
  assert.deepEqual(await verify(candidates, originals, matcher), direct);
  console.log(JSON.stringify({ query, candidates: candidates.size, matching: direct.length }));
}
const [, firstMatcher] = matchers[0];
await assert.rejects(verify(new Map([["kr-2", revision]]), new Map(), firstMatcher), /inconsistent snapshot/);
await assert.rejects(verify(new Map([["kr-2", revision + 1]]), originals, firstMatcher), /inconsistent snapshot/);
console.log(JSON.stringify({ probes: probes.size, gin: true, snapshotErrors: 2 }));
