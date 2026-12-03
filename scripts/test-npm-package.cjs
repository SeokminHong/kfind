const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const [modulePath, declarationPath, componentPath, enrichedPath] =
  process.argv.slice(2);
if (!modulePath || !declarationPath || !componentPath || !enrichedPath) {
  throw new Error(
    "usage: test-npm-package.cjs MODULE_PATH DECLARATION_PATH COMPONENT_PATH ENRICHED_PATH",
  );
}

const { Kfind, structuredRegions } = require(path.resolve(modulePath));
const engine = new Kfind();
assert.equal(engine.fullPosLoaded, false);
assert.equal(engine.enrichedPredicatesLoaded, false);
assert.equal(engine.componentResourceLoaded, false);

const matcher = engine.compile("걷다");
const text = "😀 길을 걸어 갔다.";
const matches = matcher.findAll(text);

assert.equal(matches.length, 1);
assert.equal(text.slice(matches[0].start, matches[0].end), "걸어");
assert.deepEqual(matches[0].atoms[0].origins[0].rulePath, [
  "lexical.d-to-l",
  "ending.aoeo",
]);
assert.deepEqual(matcher.findAllLimit(text, 1), matches);
assert.throws(
  () => matcher.findAllLimit(text, 0),
  /match count exceeds limit 0/,
);
assert.throws(() => matcher.findAllLimit(text, -1), /maxMatches must be/);
assert.deepEqual(matcher.findAt(text, 0), matches[0]);
assert.deepEqual(matcher.findAt(text, 3), matches[0]);
assert.throws(() => matcher.findAt(text, 1), /surrogate pair/);
assert.equal(matcher.findAt(text, text.length), null);
assert.deepEqual(matcher.findAllWithDiagnostics(text), {
  matches,
  structuralVerificationIncomplete: false,
});

const formattedMatcher = engine.compile("v:검증하다");
const formatted = "😀 검증**했다**";
const [formattedMatch] = formattedMatcher.findAllStructured(
  formatted,
  "markdown",
).matches;
assert.deepEqual(formattedMatch.atoms[0].tokenFragments, [
  { start: 3, end: 5 },
  { start: 7, end: 9 },
]);
assert.deepEqual(
  formattedMatch.fragments,
  formattedMatch.atoms[0].tokenFragments,
);
assert.deepEqual(structuredRegions(formatted, "markdown"), [
  {
    text: "😀 검증했다",
    mappings: [
      {
        logical: { start: 0, end: 5 },
        source: { start: 0, end: 5 },
        verbatim: true,
      },
      {
        logical: { start: 5, end: 7 },
        source: { start: 7, end: 9 },
        verbatim: true,
      },
    ],
  },
]);
assert.throws(
  () => formattedMatcher.findAllStructured(formatted, "markdown", 0),
  /match count exceeds limit 0/,
);
formattedMatcher.free();

const literal = engine.compile("걸어", { literal: true });
assert.equal(literal.findAll("다시 걸어 보자.").length, 1);

const disjunction = engine.compile("lit:alpha|lit:beta");
assert.deepEqual(
  disjunction.findAll("beta then alpha").map(({ start, end }) => [start, end]),
  [
    [0, 4],
    [10, 15],
  ],
);
const grouped = engine.compile("(lit:alpha | lit:beta) lit:gamma", {
  maxGap: 1,
});
const groupedMatches = grouped.findAll("beta gamma");
const candidatePlan = grouped.candidatePlan();
assert.equal(candidatePlan.version, 1);
assert.ok(candidatePlan.root < candidatePlan.nodes.length);
function accepts(plan, body) {
  const values = [];
  for (const node of plan.nodes) {
    switch (node.kind) {
      case "all":
        values.push(true);
        break;
      case "none":
        values.push(false);
        break;
      case "contains":
        values.push(body.includes(node.text));
        break;
      case "and":
      case "or": {
        assert.ok(node.children.every((child) => child < values.length));
        const terms = node.children.map((child) => values[child]);
        values.push(node.kind === "and" ? terms.every(Boolean) : terms.some(Boolean));
        break;
      }
      default:
        assert.fail(`unknown candidate node ${node.kind}`);
    }
  }
  return values[plan.root];
}
assert.equal(accepts(candidatePlan, "beta gamma"), true);
assert.equal(accepts(candidatePlan, "alpha gamma"), true);
assert.equal(accepts(candidatePlan, "gamma beta"), true);
assert.deepEqual(grouped.findAll("gamma beta"), []);
assert.equal(accepts(candidatePlan, "beta delta"), false);
const canonical = engine.compile("lit:가", {
  boundary: "any",
  normalization: "canonical",
});
for (const body of ["😀 가", "😀 가"]) {
  assert.ok(accepts(canonical.candidatePlan(), body));
  const [hit] = canonical.findAll(body);
  assert.equal(hit.start, 3);
  assert.equal(body.slice(hit.start, hit.end), body.slice(3));
}
canonical.free();
assert.equal(groupedMatches.length, 1);
assert.deepEqual(groupedMatches[0].queryAtomIndices, [1, 2]);
assert.deepEqual(grouped.findAllLimit("beta gamma", 1), groupedMatches);
assert.deepEqual(grouped.findAt("beta gamma", 0), groupedMatches[0]);
assert.deepEqual(grouped.findAllWithDiagnostics("beta gamma").matches, groupedMatches);
assert.throws(() => engine.compile("(lit:alpha | )"), /invalid `\|` operand or parenthesis/);

