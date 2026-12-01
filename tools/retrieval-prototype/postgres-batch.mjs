import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { performance } from "node:perf_hooks";
import { resolve } from "node:path";
import { createInterface } from "node:readline";

const [binding, psql = "psql"] = process.argv.slice(2);
if (!binding) throw new Error("usage: postgres-batch.mjs BINDING_JS [PSQL] < corpus.jsonl");
const { Kfind } = createRequire(import.meta.url)(resolve(binding));
const documents = new Map();
for await (const line of createInterface({ input: process.stdin })) {
  documents.set(String(documents.size + 1), JSON.parse(line));
}

const child = spawn(psql, ["-XqAt", "-v", "ON_ERROR_STOP=1", "-d", "postgres"]);
const closed = once(child, "close");
let errors = "";
child.stderr.setEncoding("utf8").on("data", data => { errors += data; });
const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
const hex = text => Buffer.from(text, "utf8").toString("hex");
const command = async sql => {
  child.stdin.write(sql + "\nSELECT 'kfind_end';\n");
  const result = [];
  while (true) {
    const next = await lines.next();
    if (next.done) throw new Error(errors || "psql terminated");
    if (next.value === "kfind_end") return result;
    result.push(next.value);
  }
};
const bound = (sql, value) => command(`${sql}\n\\bind '${hex(JSON.stringify(value))}'\n\\g`);
const source = "convert_from(decode($1,'hex'),'UTF8')::jsonb";
const makePattern = anchor => "%" + anchor.replaceAll("!", "!!").replaceAll("%", "!%").replaceAll("_", "!_") + "%";

