import type {
  ContextualHit,
  ContextualSummary,
  Match,
  RobustMatch,
  RobustSearchResult,
} from './generated-wasm/advanced/kfind';
import type { CompileOptions } from './kfind-wasm';
import type { SearchPolicies } from './playground-search-options';

export type PlaygroundMatch = Match | ContextualHit | RobustMatch;
export type RecoverySearchStatus = RobustSearchResult['recoveryStatus'];

export interface AdvancedSearchRequest extends SearchPolicies {
  readonly id: number;
  readonly query: string;
  readonly text: string;
  readonly options: CompileOptions;
  readonly componentEnabled: boolean;
}

export enum SearchLoadingStep {
  Engine = 'engine',
  Component = 'component',
  Frame = 'frame',
}

export type AdvancedSearchResponse =
  | { readonly id: number; readonly loading: SearchLoadingStep }
  | {
      readonly id: number;
      readonly matches: readonly PlaygroundMatch[];
      readonly evidence:
        readonly ContextualSummary[] | RobustSearchResult | undefined;
      readonly recoveryStatus?: RecoverySearchStatus;
      readonly elapsedMilliseconds: number;
    }
  | { readonly id: number; readonly error: string };
