import { readFile } from "node:fs/promises";
import { Kfind } from "./node/kfind.js";
import { componentResourceFileUrl, enrichedPredicatesFileUrl } from "./assets.js";
import { createSearchEngine } from "./search.js";

export * from "./node/kfind.js";
export { default } from "./node/kfind.js";

export async function createKfind() {
  const [component, enrichedPredicates] = await Promise.all([
    readFile(componentResourceFileUrl),
    readFile(enrichedPredicatesFileUrl, "utf8"),
  ]);
  return createSearchEngine(Kfind.withResources({ component, enrichedPredicates }));
}
