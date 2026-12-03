import { readFile } from "node:fs/promises";
import { Kfind, SearchPreparation } from "./node/kfind.js";
import {
  componentResourceFileUrl,
  enrichedPredicatesFileUrl,
  fullPosFileUrl,
  predicateFramesFileUrl,
} from "./assets.js";
import { createSearchEngine } from "./search.js";

export async function createKfind() {
  const urls = {
    fullPos: fullPosFileUrl,
    enrichedPredicates: enrichedPredicatesFileUrl,
    component: componentResourceFileUrl,
    predicateFrames: predicateFramesFileUrl,
  };
  return createSearchEngine(new Kfind(), SearchPreparation, (resource) => readFile(urls[resource]));
}
