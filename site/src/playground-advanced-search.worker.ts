import type {
  AdvancedSearchRequest,
  AdvancedSearchResponse,
} from './playground-advanced-search';

import wasmUrl from './generated-wasm/advanced/kfind_bg.wasm?url';
import init, { Kfind } from './generated-wasm/advanced/kfind.js';
import frameUrl from './generated-wasm/advanced/krdict.kfpf?url';
import {
  loadComponentResource,
  loadSearchLexicons,
  restoreComponentResource,
} from './kfind-wasm';
import { SearchLoadingStep } from './playground-advanced-search';
import { PrecisionPolicy } from './playground-search-options';

declare const __KFIND_PREDICATE_FRAMES_SHA256__: string;

let wasmPromise: ReturnType<typeof init> | undefined;
let loadedEngine: { engine: Promise<Kfind>; useFrames: boolean } | undefined;

function reply(response: AdvancedSearchResponse): void {
  self.postMessage(response);
}

async function loadFrames(): Promise<Uint8Array> {
  const response = await fetch(frameUrl);
  if (!response.ok) {
    throw new Error(`Predicate Frames HTTP ${response.status}`);
  }
  const bytes = await response.arrayBuffer();
  const digest = await crypto.subtle.digest('SHA-256', bytes);
  const checksum = Array.from(new Uint8Array(digest), (byte) =>
    byte.toString(16).padStart(2, '0'),
  ).join('');
  if (checksum !== __KFIND_PREDICATE_FRAMES_SHA256__) {
    throw new Error('Predicate Frames checksum mismatch');
  }
  return new Uint8Array(bytes);
}

async function createEngine(id: number, useFrames: boolean): Promise<Kfind> {
  if (wasmPromise === undefined) {
    reply({ id, loading: SearchLoadingStep.Engine });
    wasmPromise = init({ module_or_path: wasmUrl }).catch((error: unknown) => {
      wasmPromise = undefined;
      throw error;
    });
  }
  const [, lexicons] = await Promise.all([wasmPromise, loadSearchLexicons()]);
  const engine = Kfind.withResources(lexicons);
  try {
    reply({ id, loading: SearchLoadingStep.Component });
    if ((await restoreComponentResource(engine)) === null) {
      await loadComponentResource(engine);
    }
    if (useFrames) {
      reply({ id, loading: SearchLoadingStep.Frame });
      engine.installSearchResource('predicateFrames', await loadFrames());
    }
    return engine;
  } catch (error) {
    engine.free();
    throw error;
  }
}

function isCurrentEngine(pending: Promise<Kfind>): boolean {
  return loadedEngine?.engine === pending;
}

async function search(request: AdvancedSearchRequest): Promise<void> {
  const { id, query, text, options, source, precision } = request;
  const useFrames = precision === PrecisionPolicy.Frame;
  if (loadedEngine?.useFrames !== useFrames) {
    const previous = loadedEngine?.engine;
    const pending = (async () => {
      const priorEngine = await previous;
      priorEngine?.free();
      return createEngine(id, useFrames);
    })().catch((error: unknown) => {
      if (isCurrentEngine(pending)) {
        loadedEngine = undefined;
      }
      throw error;
    });
    loadedEngine = { engine: pending, useFrames };
  }
  const pending = loadedEngine.engine;
  const engine = await pending;
  if (!isCurrentEngine(pending)) {
    return;
  }

  const startedAt = performance.now();
  const matcher = engine.compileSearch(query, options);
  try {
    reply({
      id,
      result: matcher.search(text, source),
      elapsedMilliseconds: performance.now() - startedAt,
    });
  } finally {
    matcher.free();
  }
}

self.addEventListener(
  'message',
  (event: MessageEvent<AdvancedSearchRequest>) => {
    void search(event.data).catch((error: unknown) => {
      reply({
        id: event.data.id,
        error: error instanceof Error ? error.message : String(error),
      });
    });
  },
);
