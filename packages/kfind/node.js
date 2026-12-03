import { readFile } from "node:fs/promises";
import { readFileSync } from "node:fs";
import { Kfind } from "./node/kfind.js";
import {
  componentResourceFileUrl,
  enrichedPredicatesFileUrl,
  fullPosFileUrl,
  predicateFramesFileUrl,
} from "./assets.js";
import { createSearchEngine } from "./search.js";

export * from "./node/kfind.js";
export { default } from "./node/kfind.js";

export async function createKfind() {
  const [fullPos, enrichedPredicates] = await Promise.all([
    readFile(fullPosFileUrl),
    readFile(enrichedPredicatesFileUrl, "utf8"),
  ]);
  const engine = Kfind.withResources({ fullPos, enrichedPredicates });
  const urls = { component: componentResourceFileUrl, predicateFrames: predicateFramesFileUrl };
  return createSearchEngine(engine, (resource) => readFileSync(urls[resource]));
}
