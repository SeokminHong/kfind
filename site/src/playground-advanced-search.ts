import type {
  Match,
  ScopedSearchResult,
  SearchProgress,
} from './generated-wasm/kfind';
import type { SearchQueryOptions, SourceOptions } from './kfind-wasm';
import type { SearchPolicies } from './playground-search-options';

export type PlaygroundMatch = Match;
export type RecoverySearchStatus = SearchProgress['verification'];

export interface AdvancedSearchRequest extends SearchPolicies {
  readonly id: number;
  readonly query: string;
  readonly text: string;
  readonly options: SearchQueryOptions;
  readonly source: SourceOptions;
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
      readonly result: ScopedSearchResult;
      readonly elapsedMilliseconds: number;
    }
  | { readonly id: number; readonly error: string };
