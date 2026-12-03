import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";

const [mode, componentPath, framesPath, foreignPath] = process.argv.slice(2);
const moduleName =
  mode === "core" ? "@kfind/kfind/expert" : "@kfind/contextual";
const { Kfind, PredicateFrameResource } = await import(moduleName);
const require = createRequire(import.meta.url);
assert.equal(require(moduleName).Kfind, Kfind);

const bytes = readFileSync(componentPath);
const text = "🧪 아이가 귤을 먹고 사과를 먹었다.";
const engine = Kfind.withResources({ component: bytes });
const smart = engine.compile("먹다", { normalization: "canonical" });
const original = [text, text.normalize("NFD")];
const baseline = original.map((source) => smart.findAll(source));
assert.deepEqual(baseline[0].map(({ start, end }) => text.slice(start, end)), ["먹고", "먹었다"]);
if (mode !== "core") {
  const matcher = engine.compileContextual("먹다", { normalization: "canonical" });
  const spans = (hits) => hits.map(({ start, end }) => [start, end]);
  for (let index = 0; index < original.length; index++) {
    assert.deepEqual(spans(matcher.findAllWithSyntax(original[index])), spans(baseline[index]));
  }

  const nominal = engine.compileContextual("살다", { pos: "verb", normalization: "canonical" });
  const competition = "🧪 고단한 삶을 살았다.";
  for (const source of [competition, competition.normalize("NFD")]) {
    const detail = nominal.findAllWithSyntax(source);
    assert.deepEqual(detail.map(({ disposition }) => disposition), [
      "CompetingNominalAttribution",
      "Retain",
    ]);
    const kept = nominal.findAllSyntaxPrecision(source);
    assert.deepEqual(
      kept.map(({ start, end }) => source.slice(start, end).normalize("NFC")),
      ["살았다"],
    );
    assert.deepEqual(spans(nominal.findAllWithSyntax(source, true)), spans(kept));
    assert.deepEqual(spans(nominal.findAllSyntaxSummary(source, true)), spans(kept));
  }
  nominal.free();

  const frameBytes = readFileSync(framesPath);
  // A frame-mode call without a resource must report that missing input.
  assert.throws(() => matcher.findAll(text), /PredicateFrameResource is required/);
  const resource = new PredicateFrameResource(frameBytes);
  assert.deepEqual(spans(matcher.findAll(text, resource)), spans(baseline[0]));
  assert.deepEqual(spans(matcher.findAll(text, resource, true)), spans(baseline[0]));

  const frameCompetition = "🧪. 조선소가 새 화물선을 직접 건조했다.";
  const frameMatcher = engine.compileContextual("건조하다", { pos: "adjective", normalization: "canonical" });
  for (const source of [frameCompetition, frameCompetition.normalize("NFD")]) {
    const [hit] = frameMatcher.findAll(source, resource);
    assert.equal(hit.disposition, "CompetingArgumentAttribution");
    assert.equal(hit.construction.requirement, "ObservedObjectAttribution");
    assert.equal(hit.construction.support, "FrameAccusativePredicate");
    assert.equal(source.slice(...hit.construction.anchor).normalize("NFC"), "화물선을");
    assert.deepEqual(frameMatcher.findAllPrecision(source, resource), []);
    const [syntaxHit] = frameMatcher.findAllWithSyntax(source);
    assert.equal(syntaxHit.disposition, "Retain");
    assert.equal(syntaxHit.construction, undefined);
  }
  frameMatcher.free();

  // Change the format and then the source signature to exercise distinct decoder errors.
  const invalidFormat = Buffer.from(frameBytes);
  invalidFormat[4] ^= 1;
  assert.throws(() => new PredicateFrameResource(invalidFormat), /형식 버전/);
  const invalidSource = Buffer.from(frameBytes);
  invalidSource[6] ^= 1;
  assert.throws(() => new PredicateFrameResource(invalidSource), /한국어기초사전 SHA-256/);
  if (mode === "both") {
    const core = await import("@kfind/kfind/expert");
    const coreEngine = core.Kfind.withResources({ component: bytes });
    const coreMatcher = coreEngine.compile("먹다", { normalization: "canonical" });
    assert.deepEqual(original.map((source) => coreMatcher.findAll(source)), baseline);
    assert.throws(
      () => Kfind.prototype.compileContextual.call(coreEngine, "먹다", {}),
      /must belong to this kfind WASM instance/,
    );
    const foreign = await import(pathToFileURL(foreignPath));
    const foreignFrames = new foreign.PredicateFrameResource(frameBytes);
    assert.throws(() => matcher.findAll(text, foreignFrames), /must belong to this kfind WASM instance/);
    foreignFrames.free();
    coreMatcher.free();
    coreEngine.free();
  }
  resource.free();
  assert.throws(() => matcher.findAll(text, resource), /has been freed/);
  matcher.free();
  assert.throws(() => matcher.findAllWithSyntax(text), /has been freed/);
}
smart.free();
engine.free();
