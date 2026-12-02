function assertOwned(object, Class) {
  if (!(object instanceof Class)) {
    throw new TypeError(`${Class.name} must belong to this kfind WASM instance`);
  }
  if (!object.__wbg_ptr) {
    throw new TypeError(`${Class.name} has been freed`);
  }
}

exports.guardBindings = function guardBindings(bindings) {
  const { ContextualMatcher, Kfind, Matcher, PredicateFrameResource } = bindings;
  const frameMethods = new Set(["findAll", "findAllSummary", "findAllPrecision"]);
  for (const Class of [Kfind, Matcher, ContextualMatcher, PredicateFrameResource]) {
    const prototype = Class.prototype;
    for (const [name, descriptor] of Object.entries(Object.getOwnPropertyDescriptors(prototype))) {
      if (name === "constructor" || name.startsWith("__")) continue;
      const method = descriptor.value;
      const getter = descriptor.get;
      if (typeof method === "function") {
        descriptor.value = function (...args) {
          assertOwned(this, Class);
          if (Class === ContextualMatcher && frameMethods.has(name)) {
            if (args[1] == null) {
              throw new TypeError("PredicateFrameResource is required for frame evidence");
            }
            assertOwned(args[1], PredicateFrameResource);
          }
          return Reflect.apply(method, this, args);
        };
      } else if (getter) {
        descriptor.get = function () {
          assertOwned(this, Class);
          return getter.call(this);
        };
      }
      Object.defineProperty(prototype, name, descriptor);
    }
    if (Symbol.dispose) prototype[Symbol.dispose] = prototype.free;
  }
};
