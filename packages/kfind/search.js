export function createSearchEngine(engine) {
  return {
    compile(query, options) {
      return engine.compileSearch(query, options);
    },
    search(text, query, options) {
      return engine.search(text, query, options);
    },
    free() {
      engine.free();
    },
  };
}