assert.throws(() => engine.compile("", {}), /failed to compile query/);
assert.throws(
  () => engine.compile("걷다", { expand: "inflection", literal: true }),
  /literal conflicts with --expand/,
);
assert.throws(() => engine.compile("걷다", { unknown: true }), /unknown field/);
assert.throws(
  () => engine.compile("권한"),
  /component resource is required for this smart query/,
);

const componentResource = fs.readFileSync(componentPath);
const enrichedPredicates = fs.readFileSync(enrichedPath, "utf8");
engine.loadComponentResource(componentResource);
assert.equal(engine.componentResourceLoaded, true);

const fused = engine.compile("이다", { boundary: "any" });
assert.deepEqual(fused.candidatePlan().nodes, [{ kind: "all" }]);
const fusedBody = "😀 의사야.";
assert.ok(
  fused.findAll(fusedBody).some(hit => fusedBody.slice(hit.start, hit.end) === "의사야"),
);
fused.free();

assert.throws(() => new Kfind(new Uint8Array([0])), /failed to initialize/);
assert.throws(
  () => Kfind.withFullPos(new Uint8Array([0])),
  /failed to initialize/,
);
assert.throws(
  () => engine.loadComponentResource(new Uint8Array([0])),
  /failed to initialize/,
);
// Change a byte near the end of the payload so that its digest must include later batches.
const corruptedComponent = Buffer.from(componentResource);
const sectionLengthsOffset = 92;
const sectionDataOffset = 212;
const indexLength = Number(corruptedComponent.readBigUInt64LE(sectionLengthsOffset));
const payloadLength = Number(corruptedComponent.readBigUInt64LE(sectionLengthsOffset + 8));
corruptedComponent[sectionDataOffset + indexLength + payloadLength - 1] ^= 1;
assert.throws(
  () => engine.loadComponentResource(corruptedComponent),
  /section digest mismatch/,
);
assert.equal(engine.componentResourceLoaded, true);

assert.throws(
  () => Kfind.withResources({ unknown: true }),
  /invalid kfind resources: unknown field/,
);
assert.throws(
  () => Kfind.withResources({ component: "not bytes" }),
  /component.*Uint8Array/,
);
assert.throws(
  () => Kfind.withResources({ enrichedPredicates: new Uint8Array() }),
  /enrichedPredicates.*string/,
);
assert.throws(
  () => Kfind.withResources({ fullPos: new Uint8Array([0]) }),
  /failed to initialize/,
);
assert.throws(
  () =>
    Kfind.withResources({ enrichedPredicates: "lemma\tpos\ninvalid\tVV\n" }),
  /failed to initialize/,
);

const enriched = Kfind.withResources({ enrichedPredicates });
assert.equal(enriched.fullPosLoaded, false);
assert.equal(enriched.enrichedPredicatesLoaded, true);
assert.equal(enriched.componentResourceLoaded, false);
const enrichedMatch = enriched.compile("가깝다", { boundary: "any" });
assert.equal(enrichedMatch.findAll("더 가까워졌다").length, 1);
enrichedMatch.free();
enriched.free();

const bundled = Kfind.withResources({
  enrichedPredicates,
  component: componentResource,
});
assert.equal(bundled.enrichedPredicatesLoaded, true);
assert.equal(bundled.componentResourceLoaded, true);
bundled.free();

const componentMatch = engine.compile("권한");
assert.equal(componentMatch.findAll("사용자권한").length, 1);
componentMatch.free();
const sourceComponent = engine.compile("학교");
assert.equal(sourceComponent.findAll("대학교").length, 1);
sourceComponent.free();

const preloaded = new Kfind(componentResource);
assert.equal(preloaded.componentResourceLoaded, true);
preloaded.free();

const declarations = fs.readFileSync(declarationPath, "utf8");
assert.match(declarations, /interface CompileOptions/);
assert.match(declarations, /interface ResourceBundle/);
assert.match(
  declarations,
  /constructor\(component_resource\?: Uint8Array \| null\)/,
);
assert.match(
  declarations,
  /withFullPos\(full_pos: Uint8Array, component_resource\?: Uint8Array \| null\)/,
);
assert.match(declarations, /withResources\(resources: ResourceBundle\): Kfind/);
assert.match(
  declarations,
  /loadComponentResource\(component_resource: Uint8Array\): void/,
);
assert.match(declarations, /readonly componentResourceLoaded: boolean/);
assert.match(declarations, /readonly enrichedPredicatesLoaded: boolean/);
assert.match(
  declarations,
  /compile\(query: string, options\?: CompileOptions\): Matcher/,
);
assert.match(declarations, /findAll\(text: string\): readonly Match\[\]/);
assert.match(declarations, /candidatePlan\(\): CandidatePlan/);
assert.match(
  declarations,
  /findAllLimit\(text: string, max_matches: number\): readonly Match\[\]/,
);
assert.match(
  declarations,
  /findAt\(text: string, offset: number\): Match \| null/,
);
assert.match(
  declarations,
  /findAllWithDiagnostics\(text: string\): SearchResult/,
);

literal.free();
matcher.free();
engine.free();
