import { readFile } from "node:fs/promises";
import { readFileSync } from "node:fs";
import { Kfind } from "./node/kfind.js";
import { componentResourceFileUrl, enrichedPredicatesFileUrl } from "./assets.js";
import { createSearchEngine } from "./search.js";

export * from "./node/kfind.js";
export { default } from "./node/kfind.js";

export async function createKfind() {
  const enrichedPredicates = await readFile(enrichedPredicatesFileUrl, "utf8");
  const engine = Kfind.withResources({ enrichedPredicates });
  function loadComponent() {
    engine.loadComponentResource(readFileSync(componentResourceFileUrl));
  }

  return createSearchEngine(engine, (options, operation) => {
    if (engine.componentResourceLoaded || options?.mode === "literal") {
      return operation();
    }
    // Broad queries may use optional component programs even when they can compile without them.
    if (options?.mode === "broad" || options?.fuzzy === true || options?.precise === true) {
      loadComponent();
      return operation();
    }
    try {
      return operation();
    } catch (error) {
      if (
        !(error instanceof Error) ||
        error.message !== "failed to compile query: component resource is required for this smart query"
      ) {
        throw error;
      }
      loadComponent();
      return operation();
    }
  });
}
