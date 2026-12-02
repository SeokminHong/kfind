import * as bindings from "./generated/kfind.js";
import { guardBindings } from "./ownership.cjs";

guardBindings(bindings);
export { ContextualMatcher, Kfind, Matcher, PredicateFrameResource } from "./generated/kfind.js";
