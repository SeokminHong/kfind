import { Kfind } from "./generated/kfind.js";
import { componentResourceFileUrl, enrichedPredicatesFileUrl } from "./assets.js";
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
  const [component, enrichedPredicates] = await Promise.all([
    fetchResource(componentResourceFileUrl).then((response) => response.arrayBuffer()),
    fetchResource(enrichedPredicatesFileUrl).then((response) => response.text()),
  ]);
  return createSearchEngine(Kfind.withResources({
    component: new Uint8Array(component),
    enrichedPredicates,
  }));
}
