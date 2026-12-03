import { createKfind } from "@kfind/kfind";
import { Kfind, type CandidatePlan } from "@kfind/kfind/expert";
import {
  componentResourceFileUrl,
  enrichedPredicatesFileUrl,
  fullPosFileUrl,
  predicateFramesFileUrl,
} from "@kfind/kfind/assets";

async function get(url: URL) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`asset response ${response.status}`);
  return response;
}

const [fullPos, enriched, component] = await Promise.all([
  get(fullPosFileUrl),
  get(enrichedPredicatesFileUrl),
  get(componentResourceFileUrl),
]);
const engine = Kfind.withResources({
  fullPos: new Uint8Array(await fullPos.arrayBuffer()),
  enrichedPredicates: await enriched.text(),
  component: new Uint8Array(await component.arrayBuffer()),
});
try {
  if (!engine.fullPosLoaded || !engine.enrichedPredicatesLoaded || !engine.componentResourceLoaded) {
    throw new Error("incomplete resource profile");
  }
  const matcher = engine.compile("권한 확인하다");
  try {
    const plan: CandidatePlan = matcher.candidatePlan();
    const original = "🔎 사용자의 권한을 확인했습니다.";
    const result = matcher.findAllWithDiagnostics(original);
    const match = result.matches[0];
    if (plan.version !== 1 || !match || result.structuralVerificationIncomplete) {
      throw new Error("unexpected Smart search result");
    }
    const mark = document.createElement("mark");
    mark.textContent = original.slice(match.start, match.end);
    document.body.append(original.slice(0, match.start), mark, original.slice(match.end));
  } finally {
    matcher.free();
  }
} finally {
  engine.free();
}

const fetchAsset = globalThis.fetch;
const searchAssets = [fullPosFileUrl, enrichedPredicatesFileUrl, componentResourceFileUrl, predicateFramesFileUrl];
const requests = new Map<string, number>();
globalThis.fetch = (input, init) => {
  const href = input instanceof URL ? input.href : String(input);
  if (searchAssets.some((asset) => asset.href === href)) {
    requests.set(href, (requests.get(href) ?? 0) + 1);
  }
  return fetchAsset(input, init);
};
const search = await createKfind();
try {
  await search.search("🙂 literal", "literal", { mode: "literal" });
  if (requests.size !== 0) throw new Error("literal fetched morphology resources");
  const standard = await search.search("길을 걸었다.", "v:걷다", { mode: "exact" });
  const exactAssets = searchAssets.filter(({ href }) => requests.has(href));
  if (standard.matches.length !== 1 || exactAssets.length !== 2 ||
      !exactAssets.includes(fullPosFileUrl) || !exactAssets.includes(enrichedPredicatesFileUrl)) {
    throw new Error("unexpected Exact resource profile");
  }
  const source = "// 답이 아니**다면** 고친다.";
  const policies = { fuzzy: true, precise: true };
  const [prepared, { matches, progress }] = await Promise.all([
    search.compile("adj:아니다", policies),
    search.search(source, "adj:아니다", { ...policies, scope: "comments", limit: 1 }),
  ]);
  prepared.free();
  if (searchAssets.some(({ href }) => requests.get(href) !== 1)) {
    throw new Error("expected one request per installed resource");
  }
  const match = matches[0];
  if (!match?.recovered || progress.verification !== "complete" ||
      progress.enumeration !== "limited" || match.fragments?.length !== 2) {
    throw new Error("unexpected comment search result");
  }
  const paragraph = document.createElement("p");
  paragraph.textContent = match.fragments.map(({ start, end }) => source.slice(start, end)).join("");
  document.body.append(paragraph);
} finally {
  globalThis.fetch = fetchAsset;
  search.free();
}
