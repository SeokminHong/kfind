import { readFile } from "node:fs/promises";
import { readFileSync } from "node:fs";
import { Kfind } from "./node/kfind.js";
import { componentResourceFileUrl, enrichedPredicatesFileUrl } from "./assets.js";
import { createSearchEngine } from "./search.js";

export * from "./node/kfind.js";
export { default } from "./node/kfind.js";

export async function createKfind() {
  const enrichedPredicates = await readFile(enrichedPredicatesFileUrl, "utf8");
  const engine = Kfind.withResources({ enrichedPredicates });
  return createSearchEngine(engine, () => readFileSync(componentResourceFileUrl));
}
