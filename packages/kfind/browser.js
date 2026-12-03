import { Kfind } from "./generated/kfind.js";
import {
  componentResourceFileUrl,
  enrichedPredicatesFileUrl,
  fullPosFileUrl,
  predicateFramesFileUrl,
} from "./assets.js";
import { createSearchEngine } from "./search.js";

export * from "./generated/kfind.js";

async function fetchResource(url) {
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`kfind resource ${url.pathname}: HTTP ${response.status}`);
  }
  return response;
}

export async function createKfind() {
  const bytes = (url) => fetchResource(url).then(async (response) => new Uint8Array(await response.arrayBuffer()));
  const [fullPos, enrichedPredicates, component, predicateFrames] = await Promise.all([
    bytes(fullPosFileUrl),
    fetchResource(enrichedPredicatesFileUrl).then((response) => response.text()),
    bytes(componentResourceFileUrl),
    bytes(predicateFramesFileUrl),
  ]);
  const resources = { component, predicateFrames };
  return createSearchEngine(
    Kfind.withResources({ fullPos, enrichedPredicates }),
    (resource) => resources[resource],
    (resource) => { delete resources[resource]; },
  );
}
