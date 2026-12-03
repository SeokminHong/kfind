import type {
  KfindEngine,
  Match,
  SearchQueryOptions,
  SourceOptions,
} from './kfind-wasm';
import type {
  PlaygroundMatch,
  RecoverySearchStatus,
} from './playground-advanced-search';
import type {
  ComponentResourceMessages,
  ComponentResourceStatus,
} from './playground-component-resource';
import type { PlaygroundInput } from './playground-presets';

import { DocumentLocale, getDocumentTranslation } from './app/i18n';
import {
  BoundaryPolicy,
  createKfindEngine,
  ExpandMode,
  loadComponentResource,
  loadKfind,
  restoreComponentResource,
} from './kfind-wasm';
import { SearchLoadingStep } from './playground-advanced-search';
import {
  componentResourceMessages,
  ComponentResourceState,
  createInitialComponentResourceStatus,
} from './playground-component-resource';
import {
  PrecisionPolicy,
  RecoveryPolicy,
  ResultDetail,
  usesAdvancedSearch,
} from './playground-search-options';
import { createSearchWorker } from './playground-search-worker';

export {
  applyPlaygroundPreset,
  initialPlaygroundInput,
  playgroundPresetOptions,
  PlaygroundPresetName,
} from './playground-presets';
export type { PlaygroundInput } from './playground-presets';
export {
  ComponentResourceState,
  createInitialComponentResourceStatus,
} from './playground-component-resource';
export type { ComponentResourceStatus } from './playground-component-resource';

export enum PlaygroundState {
  Loading = 'loading',
  Ready = 'ready',
  Error = 'error',
}

export enum PlaygroundResultState {
  Loading = 'loading',
  Success = 'success',
  EmptyQuery = 'empty-query',
  Error = 'error',
}

export interface PlaygroundStatus {
  readonly message: string;
  readonly state: PlaygroundState;
}

export interface PlaygroundResult {
  readonly errorName?: string | undefined;
  readonly elapsedMilliseconds: number | null;
  readonly input: PlaygroundInput;
  readonly matches: readonly PlaygroundMatch[];
  readonly evidence?: unknown;
  readonly message: string;
  readonly state: PlaygroundResultState;
}

export interface PlaygroundController {
  readonly dispose: () => void;
  readonly scheduleRun: (input: PlaygroundInput) => void;
  readonly setComponentResourceEnabled: (enabled: boolean) => void;
}

interface PlaygroundCallbacks {
  readonly onResourceStatusChange: (status: ComponentResourceStatus) => void;
  readonly onResult: (result: PlaygroundResult) => void;
  readonly onStatusChange: (status: PlaygroundStatus) => void;
}

interface PlaygroundMessages extends ComponentResourceMessages {
  readonly directMatch: string;
  readonly emptyQuery: string;
  readonly initialStatus: string;
  readonly matchCount: (count: number) => string;
  readonly noMatches: string;
  readonly presentationLimit: string;
  readonly recoveryNotice: Readonly<
    Record<Exclude<RecoverySearchStatus, 'complete'>, string>
  >;
}

const SEARCH_DEBOUNCE_MILLISECONDS = 250;

const playgroundMessages: Readonly<Record<DocumentLocale, PlaygroundMessages>> =
  {
    [DocumentLocale.Korean]: {
      ...componentResourceMessages[DocumentLocale.Korean],
      directMatch: '직접 일치 검증 완료',
      emptyQuery: '검색 질의를 입력해 주세요.',
      initialStatus: 'WASM 엔진을 불러오는 중…',
      matchCount: (count) => `일치하는 span ${count}개를 찾았습니다.`,
      noMatches: '일치하는 span이 없습니다.',
      presentationLimit:
        'Markdown 표현 처리 한도에 도달해 원문 범위를 검색했습니다.',
      recoveryNotice: {
        partial: '일부 원문 또는 문맥 범위의 복구 검증을 완료하지 못했습니다.',
        unsupported:
          '이 질의와 옵션 조합에서는 탐색적 복구를 지원하지 않습니다.',
        'missing-resource': '복구 경계 검증에 필요한 성분 자원이 없습니다.',
        'verification-limit':
          '복구 계획 또는 분석 창이 검증 한도에 도달했습니다.',
        failed: '복구 탐색기를 초기화하지 못했습니다.',
      },
    },
    [DocumentLocale.English]: {
      ...componentResourceMessages[DocumentLocale.English],
      directMatch: 'Direct match verified',
      emptyQuery: 'Enter a query.',
      initialStatus: 'Loading the WASM engine…',
      matchCount: (count) =>
        `Found ${count.toLocaleString('en')} matching spans.`,
      noMatches: 'No matching spans.',
      presentationLimit:
        'The Markdown parsing budget was reached. Results cover the physical source.',
      recoveryNotice: {
        partial: 'Recovery could not verify some source or context windows.',
        unsupported:
          'Exploratory recovery does not support this query and option combination.',
        'missing-resource':
          'The component resource for recovery boundary checks is unavailable.',
        'verification-limit':
          'The recovery plan or an analysis window reached its verification limit.',
        failed: 'The recovery searcher could not initialize.',
      },
    },
  };