try {
  await command(`CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE TEMP TABLE incoming(id text PRIMARY KEY, bytes text);
COPY incoming FROM STDIN;
${[...documents].map(([id, body]) => id + "\t" + (body.includes("\0") ? "\\N" : hex(body))).join("\n")}
\\.
CREATE TEMP TABLE corpus AS SELECT id, convert_from(decode(bytes,'hex'),'UTF8') COLLATE "C" AS body FROM incoming;
CREATE INDEX corpus_trigrams ON corpus USING gin(body gin_trgm_ops);
ANALYZE corpus;`);

  const profile = process.env.KFIND_FULL_POS_LEXICON;
  const engine = profile ? Kfind.withResources({
    fullPos: await readFile(profile),
    enrichedPredicates: await readFile(process.env.KFIND_ENRICHED_PREDICATES, "utf8"),
    component: await readFile(process.env.KFIND_COMPONENT_RESOURCE),
  }) : new Kfind();
  const queries = profile
    ? ["쿠버네티스", "컨테이너 이미지", "사용하다", "권한 확인하다", "API 서버", "프로비저닝"]
    : ["v:하다", "(lit:쿠버네티스 | lit:컨테이너) v:사용하다", "lit:kfind-rare-probe"];
  for (const query of queries) {
    const matcher = engine.compile(query, profile ? undefined : { boundary: "any", normalization: "canonical" });
    const plan = matcher.candidatePlan();
    assert.equal(plan.version, 1);
    const anchors = [...new Set(plan.nodes.filter(node => node.kind === "contains" && !node.text.includes("\0")).map(node => node.text))];
    const patterns = Object.fromEntries(anchors.map((text, term) => [term, makePattern(text)]));
    const index = new Map(anchors.map((text, term) => [text, term]));
    const all = new Set(documents.keys());
    function verify(ids, originals) {
      return [...ids].sort().flatMap(id => {
        const body = originals.get(id);
        assert.notEqual(body, undefined, "unknown original ID");
        const result = matcher.findAllWithDiagnostics(body);
        return result.matches.length === 0 ? [] : [[id, result]];
      });
    }
    const direct = verify(all, documents);
    for (const mode of ["independent", "batched16", "single", "boolean"]) {
      const start = performance.now();
      let requests = 0;
      let postings = 0;
      let payload = 0;
      async function send(sql, values) {
        const reply = await bound(sql, values);
        requests++;
        postings += reply.length;
        payload += reply.reduce((bytes, line) => bytes + Buffer.byteLength(line) + 1, 0);
        return reply;
      }
      let ids;
      if (mode === "boolean") {
        const nodes = [];
        for (const node of plan.nodes) {
          const term = index.get(node.text);
          switch (node.kind) {
            case "all": nodes.push("TRUE"); break;
            case "none": nodes.push("FALSE"); break;
            case "contains": nodes.push(term === undefined ? "TRUE" :
              `(body LIKE (patterns ->> '${term}') ESCAPE '!' OR body IS NULL)`); break;
            case "and": case "or":
              nodes.push("(" + node.children.map(child => nodes[child]).join(node.kind === "and" ? " AND " : " OR ") + ")");
              break;
            default: throw new Error("unsupported candidate node");
          }
        }
        ids = new Set(await send(`SELECT id FROM corpus CROSS JOIN (SELECT ${source} AS patterns) AS bound WHERE ${nodes[plan.root]}`, patterns));
      } else {
        const groups = new Map(anchors.map((_, term) => [term, new Set()]));
        const batch = mode === "single" ? anchors.length : mode === "independent" ? 1 : 16;
        for (let offset = 0; offset < anchors.length; offset += batch) {
          const values = Object.fromEntries(Object.entries(patterns).slice(offset, offset + batch));
          const received = await send(`SELECT key || '|' || id FROM jsonb_each_text(${source}) AS probe
              JOIN corpus ON (body LIKE value ESCAPE '!' OR body IS NULL)`, values);
          for (const line of received) {
            const [term, id] = line.split("|");
            groups.get(Number(term)).add(id);
          }
        }
        const nodes = [];
        for (const node of plan.nodes) {
          const children = node.children?.map(child => nodes[child]);
          switch (node.kind) {
            case "all": nodes.push(all); break;
            case "none": nodes.push(new Set()); break;
            case "contains": nodes.push(groups.get(index.get(node.text)) ?? all); break;
            case "and": nodes.push(new Set([...children[0]].filter(id => children.every(set => set.has(id))))); break;
            case "or": nodes.push(new Set(children.flatMap(set => [...set]))); break;
            default: throw new Error("unsupported candidate node");
          }
        }
        ids = nodes[plan.root];
      }
      const retrievalMs = performance.now() - start;
      const loadStart = performance.now();
      let originalRequests = 0;
      let originalPayload = 0;
      let originals = documents;
      if (profile) {
        originals = new Map();
        const ordered = [...ids];
        for (let offset = 0; offset < ordered.length; offset += 256) {
          const reply = await bound(`SELECT id || '|' || coalesce(encode(convert_to(body,'UTF8'),'hex'),'!')
            FROM jsonb_array_elements_text(${source}) AS requested(id) JOIN corpus USING(id)`,
          ordered.slice(offset, offset + 256));
          originalRequests++;
          for (const line of reply) {
            originalPayload += Buffer.byteLength(line) + 1;
            const [id, bytes] = line.split("|");
            // PostgreSQL TEXT excludes NUL. Those originals remain in the independent source.
            originals.set(id, bytes === "!" ? documents.get(id) : Buffer.from(bytes, "hex").toString("utf8"));
          }
        }
      }
      const loadMs = performance.now() - loadStart;
      const verifyStart = performance.now();
      const verified = verify(ids, originals);
      const verifyMs = performance.now() - verifyStart;
      assert.deepEqual(verified, direct);
      const originalBytes = [...ids].reduce((bytes, id) => bytes + Buffer.byteLength(documents.get(id)), 0);
      console.log(JSON.stringify({ query, mode, rows: documents.size, anchors: anchors.length,
        requests, postings, payload, originalBytes, originalRequests, originalPayload, matches: direct.length,
        retrievalMs, loadMs, verifyMs }));
    }
    matcher.free();
  }
  engine.free();
} finally {
  child.stdin.end();
  const [code] = await closed;
  if (code !== 0) throw new Error(errors || `psql exited with ${code}`);
}
