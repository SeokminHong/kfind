const noisy = "/// 🙂 답이 아니**다면** 고친다.";
const walked = "길을 걸었다. 다시 걸었다.";
export const workloads = [
  ["literal", "🙂 걸었다 " + "걸었다".normalize("NFD"), "걸었다", { mode: "literal" }, { scope: "raw" }],
  ["exact-normalization", walked + " " + walked.normalize("NFD"), "v:걷다", { mode: "exact" }, { scope: "raw" }],
  ["broad", "울 아이가 먼저 나왔다. 울 것 같다. 울타리를 고쳤다.", "pro:우리", { mode: "broad" }, { scope: "raw" }],
  ["smart", "매우 빠르다. 매우 친절하다.", "매우", {}, { scope: "raw" }],
  ["derived", "문제를 분석했다. 자료를 분석했다.", "n:분석", { derived: true }, { scope: "raw" }],
  ["auto-phrase", "/// **사용자**의 입력을\n/// 검증**했다**.\n",
    "n:사용자 v:검증하다", {}, { scope: "auto", extension: "rs" }],
  ["structured-phrase", "**사용자**의 입력을 *검증*한다.",
    "n:사용자 v:검증하다", {}, { scope: "text" }],
  ["alternative", "권한을 검증했다. 역할을 걸었다.",
    "(n:권한 | n:역할) (v:검증하다 | v:걷다)", { precise: true }, { scope: "raw" }],
  ["recovery", noisy, "adj:아니다", { fuzzy: true }, { scope: "comments" }],
  ["recovery-frames", noisy, "adj:아니다", { fuzzy: true, precise: true }, { scope: "comments", details: true }],
  ["exact-recovery-frames", "답이 아니다면 고친다. " + "답이 아니다면 고친다.".normalize("NFD"),
    "adj:아니다", { mode: "exact", fuzzy: true, precise: true }, { scope: "raw" }],
];

function equal(left, right, message) {
  if (JSON.stringify(left) !== JSON.stringify(right)) throw new Error(message);
}

export async function exercise(createKfind) {
  const initial = performance.now();
  const warmed = await createKfind();
  const initialize = performance.now() - initial;
  const outcomes = {};
  try {
    warmed.search("매우 빠르다.", "adv:매우");
    warmed.search(noisy, "adj:아니다", { fuzzy: true, precise: true, scope: "comments" });
    for (const [name, text, query, policy, source] of workloads) {
      const engine = await createKfind();
      const planning = performance.now();
      const matcher = engine.compile(query, policy);
      const firstCompile = performance.now() - planning;
      try {
        const first = performance.now();
        const result = matcher.search(text, source);
        const search = performance.now() - first;
        if (result.matches.length === 0) throw new Error(`No matches for ${name}`);
        equal(matcher.search(text, source), result, `Prepared matcher: ${name}`);
        equal(warmed.search(text, query, { ...policy, ...source }), result, `Warm engine: ${name}`);
        const compiled = performance.now();
        const recompiled = engine.compile(query, policy);
        const compile = performance.now() - compiled;
        try {
          equal(recompiled.search(text, source), result, `Recompile: ${name}`);
        } finally {
          recompiled.free();
        }
        const visited = [];
        const progress = matcher.visitMatches(text, (match) => { visited.push(match); }, source);
        equal({ matches: visited, progress }, result, `Visit: ${name}`);
        const firstResult = matcher.searchFirst(text, source);
        equal(firstResult.matches, result.matches.slice(0, 1), `First: ${name}`);
        equal(matcher.search(text, { ...source, limit: 1 }), firstResult, `Limited: ${name}`);
        const repeats = [];
        for (let iteration = 0; iteration < 1200; iteration += 1) {
          const started = performance.now();
          matcher.search(text, source);
          repeats.push(performance.now() - started);
        }
        repeats.sort((left, right) => left - right);
        outcomes[name] = { result, search, compile, firstCompile,
          repeated: [0.5, 0.95, 0.99].map((quantile) => repeats[Math.ceil(repeats.length * quantile) - 1]) };
      } finally {
        matcher.free();
        engine.free();
      }
    }
  } finally {
    warmed.free();
  }
  return { initialize, outcomes };
}
