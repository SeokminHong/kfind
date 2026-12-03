import type {
  ScopedSearchResult,
  SearchMatcher,
  SearchOptions,
  SearchQueryOptions,
} from "./generated/kfind.js";

export type {
  Match,
  MatchAtom,
  MatchOrigin,
  MatchPrecision,
  MatchRecovery,
  PrecisionAlternative,
  ScopedSearchResult,
  SearchMatcher,
  SearchOptions,
  SearchProgress,
  SearchQueryOptions,
  SourceOptions,
  Span,
} from "./generated/kfind.js";

export interface SearchEngine {
  compile(query: string, options?: SearchQueryOptions): Promise<SearchMatcher>;
  search(text: string, query: string, options?: SearchOptions): Promise<ScopedSearchResult>;
  free(): void;
}

export declare function createKfind(): Promise<SearchEngine>;