export function createInitialPlaygroundStatus(
  locale: DocumentLocale,
): PlaygroundStatus {
  return {
    state: PlaygroundState.Loading,
    message: playgroundMessages[locale].initialStatus,
  };
}

export function initializePlayground(
  initialInput: PlaygroundInput,
  callbacks: PlaygroundCallbacks,
  locale: DocumentLocale = DocumentLocale.Korean,
): PlaygroundController {
  const messages = playgroundMessages[locale];
  const initialStatus = createInitialPlaygroundStatus(locale);
  const initialResourceStatus = createInitialComponentResourceStatus(locale);
  const abortController = new AbortController();
  const { signal } = abortController;
  let engine: KfindEngine | undefined;
  let latestInput = initialInput;
  let pendingRun: ReturnType<typeof globalThis.setTimeout> | undefined;
  let resourceStatus = initialResourceStatus;
  let resourceCheckComplete = false;
  let automaticComponentLoad = true;
  let execution = 0;
  const advancedSearch = createSearchWorker();
  const translate = getDocumentTranslation(locale);
  const loadingMessages = {
    [SearchLoadingStep.Engine]: translate('playground.loading.engine'),
    [SearchLoadingStep.Component]: translate('playground.loading.component'),
    [SearchLoadingStep.Frame]: translate('playground.loading.frame'),
  };

  const replaceEngine = (replacement: KfindEngine): void => {
    engine = replacement;
  };

  const setResourceStatus = (status: ComponentResourceStatus): void => {
    resourceStatus = status;
    callbacks.onResourceStatusChange(status);
  };

  const inactiveResourceStatus = (): ComponentResourceStatus =>
    automaticComponentLoad
      ? {
          cached: resourceStatus.cached,
          enabled: false,
          state: ComponentResourceState.Idle,
          message: messages.resourceIdle,
        }
      : {
          cached: resourceStatus.cached,
          enabled: false,
          state: ComponentResourceState.Disabled,
          message: messages.resourceDisabled,
        };

  const execute = (): void => {
    if (engine === undefined || signal.aborted || !resourceCheckComplete) {
      return;
    }

    const input = latestInput;
    execution += 1;
    const run = execution;
    const query = input.query.trim();
    if (query !== '' && usesAdvancedSearch(input)) {
      try {
        advancedSearch.search(
          {
            query,
            text: input.text,
            precision: input.precision,
            recovery: input.recovery,
            detail: input.detail,
            options: readOptions(input),
            source: sourceOptions(input),
          },
          (response) => {
            if (signal.aborted || latestInput !== input || run !== execution) {
              return;
            }
            if ('error' in response) {
              callbacks.onResult(createErrorResult(input, response.error));
            } else if ('loading' in response) {
              callbacks.onResult({
                state: PlaygroundResultState.Loading,
                matches: [],
                elapsedMilliseconds: null,
                input,
                message: loadingMessages[response.loading],
              });
            } else {
              callbacks.onResult(
                searchResult(
                  input,
                  response.result.matches,
                  input.detail === ResultDetail.Basic
                    ? undefined
                    : response.result,
                  response.elapsedMilliseconds,
                  messages,
                  progressNotice(response.result.progress, messages),
                ),
              );
            }
          },
        );
      } catch (error) {
        callbacks.onResult(createErrorResult(input, readableError(error)));
      }
      return;
    }

    const result = executeSearch(engine, input, messages);

    if (
      result.errorName === 'MissingSearchResource' &&
      (resourceStatus.state === ComponentResourceState.Idle ||
        resourceStatus.state === ComponentResourceState.Loading)
    ) {
      callbacks.onResult({
        state: PlaygroundResultState.Loading,
        matches: [],
        elapsedMilliseconds: null,
        input,
        message: loadingMessages[SearchLoadingStep.Component],
      });
      if (resourceStatus.state === ComponentResourceState.Idle) {
        void enableComponentResource();
      }
      return;
    }

    if (
      result.state === PlaygroundResultState.Error &&
      result.errorName === 'MissingSearchResource' &&
      (resourceStatus.state === ComponentResourceState.Idle ||
        resourceStatus.state === ComponentResourceState.Disabled)
    ) {
      setResourceStatus({
        cached: resourceStatus.cached,
        enabled: false,
        state: ComponentResourceState.Needed,
        message: messages.resourceNeeded,
      });
    } else if (resourceStatus.state === ComponentResourceState.Needed) {
      setResourceStatus(inactiveResourceStatus());
    }

    callbacks.onResult(result);
  };

  const scheduleRun = (input: PlaygroundInput): void => {
    latestInput = input;
    advancedSearch.discardPending();
    globalThis.clearTimeout(pendingRun);

    if (engine === undefined) {
      return;
    }

    pendingRun = globalThis.setTimeout(execute, SEARCH_DEBOUNCE_MILLISECONDS);
  };

  callbacks.onStatusChange(initialStatus);
  callbacks.onResourceStatusChange(initialResourceStatus);

  void loadKfind()
    .then(async (loaded) => {
      if (signal.aborted) {
        loaded.engine.free();
        return;
      }

      engine = loaded.engine;
      callbacks.onStatusChange({
        state: PlaygroundState.Ready,
        message: `WASM · Full POS · ${loaded.loadMilliseconds.toFixed(0)} ms`,
      });

      try {
        const restoredResource = await restoreComponentResource(
          loaded.engine,
          signal,
        );

        if (isAborted(signal)) {
          return;
        }

        setResourceStatus(
          restoredResource === null
            ? inactiveResourceStatus()
            : {
                cached: true,
                enabled: true,
                state: ComponentResourceState.Ready,
                message: messages.resourceRestored(
                  restoredResource.byteLength,
                  restoredResource.migrated,
                ),
              },
        );
      } catch (error) {
        if (isAborted(signal)) {
          return;
        }

        setResourceStatus({
          cached: false,
          enabled: false,
          state: ComponentResourceState.Error,
          message: messages.resourceVerificationFailed(readableError(error)),
        });
      }

      resourceCheckComplete = true;
      execute();
    })
    .catch((error: unknown) => {
      if (signal.aborted) {
        return;
      }

      const message = readableError(error);
      callbacks.onStatusChange({ state: PlaygroundState.Error, message });
      callbacks.onResult(createErrorResult(latestInput, message));
    });

  const enableComponentResource = async (): Promise<void> => {
    const currentEngine = engine;

    if (currentEngine === undefined || currentEngine.componentResourceLoaded) {
      execute();
      return;
    }

    setResourceStatus({
      cached: resourceStatus.cached,
      enabled: true,
      state: ComponentResourceState.Loading,
      message: messages.resourceLoading,
    });
    let resourceCached = resourceStatus.cached;

    try {
      if (resourceCached) {
        const restoredResource = await restoreComponentResource(
          currentEngine,
          signal,
        );

        if (isAborted(signal)) {
          return;
        }

        if (restoredResource !== null) {
          setResourceStatus({
            cached: true,
            enabled: true,
            state: ComponentResourceState.Ready,
            message: messages.resourceRestored(
              restoredResource.byteLength,
              restoredResource.migrated,
            ),
          });
          execute();
          return;
        }

        resourceCached = false;
      }

      const loaded = await loadComponentResource(currentEngine, signal);

      if (isAborted(signal)) {
        return;
      }

      setResourceStatus({
        cached: loaded.stored,
        enabled: true,
        state: ComponentResourceState.Ready,
        message: messages.resourceStored(loaded.byteLength, loaded.stored),
      });
      execute();
    } catch (error) {
      if (isAborted(signal)) {
        return;
      }

      setResourceStatus({
        cached: resourceCached,
        enabled: false,
        state: ComponentResourceState.Error,
        message: readableError(error),
      });
      execute();
    }
  };

  const disableComponentResource = async (): Promise<void> => {
    const currentEngine = engine;

    if (currentEngine?.componentResourceLoaded !== true) {
      setResourceStatus(inactiveResourceStatus());
      execute();
      return;
    }

    globalThis.clearTimeout(pendingRun);
    resourceCheckComplete = false;
    setResourceStatus({
      cached: resourceStatus.cached,
      enabled: false,
      state: ComponentResourceState.Disabling,
      message: messages.resourceDisabling,
    });

    try {
      const replacementEngine = await createKfindEngine();

      if (isAborted(signal)) {
        replacementEngine.free();
        return;
      }

      replaceEngine(replacementEngine);
      currentEngine.free();
      setResourceStatus(inactiveResourceStatus());
    } catch (error) {
      if (isAborted(signal)) {
        return;
      }

      setResourceStatus({
        cached: resourceStatus.cached,
        enabled: true,
        state: ComponentResourceState.Error,
        message: messages.resourceDisableFailed(readableError(error)),
      });
    }

    resourceCheckComplete = true;
    execute();
  };

  return {
    dispose() {
      abortController.abort();
      advancedSearch.dispose();
      globalThis.clearTimeout(pendingRun);
      engine?.free();
    },
    setComponentResourceEnabled(enabled) {
      if (
        engine === undefined ||
        !resourceCheckComplete ||
        resourceStatus.enabled === enabled
      ) {
        return;
      }
      automaticComponentLoad = enabled;

      void (enabled ? enableComponentResource() : disableComponentResource());
    },
    scheduleRun,
  };
}

