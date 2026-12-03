import { Kfind, SearchPreparation } from "./generated/kfind.js";
import {
  componentResourceFileUrl,
  enrichedPredicatesFileUrl,
  fullPosFileUrl,
  predicateFramesFileUrl,
} from "./assets.js";
import { createSearchEngine } from "./search.js";

async function fetchResource(url) {
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`kfind resource ${url.pathname}: HTTP ${response.status}`);
  }
  return response;
}

export async function createKfind() {
  const urls = {
    fullPos: fullPosFileUrl,
    enrichedPredicates: enrichedPredicatesFileUrl,
    component: componentResourceFileUrl,
    predicateFrames: predicateFramesFileUrl,
  };
  return createSearchEngine(new Kfind(), SearchPreparation, async (resource) => {
    const response = await fetchResource(urls[resource]);
    return new Uint8Array(await response.arrayBuffer());
  });
}
