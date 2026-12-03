export function createSearchEngine(engine, load, release) {
  const loadResource = (resource) => {
    const bytes = load(resource);
    requested.push(resource);
    return bytes;
  };
  const requested = [];
  function run(search) {
    if (!release) return search(load);
    requested.length = 0;
    const result = search(loadResource);
    for (const resource of requested) release(resource);
    return result;
  }
  return {
    compile(query, options) {
      return run((getResource) => engine.compileSearch(query, options, getResource));
    },
    search(text, query, options) {
      return run((getResource) => engine.search(text, query, options, getResource));
    },
    free() {
      engine.free();
    },
  };
}
