import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const pkg = process.argv[2];
assert(pkg, "usage: node locality.mjs NODE_PACKAGE");
const { createKfind } = await import(pathToFileURL(resolve(pkg, "node.js")));
const engine = await createKfind();
const examples = [
  ["n:사용자", "사용자가 접근했다."],
  ["n:권한", "권한을 얻었다."],
  ["n:입력", "입력을 받았다."],
  ["v:검증하다", "자료를 검증했다."],
  ["v:저장하다", "설정을 저장했다."],
  ["n:사용자 v:검증하다", "사용자가 입력을 검증했다."],
  ["n:설정 v:저장하다", "설정을 파일에 저장했다."],
  ["n:결과 v:확인하다", "결과를 확인했다."],
  ["(n:사용자|n:개발자) v:검증하다", "개발자가 입력을 검증했다."],
  ["n:권한 v:확인하다", "권한을 확인했다."],
];
const prefixes = ["", "다른 설명입니다.\n\n", "# 소개\n\n", "> 바깥 인용\n\n",
  "`앞의 코드`\n\n", "처음 *강조*\n\n", "[앞][before]\n\n[before]: /first\n\n"];
const suffixes = ["", "\n\n마지막 설명입니다.", "\n\n## 부록", "\n\n> 바깥 인용",
  "\n\n`끝의 코드`", "\n\n[끝][after]\n\n[after]: /last"];
const policies = [{}, { fuzzy: true }, { fuzzy: true, precise: true }];
const variants = [
  { scope: "raw", extension: "", normalization: "NFC" },
  { scope: "auto", extension: "md", normalization: "NFD" },
  { scope: "text", extension: "md", normalization: "NFC" },
  { scope: "comments", extension: "rs", normalization: "NFD", open: "/// " },
];
const digest = createHash("sha256");
let comparisons = 0;

function relative(result, source, start, end) {
  assert.equal(result.progress.enumeration, "complete");
  assert.equal(result.progress.presentationLimited, false);
  const base = Buffer.byteLength(source.slice(0, start));
  const offset = (index) => Buffer.byteLength(source.slice(0, index)) - base;
  const range = ({ start, end }) => [offset(start), offset(end)];
  return result.matches.filter(({ atoms }) => atoms.every(({ token }) =>
    token.start >= start && token.end <= end)).map(({ atoms, recovered, queryAtomIndices }) => [
    recovered ?? false,
    atoms.map(({ core, token, coreFragments, tokenFragments }, index) => [
      queryAtomIndices?.[index] ?? index, range(core), range(token),
      (coreFragments ?? [core]).map(range), (tokenFragments ?? [token]).map(range),
    ]),
  ]);
}

try {
  for (const [query, example] of examples) {
    for (const { normalization, open = "", ...format } of variants) {
      const text = example.normalize(normalization);
      for (const policy of policies) {
        const options = { ...format, ...policy, details: true };
        const baseline = open + text;
        const expected = relative(await engine.search(baseline, query, options),
          baseline, open.length, baseline.length);
        assert(expected.length > 0, JSON.stringify({ query, options }));
        for (const before of prefixes) {
          for (const after of suffixes) {
            const prefix = before.normalize(normalization) + open;
            const source = prefix + text + after.normalize(normalization);
            const actual = relative(await engine.search(source, query, options),
              source, prefix.length, prefix.length + text.length);
            assert.deepEqual(actual, expected, JSON.stringify({ query, options, before, after }));
            digest.update(JSON.stringify([query, options, before, after, actual]));
            comparisons += 1;
          }
        }
      }
    }
  }
} finally {
  engine.free();
}
console.log(JSON.stringify({ comparisons, coordinatesSha256: digest.digest("hex") }));