export function mergeMatchSpans(
  matches: readonly PlaygroundMatch[],
  textLength: number,
): ReadonlyArray<{ readonly start: number; readonly end: number }> {
  const sorted = matches
    .flatMap((match) => match.fragments ?? [match])
    .map((span) => ({
      start: Math.max(0, Math.min(textLength, span.start)),
      end: Math.max(0, Math.min(textLength, span.end)),
    }))
    .filter((span) => span.end > span.start)
    .sort((left, right) => {
      const startDifference = left.start - right.start;
      return startDifference === 0 ? left.end - right.end : startDifference;
    });
  const merged: Array<{ start: number; end: number }> = [];

  for (const span of sorted) {
    const previous = merged[merged.length - 1];

    if (previous !== undefined && span.start <= previous.end) {
      previous.end = Math.max(previous.end, span.end);
    } else {
      merged.push({ ...span });
    }
  }

  return merged;
}

export function formatProvenance(
  match: Match,
  locale: DocumentLocale = DocumentLocale.Korean,
): string {
  const paths = new Set<string>();

  for (const atom of match.atoms) {
    for (const origin of atom.origins ?? []) {
      paths.add(
        origin.rulePath.length === 0 ? 'direct' : origin.rulePath.join(' → '),
      );
    }
  }

  return paths.size === 0
    ? playgroundMessages[locale].directMatch
    : [...paths].join(' · ');
}

