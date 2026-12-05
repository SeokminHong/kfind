import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const binding = resolve(process.argv[2]);
const root = dirname(dirname(binding));
const documents = JSON.parse(readFileSync(0, "utf8"));
let started = process.hrtime.bigint();
const { MeCab } = await import(pathToFileURL(binding));
const analyzer = await MeCab.create({ engine: "ko", dictPath: join(root, "dict") });
const initialization = Number(process.hrtime.bigint() - started);
started = process.hrtime.bigint();
const results = documents.map((text) =>
  analyzer.parse(text)
    .filter(({ surface }) => surface.trim().length > 0)
    .map(({ raw }) => raw)
    .join("\n"),
);
const document_analysis_inclusive = Number(process.hrtime.bigint() - started);
const { version } = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
console.log(JSON.stringify({ version, results, initialization, document_analysis_inclusive }));
