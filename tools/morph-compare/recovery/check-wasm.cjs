const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const [modulePath, componentPath, framePath] = process.argv.slice(2);
const { Kfind, PredicateFrameResource } = require(path.resolve(modulePath));
const engine = new Kfind(fs.readFileSync(componentPath));
const nfc = engine.compileRobust("학교", "exploratory", { pos: "noun" });
const canonical = engine.compileRobust("학교", "exploratory", {
  pos: "noun",
  normalization: "canonical",
});

for (const normalization of ["NFC", "NFD"]) {
  const clean = "학교".normalize(normalization);
  const noisy = "학 교".normalize(normalization);
  const text = `🙂 ${clean} ${noisy}`;
  const report = canonical.findAll(text, true);
  assert.deepEqual(
    report.matches.map(({ start, end }) => text.slice(start, end)),
    [clean, noisy],
  );
  assert.equal(report.matches[0].recovery, undefined);
  const evidence = report.matches[1].recovery;
  assert.equal(text.slice(evidence.rawEdit.start, evidence.rawEdit.end), " ");
  assert.equal(
    evidence.analysisInput.slice(evidence.analysisMatch.start, evidence.analysisMatch.end),
    "학교",
  );
  assert.equal(evidence.origins[0].lemma, "학교");
  assert.equal(text.slice(evidence.atoms[0].rawCore.start, evidence.atoms[0].rawCore.end), noisy);
  assert.equal(canonical.findAll(text).matches[1].recovery, undefined);
  if (normalization === "NFD") {
    assert.deepEqual(nfc.findAll(text).matches, []);
  }

  const noun = "학교에서".normalize(normalization);
  const withJamo = noun + "ㄱ";
  const jamoText = `🙂 ${withJamo} 다음`;
  const recovered = canonical.findAll(jamoText, true).matches.find(({ recovery }) =>
    recovery?.ruleId === "hangul-typo.remove-jamo");
  assert.ok(recovered);
  assert.equal(jamoText.slice(recovered.start, recovered.end), withJamo);
  assert.equal(jamoText.slice(recovered.recovery.rawEdit.start, recovered.recovery.rawEdit.end), "ㄱ");
  assert.equal(
    jamoText.slice(recovered.recovery.atoms[0].rawCore.start, recovered.recovery.atoms[0].rawCore.end),
    clean,
  );
  assert.equal(recovered.recovery.analysisInput, "학교에서");

  const lostCoda = "학교르".normalize(normalization);
  const codaText = `🙂 ${lostCoda} 찾았다`;
  const coda = canonical.findAll(codaText, true).matches.find(
    ({ recovery }) => recovery?.ruleId === "hangul-typo.insert-jamo");
  assert.ok(coda);
  assert.equal(codaText.slice(coda.start, coda.end), lostCoda);
  assert.equal(codaText.slice(coda.recovery.rawEdit.start, coda.recovery.rawEdit.end), "르".normalize(normalization));
  assert.equal(coda.recovery.analysisInput, "학교를");

  if (PredicateFrameResource) {
    const recoveredSyntax = canonical.findAllSyntaxPrecision(jamoText, true).matches
      .find(({ recovery }) => recovery?.ruleId === "hangul-typo.remove-jamo");
    assert.ok(recoveredSyntax);
    assert.equal(jamoText.slice(recoveredSyntax.start, recoveredSyntax.end), withJamo);
  }
}

if (PredicateFrameResource) {
  const frames = new PredicateFrameResource(fs.readFileSync(framePath));
  const options = { pos: "adjective" };
  const predicate = engine.compileRobust("아니다", "exploratory", options);
  const text = "🙂 답이 아니다면 고친다.";
  for (let run = 0; run < 2; run += 1) {
    const syntax = predicate.findAllSyntaxPrecision(text, true).matches[0];
    const frame = predicate.findAllPrecision(text, frames, true).matches[0];
    assert.equal(text.slice(frame.start, frame.end), "아니다면");
    assert.equal(frame.recovery.verification, "FramePrecision");
    assert.equal(syntax.recovery.verification, "SyntaxPrecision");
  }
  frames.free();
  predicate.free();
}

nfc.free();
canonical.free();
engine.free();
console.log("UTF-16 원문 슬라이스와 복구 근거 일치");
