import type {
  Kfind as KfindEngine,
  ResourceBundle,
} from './generated-wasm/kfind';

import { siteAssetHref } from './app/site-build';
import fullPosUrl from './generated-wasm/full-pos.bin?url';
import kfindWasmUrl from './generated-wasm/kfind_bg.wasm?url';
import enrichedUrl from './generated-wasm/predicates.enriched.tsv?url';

export type { Kfind as KfindEngine } from './generated-wasm/kfind';
export type {
  Match,
  SearchQueryOptions,
  SourceOptions,
} from './generated-wasm/kfind';
type ComponentResourceEngine = Pick<
  KfindEngine,
  'loadComponentResource' | 'componentResourceLoaded'
>;

export enum ExpandMode {
  Literal = 'literal',
  Inflection = 'inflection',
  Derivation = 'derivation',
}

export enum BoundaryPolicy {
  Smart = 'smart',
  Token = 'token',
  Any = 'any',
}

export interface LoadedKfind {
  readonly engine: KfindEngine;
  readonly loadMilliseconds: number;
}

export interface LoadedComponentResource {
  readonly byteLength: number;
  readonly stored: boolean;
}

export interface RestoredComponentResource {
  readonly byteLength: number;
  readonly migrated: boolean;
}

declare const __KFIND_COMPONENT_RESOURCE_REVISION__: string;

const COMPONENT_RESOURCE_CACHE = 'kfind-component-resource-v1';
const COMPONENT_RESOURCE_URL = siteAssetHref('/api/component-resource');
let kfindModulePromise:
  Promise<typeof import('./generated-wasm/kfind.js')> | undefined;
let lexiconsPromise: Promise<ResourceBundle> | undefined;

export const componentResourceRevision = __KFIND_COMPONENT_RESOURCE_REVISION__;

export async function loadKfind(): Promise<LoadedKfind> {
  const startedAt = performance.now();

  return {
    engine: await createKfindEngine(),
    loadMilliseconds: performance.now() - startedAt,
  };
}

export async function createKfindEngine(): Promise<KfindEngine> {
  kfindModulePromise ??= import('./generated-wasm/kfind.js').then(
    async (module) => {
      await module.default({
        module_or_path: kfindWasmUrl,
      });
      return module;
    },
  );

  const [module, resources] = await Promise.all([
    kfindModulePromise,
    loadSearchLexicons(),
  ]);
  return module.Kfind.withResources(resources);
}

export async function loadSearchLexicons(): Promise<ResourceBundle> {
  lexiconsPromise ??= Promise.all([fetch(fullPosUrl), fetch(enrichedUrl)])
    .then(async ([fullPos, enriched]) => {
      if (!fullPos.ok || !enriched.ok) {
        throw new Error('Search lexicon download failed');
      }
      return {
        fullPos: new Uint8Array(await fullPos.arrayBuffer()),
        enrichedPredicates: await enriched.text(),
      };
    })
    .catch((error: unknown) => {
      lexiconsPromise = undefined;
      throw error;
    });
  return lexiconsPromise;
}

export async function loadComponentResource(
  engine: ComponentResourceEngine,
  signal?: AbortSignal,
): Promise<LoadedComponentResource> {
  const request = componentResourceRequest();
  const response = await fetch(request, { signal });

  if (!response.ok) {
    throw new Error(
      `component resource download failed: HTTP ${response.status}`,
    );
  }

  const cacheResponse = response.clone();
  const bytes = new Uint8Array(await response.arrayBuffer());
  engine.loadComponentResource(bytes);

  return {
    byteLength: bytes.byteLength,
    stored: await storeComponentResource(request, cacheResponse),
  };
}

export async function restoreComponentResource(
  engine: ComponentResourceEngine,
  signal?: AbortSignal,
): Promise<RestoredComponentResource | null> {
  if (!('caches' in globalThis)) {
    return null;
  }

  signal?.throwIfAborted();
  const cache = await globalThis.caches.open(COMPONENT_RESOURCE_CACHE);
  const currentRequest = componentResourceRequest();
  const cachedRequests = await componentResourceCacheCandidates(
    cache,
    currentRequest,
  );

  return restoreComponentResourceCandidate({
    cache,
    cachedRequests,
    currentRequest,
    engine,
    index: 0,
    signal,
  });
}

interface RestoreComponentResourceCandidateOptions {
  readonly cache: Cache;
  readonly cachedRequests: readonly Request[];
  readonly currentRequest: Request;
  readonly engine: ComponentResourceEngine;
  readonly index: number;
  readonly signal?: AbortSignal;
}

async function restoreComponentResourceCandidate({
  cache,
  cachedRequests,
  currentRequest,
  engine,
  index,
  signal,
}: RestoreComponentResourceCandidateOptions): Promise<RestoredComponentResource | null> {
  const cachedRequest = cachedRequests[index];

  if (cachedRequest === undefined) {
    return null;
  }

  const response = await cache.match(cachedRequest);

  if (response === undefined) {
    return restoreComponentResourceCandidate({
      cache,
      cachedRequests,
      currentRequest,
      engine,
      index: index + 1,
      signal,
    });
  }

  const migrationResponse = response.clone();
  const bytes = new Uint8Array(await response.arrayBuffer());
  signal?.throwIfAborted();

  try {
    engine.loadComponentResource(bytes);
  } catch {
    await cache.delete(cachedRequest);
    return restoreComponentResourceCandidate({
      cache,
      cachedRequests,
      currentRequest,
      engine,
      index: index + 1,
      signal,
    });
  }

  const migrated = cachedRequest.url !== currentRequest.url;

  if (migrated) {
    await cache.put(currentRequest, migrationResponse);
  }

  await deleteStaleComponentResources(cache, currentRequest);

  return { byteLength: bytes.byteLength, migrated };
}

function componentResourceRequest(): Request {
  const url = new URL(COMPONENT_RESOURCE_URL, globalThis.location.origin);
  url.searchParams.set('resource', componentResourceRevision);
  return new Request(url, { method: 'GET' });
}

async function componentResourceCacheCandidates(
  cache: Cache,
  currentRequest: Request,
): Promise<readonly Request[]> {
  const cachedRequests = await cache.keys();
  const compatibleRequests = cachedRequests.filter((request) => {
    const url = new URL(request.url);

    return (
      request.method === 'GET' &&
      url.origin === globalThis.location.origin &&
      url.pathname === COMPONENT_RESOURCE_URL
    );
  });

  return [
    ...compatibleRequests.filter(
      (request) => request.url === currentRequest.url,
    ),
    ...compatibleRequests.filter(
      (request) => request.url !== currentRequest.url,
    ),
  ];
}

async function deleteStaleComponentResources(
  cache: Cache,
  currentRequest: Request,
): Promise<void> {
  try {
    const cachedRequests = await cache.keys();
    await Promise.all(
      cachedRequests
        .filter((cachedRequest) => cachedRequest.url !== currentRequest.url)
        .map(async (cachedRequest) => cache.delete(cachedRequest)),
    );
  } catch {
    // The verified current entry remains usable when stale-entry cleanup fails.
  }
}

async function storeComponentResource(
  request: Request,
  response: Response,
): Promise<boolean> {
  if (!('caches' in globalThis)) {
    return false;
  }

  try {
    const cache = await globalThis.caches.open(COMPONENT_RESOURCE_CACHE);
    await cache.put(request, response);
    await deleteStaleComponentResources(cache, request);

    return true;
  } catch {
    return false;
  }
}
