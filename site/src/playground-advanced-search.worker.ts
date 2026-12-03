import type {
  ContextualMatcher,
  RobustMatcher,
} from './generated-wasm/advanced/kfind';
import type {
  AdvancedSearchRequest,
  AdvancedSearchResponse,
} from './playground-advanced-search';

import wasmUrl from './generated-wasm/advanced/kfind_bg.wasm?url';
import init, {
  Kfind,
  PredicateFrameResource,
} from './generated-wasm/advanced/kfind.js';
import frameUrl from './generated-wasm/advanced/krdict.kfpf?url';
import {
  BoundaryPolicy,
  ExpandMode,
  loadComponentResource,
  restoreComponentResource,
} from './kfind-wasm';
import { SearchLoadingStep } from './playground-advanced-search';
import {
  PrecisionPolicy,
  RecoveryPolicy,
  ResultDetail,
} from './playground-search-options';

declare const __KFIND_PREDICATE_FRAMES_SHA256__: string;

let wasmPromise: ReturnType<typeof init> | undefined;
let componentEnginePromise: Promise<Kfind> | undefined;
let bareEngine: Kfind | undefined;
let framesPromise: Promise<PredicateFrameResource> | undefined;

function reply(response: AdvancedSearchResponse): void {
  self.postMessage(response);
}

async function loadFrames(): Promise<PredicateFrameResource> {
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
  return new PredicateFrameResource(new Uint8Array(bytes));
}

async function createComponentEngine(): Promise<Kfind> {
  const engine = new Kfind();
  try {
    if ((await restoreComponentResource(engine)) === null) {
      await loadComponentResource(engine);
    }
    return engine;
  } catch (error) {
    engine.free();
    throw error;
  }
}

async function loadEngine(id: number, needsComponent: boolean): Promise<Kfind> {
  if (wasmPromise === undefined) {
    reply({ id, loading: SearchLoadingStep.Engine });
    wasmPromise = init({ module_or_path: wasmUrl }).catch((error: unknown) => {
      wasmPromise = undefined;
      throw error;
    });
  }
  await wasmPromise;
  if (!needsComponent) {
    bareEngine ??= new Kfind();
    return bareEngine;
  }
  if (componentEnginePromise === undefined) {
    reply({ id, loading: SearchLoadingStep.Component });
    componentEnginePromise = createComponentEngine().catch((error: unknown) => {
      componentEnginePromise = undefined;
      throw error;
    });
  }
  return componentEnginePromise;
}

async function search(request: AdvancedSearchRequest): Promise<void> {
  const {
    id,
    query,
    text,
    options,
    precision,
    recovery,
    detail,
    componentEnabled,
  } = request;
  const contextual = precision !== PrecisionPolicy.Morphology;
  const needsComponent =
    contextual ||
    (recovery === RecoveryPolicy.Exploratory &&
      options.boundary === BoundaryPolicy.Smart &&
      options.expand !== ExpandMode.Literal) ||
    componentEnabled;
  const engine = await loadEngine(id, needsComponent);

  let frameResource: PredicateFrameResource | undefined;
  if (precision === PrecisionPolicy.Frame) {
    if (framesPromise === undefined) {
      reply({ id, loading: SearchLoadingStep.Frame });
      framesPromise = loadFrames().catch((error: unknown) => {
        framesPromise = undefined;
        throw error;
      });
    }
    frameResource = await framesPromise;
  }

  const startedAt = performance.now();
  if (recovery !== RecoveryPolicy.Off) {
    const matcher = engine.compileRobust(query, recovery, options);
    try {
      const detailed = detail === ResultDetail.Evidence;
      const result = contextual
        ? searchRobustPrecision(matcher, text, frameResource, detailed)
        : matcher.findAll(text, detailed);
      reply({
        id,
        matches: result.matches,
        evidence: detail === ResultDetail.Basic ? undefined : result,
        recoveryStatus: result.recoveryStatus,
        elapsedMilliseconds: performance.now() - startedAt,
      });
    } finally {
      matcher.free();
    }
    return;
  }

  const matcher = engine.compileContextual(query, options);
  try {
    if (detail === ResultDetail.Basic) {
      const matches =
        frameResource === undefined
          ? matcher.findAllSyntaxPrecision(text)
          : matcher.findAllPrecision(text, frameResource);
      reply({
        id,
        matches,
        evidence: undefined,
        elapsedMilliseconds: performance.now() - startedAt,
      });
      return;
    }
    const evidence =
      frameResource === undefined
        ? syntaxEvidence(matcher, text, detail)
        : frameEvidence(matcher, text, frameResource, detail);
    const matches = evidence.filter((hit) => hit.disposition === 'Retain');
    reply({
      id,
      matches,
      evidence,
      elapsedMilliseconds: performance.now() - startedAt,
    });
  } finally {
    matcher.free();
  }
}

function searchRobustPrecision(
  matcher: RobustMatcher,
  text: string,
  frameResource: PredicateFrameResource | undefined,
  detailed: boolean,
) {
  return frameResource === undefined
    ? matcher.findAllSyntaxPrecision(text, detailed)
    : matcher.findAllPrecision(text, frameResource, detailed);
}

function syntaxEvidence(
  matcher: ContextualMatcher,
  text: string,
  detail: ResultDetail,
) {
  return detail === ResultDetail.Summary
    ? matcher.findAllSyntaxSummary(text)
    : matcher.findAllWithSyntax(text);
}

function frameEvidence(
  matcher: ContextualMatcher,
  text: string,
  resource: PredicateFrameResource,
  detail: ResultDetail,
) {
  return detail === ResultDetail.Summary
    ? matcher.findAllSummary(text, resource)
    : matcher.findAll(text, resource);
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
