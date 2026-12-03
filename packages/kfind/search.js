export function createSearchEngine(engine, SearchPreparation, load) {
  const resources = new Map();
  let closed = false;

  function checkOpen() {
    if (closed) throw new Error("kfind search engine has been freed");
  }

  function install(resource) {
    const existing = resources.get(resource);
    if (existing) return existing;
    const request = Promise.resolve()
      .then(() => load(resource))
      .then((bytes) => {
        checkOpen();
        engine.installSearchResource(resource, bytes);
      })
      .catch((error) => {
        resources.delete(resource);
        throw error;
      });
    resources.set(resource, request);
    return request;
  }

  async function prepare(query, options, includeSource) {
    checkOpen();
    const preparation = new SearchPreparation(query, options, includeSource);
    try {
      if (preparation.needsLexicon) {
        await Promise.all([install("fullPos"), install("enrichedPredicates")]);
      }
      checkOpen();
      const required = preparation.plan(engine);
      if (required.length > 0) await Promise.all(required.map(install));
      return preparation;
    } catch (error) {
      preparation.free();
      throw error;
    }
  }

  async function run(query, options, includeSource, execute) {
    const preparation = await prepare(query, options, includeSource);
    if (closed) {
      preparation.free();
      checkOpen();
    }
    return execute(preparation);
  }

  return {
    compile(query, options) {
      return run(query, options, false, (preparation) => preparation.compile(engine));
    },
    search(text, query, options) {
      return run(query, options, true, (preparation) => preparation.search(engine, text));
    },
    free() {
      if (!closed) {
        closed = true;
        resources.clear();
        engine.free();
      }
    },
  };
}
