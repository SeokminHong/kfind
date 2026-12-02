import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const now = () => process.hrtime.bigint();
const elapsed = (start) => Number(now() - start);
function utf8Spans(found, text, id) {
  const points = [
    ...new Set(found.flatMap(({ start, end }) => [start, end])),
  ].sort((a, b) => a - b);
  const offsets = new Map();
  let previous = 0;
  let bytes = 0;
  for (const point of points) {
    bytes += Buffer.byteLength(text.slice(previous, point));
    offsets.set(point, bytes);
    previous = point;
  }
  return found.map(({ start, end }) => [
    id,
    offsets.get(start),
    offsets.get(end),
  ]);
}
const [backend, binding, expand = "inflection", boundary = "any"] =
  process.argv.slice(2);
const stages_ns = {};
let started = now();
const { documents, queries, schedule } = JSON.parse(readFileSync(0, "utf8"));
stages_ns.input = elapsed(started);

started = now();
const library = await import(pathToFileURL(resolve(binding)));
stages_ns.binding_load = elapsed(started);
let engine, version, prepare, search, finish;
if (backend === "kfind") {
  started = now();
  const resource = (name) =>
    process.env[name] && readFileSync(process.env[name]);
  const fullPos = resource("KFIND_FULL_POS_LEXICON");
  const component = resource("KFIND_COMPONENT_RESOURCE");
  stages_ns.resource_read = elapsed(started);
  started = now();
  engine = library.Kfind.withResources({
    ...(fullPos && { fullPos }),
    ...(component && { component }),
  });
  stages_ns.initialization = elapsed(started);
  version = process.env.KFIND_BENCH_WASM_VERSION;
  prepare = (query) =>
    engine.compile(query.query, {
      expand,
      boundary,
      normalization: "canonical",
      ...(expand !== "literal" && query.pos && { pos: query.pos }),
    });
  search = (matcher, doc) => matcher.findAll(doc.text);
  finish = (found, id) => utf8Spans(found, documents[id].text, id);
} else if (backend === "garu") {
  started = now();
  engine = await library.Garu.load();
  stages_ns.initialization = elapsed(started);
  version = {
    package: process.env.KFIND_BENCH_GARU_VERSION,
    model: engine.modelInfo(),
  };
  started = now();
  const raw = documents.map(({ text }) => engine.analyze(text).tokens);
  stages_ns.document_tokenize = elapsed(started);
  started = now();
  const tokens = raw.map((list, id) => {
    const offsets = [0];
    for (const character of documents[id].text)
      offsets.push(offsets.at(-1) + Buffer.byteLength(character));
    return list
      .filter(({ start, end }) => start < end)
      .map(({ text, pos, start, end }) => ({
        text,
        pos,
        start: offsets[start],
        end: offsets[end],
      }));
  });
  stages_ns.document_span_projection = elapsed(started);
  prepare = (query) => ({ ...query, tags: new Set(query.pos_tags) });
  search = (query, _doc, id) =>
    tokens[id].filter(
      ({ text, pos }) =>
        query.tags.has(pos) &&
        (text === query.query ||
          (query.predicate &&
            !text.endsWith("다") &&
            text + "다" === query.query)),
    );
  finish = (found, id) => found.map(({ start, end }) => [id, start, end]);
} else {
  throw new Error("unknown Node benchmark backend");
}

const prepared = new Map();
const samples = [];
const lastUse = new Map(schedule.map((index, sample) => [index, sample]));
for (const [sample, index] of schedule.entries()) {
  const query = queries[index];
  const totalStarted = now();
  const first = !prepared.has(index);
  if (first) prepared.set(index, prepare(query));
  const compile_ns = first ? elapsed(totalStarted) : null;
  const hits = [];
  const from = query.document ?? 0;
  const to = query.document === undefined ? documents.length : from + 1;
  let search_ns = 0;
  let result_ns = 0;
  for (let id = from; id < to; id++) {
    started = now();
    const found = search(prepared.get(index), documents[id], id);
    search_ns += elapsed(started);
    started = now();
    for (const hit of finish(found, id)) hits.push(hit);
    result_ns += elapsed(started);
  }
  if (lastUse.get(index) === sample) {
    if (backend === "kfind") prepared.get(index).free();
    prepared.delete(index);
  }
  samples.push({
    query: index,
    compile_ns,
    search_ns,
    result_ns,
    total_ns: elapsed(totalStarted),
    candidate_documents: to - from,
    hits: first ? hits : null,
  });
}
if (backend === "kfind") {
  engine.free();
} else {
  engine.destroy();
}
process.stdout.write(JSON.stringify({ version, stages_ns, samples }));