const morphologyRuleNotations: Readonly<Record<string, string>> = {
  'contraction.ha-past': '하+였→했',
  'contraction.ha-yeo': '하여→해',
  'contraction.i-eo': '이+어→여',
  'contraction.o-a': '오+아→와',
  'contraction.oe-eo': '되+어→돼',
  'contraction.u-eo': '우+어→워',
  'contraction.yeo-eo': '여+어→여',
  'ending.adverbial-ge': '-게',
  'ending.aoeo': '-아/어',
  'ending.conditional': '-(으)면',
  'ending.connective-go': '-고',
  'ending.connective-ji': '-지',
  'ending.connective-jiman': '-지만',
  'ending.final-da': '-다',
  'ending.future-adnominal': '-(으)ㄹ',
  'ending.honorific': '-(으)시-',
  'ending.nominalizer': '-(으)ㅁ',
  'ending.nominalizer-gi': '-기',
  'ending.past': '-았/었-',
  'ending.past-adnominal': '-(으)ㄴ',
  'ending.polite-yo': '-요',
  'ending.present-adnominal': '-는',
  'lexical.b-to-wa': 'ㅂ→와',
  'lexical.b-to-wo': 'ㅂ→워',
  'lexical.copula': '이다',
  'lexical.d-to-l': 'ㄷ→ㄹ',
  'lexical.drop-h': 'ㅎ 탈락',
  'lexical.drop-s': 'ㅅ 탈락',
  'lexical.ha': '하→해',
  'lexical.reo': '러 불규칙',
  'lexical.reu-double-l': '르→ㄹㄹ',
  'lexical.suppletive': '보충형',
  'lexical.u-to-eo': '우→워',
};

export function formatMorphologyAnalysis(
  match: Match,
  locale: DocumentLocale = DocumentLocale.Korean,
): string {
  const analyses = match.atoms.flatMap((atom) =>
    (atom.origins ?? []).map((origin) => {
      const notations = [
        ...new Set(
          origin.rulePath
            .map((ruleId) => morphologyRuleNotation(ruleId, locale))
            .filter((notation) => notation !== undefined),
        ),
      ];

      return origin.lemma === undefined || notations.length === 0
        ? undefined
        : [origin.lemma, ...notations].join(' + ');
    }),
  );

  const formatted = [
    ...new Set(analyses.filter((analysis) => analysis !== undefined)),
  ].join(' / ');
  return formatted.length === 0
    ? playgroundMessages[locale].directMatch
    : formatted;
}

