import { createKfind } from "@kfind/kfind";
import { Kfind, type CandidatePlan } from "@kfind/kfind/expert";
import {
  componentResourceFileUrl,
  enrichedPredicatesFileUrl,
  fullPosFileUrl,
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

const search = await createKfind();
try {
  const source = "// 답이 아니**다면** 고친다.";
  const { matches, progress } = search.search(source, "adj:아니다", {
    scope: "comments",
    fuzzy: true,
    precise: true,
    limit: 1,
  });
  const match = matches[0];
  if (!match?.recovered || progress.verification !== "complete" ||
      progress.enumeration !== "limited" || match.fragments?.length !== 2) {
    throw new Error("unexpected comment search result");
  }
  const paragraph = document.createElement("p");
  paragraph.textContent = match.fragments.map(({ start, end }) => source.slice(start, end)).join("");
  document.body.append(paragraph);
} finally {
  search.free();
}
