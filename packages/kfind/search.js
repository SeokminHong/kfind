export function createSearchEngine(engine, execute = (_options, operation) => operation()) {
  return {
    compile(query, options) {
      return execute(options, () => engine.compileSearch(query, options));
    },
    search(text, query, options) {
      return execute(options, () => engine.search(text, query, options));
    },
    free() {
      engine.free();
    },
  };
}
