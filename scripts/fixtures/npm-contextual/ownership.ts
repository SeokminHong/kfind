import type { Kfind as CoreEngine, Matcher as CoreMatcher } from "@kfind/kfind/expert";
import type { Kfind as ContextualEngine, Matcher as ContextualMatcher } from "@kfind/contextual";

type Incompatible<A, B> = A extends B ? false : true;
type Assert<T extends true> = T;

type CoreEngineIsIsolated = Assert<Incompatible<CoreEngine, ContextualEngine>>;
type ContextualEngineIsIsolated = Assert<Incompatible<ContextualEngine, CoreEngine>>;
type CoreMatcherIsIsolated = Assert<Incompatible<CoreMatcher, ContextualMatcher>>;
type ContextualMatcherIsIsolated = Assert<Incompatible<ContextualMatcher, CoreMatcher>>;
