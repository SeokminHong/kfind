const bindings = require("./node/kfind.js");
const { guardBindings } = require("./ownership.cjs");

guardBindings(bindings);
exports.ContextualMatcher = bindings.ContextualMatcher;
exports.Kfind = bindings.Kfind;
exports.Matcher = bindings.Matcher;
exports.PredicateFrameResource = bindings.PredicateFrameResource;
