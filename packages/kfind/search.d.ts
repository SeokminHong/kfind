import type {
  Matcher,
  ScopedSearchResult,
  SearchOptions,
  SearchQueryOptions,
} from "./generated/kfind.js";

export * from "./generated/kfind.js";

export interface SearchEngine {
  compile(query: string, options?: SearchQueryOptions): Matcher;
  search(text: string, query: string, options?: SearchOptions): ScopedSearchResult;
  free(): void;
}

export declare function createKfind(): Promise<SearchEngine>;