function morphologyRuleNotation(
  ruleId: string,
  locale: DocumentLocale,
): string | undefined {
  if (ruleId === 'lexical.regular' || ruleId === 'lexical.surface-only') {
    return undefined;
  }

  const notation = morphologyRuleNotations[ruleId];
  if (notation !== undefined) {
    return notation;
  }

  const category = ruleId.split('.', 1)[0];
  const categoryLabels =
    locale === DocumentLocale.Korean
      ? {
          contraction: '축약',
          derivation: '파생',
          ending: '어미',
          lexical: '어간 변이',
          particle: '조사',
        }
      : {
          contraction: 'contraction',
          derivation: 'derivation',
          ending: 'ending',
          lexical: 'stem alternation',
          particle: 'particle',
        };

  return categoryLabels[category as keyof typeof categoryLabels];
}

function executeSearch(
  engine: KfindEngine,
  input: PlaygroundInput,
  messages: PlaygroundMessages,
): PlaygroundResult {
  const query =
    input.expand === ExpandMode.Literal ? input.query : input.query.trim();

  if (query.length === 0) {
    return {
      state: PlaygroundResultState.EmptyQuery,
      input,
      matches: [],
      elapsedMilliseconds: null,
      message: messages.emptyQuery,
    };
  }

  try {
    const startedAt = performance.now();
    const found = engine.search(input.text, query, {
      ...readOptions(input),
      ...sourceOptions(input),
    });
    return searchResult(
      input,
      found.matches,
      input.detail === ResultDetail.Basic ? undefined : found,
      performance.now() - startedAt,
      messages,
      progressNotice(found.progress, messages),
    );
  } catch (error) {
    return createErrorResult(
      input,
      readableError(error),
      error instanceof Error ? error.name : undefined,
    );
  }
}

function progressNotice(
  progress: {
    presentationLimited: boolean;
    verification: RecoverySearchStatus;
  },
  messages: PlaygroundMessages,
): string | undefined {
  const verification =
    progress.verification === 'complete'
      ? undefined
      : messages.recoveryNotice[progress.verification];
  if (progress.presentationLimited) {
    return verification === undefined
      ? messages.presentationLimit
      : `${messages.presentationLimit} ${verification}`;
  }
  return verification;
}

function searchResult(
  input: PlaygroundInput,
  matches: readonly PlaygroundMatch[],
  evidence: unknown,
  elapsedMilliseconds: number,
  messages: PlaygroundMessages,
  notice?: string,
): PlaygroundResult {
  const summary =
    matches.length === 0
      ? messages.noMatches
      : messages.matchCount(matches.length);
  return {
    state: PlaygroundResultState.Success,
    input,
    matches,
    evidence,
    elapsedMilliseconds,
    message: notice === undefined ? summary : `${summary} ${notice}`,
  };
}

function createErrorResult(
  input: PlaygroundInput,
  message: string,
  errorName?: string,
): PlaygroundResult {
  return {
    state: PlaygroundResultState.Error,
    errorName,
    input,
    matches: [],
    elapsedMilliseconds: null,
    message,
  };
}

function readOptions(input: PlaygroundInput): SearchQueryOptions {
  const parsedMaxGap = Number.parseInt(input.maxGap, 10);
  const fuzzy = input.recovery === RecoveryPolicy.Exploratory;
  const precise = input.precision !== PrecisionPolicy.Morphology;
  if (input.expand === ExpandMode.Literal) {
    return { mode: 'literal', fuzzy, precise };
  }
  const modes = {
    [BoundaryPolicy.Smart]: 'smart',
    [BoundaryPolicy.Token]: 'exact',
    [BoundaryPolicy.Any]: 'broad',
  } satisfies Record<BoundaryPolicy, SearchQueryOptions['mode']>;
  return {
    mode: modes[input.boundary],
    derived: input.expand === ExpandMode.Derivation,
    maxGap: Number.isNaN(parsedMaxGap) ? 0 : Math.max(0, parsedMaxGap),
    fuzzy,
    precise,
  };
}

function sourceOptions(input: PlaygroundInput): SourceOptions {
  return {
    scope: input.scope,
    details: input.detail === ResultDetail.Evidence,
  };
}

function readableError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function isAborted(signal: AbortSignal): boolean {
  return signal.aborted;
}
