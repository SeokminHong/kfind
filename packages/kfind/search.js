export function createSearchEngine(engine, loadComponent) {
  return {
    compile(query, options) {
      return engine.compileSearch(query, options, loadComponent);
    },
    search(text, query, options) {
      return engine.search(text, query, options, loadComponent);
    },
    free() {
      engine.free();
    },
  };
}
