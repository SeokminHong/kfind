const assert = require("node:assert/strict");
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const packageVersion = require("../packages/kfind/package.json").version;

const [cliPath] = process.argv.slice(2);
if (!cliPath) {
  throw new Error("usage: test-npm-cli.cjs CLI_PATH");
}

const fixtureDirectory = fs.mkdtempSync(path.join(os.tmpdir(), "kfind-npm-"));
const nestedDirectory = path.join(fixtureDirectory, "nested");
fs.mkdirSync(nestedDirectory);
fs.writeFileSync(
  path.join(fixtureDirectory, "input.txt"),
  "😀 길을 걸어 갔다.\n권한을 확인했다.\n",
);
fs.writeFileSync(path.join(nestedDirectory, "other.txt"), "걷지 않았다.\n");

function execute(arguments_, options = {}) {
  return spawnSync(process.execPath, [path.resolve(cliPath), ...arguments_], {
    encoding: "utf8",
    ...options,
  });
}

try {
  const text = execute(["v:걷다", fixtureDirectory]);
  assert.equal(text.status, 0, text.stderr);
  assert.match(text.stdout, /input\.txt:1:7:걸어/);
  assert.match(text.stdout, /nested\/other\.txt:1:1:걷지/);

  const json = execute([
    "--json",
    "v:걷다",
    path.join(fixtureDirectory, "input.txt"),
  ]);
  assert.equal(json.status, 0, json.stderr);
  const match = JSON.parse(json.stdout.trim());
  assert.equal(match.surface, "걸어");
  assert.equal(match.line, 1);
  assert.equal(match.column, 7);
  assert.deepEqual(match.atoms[0].origins[0].rulePath, [
    "lexical.d-to-l",
    "ending.aoeo",
  ]);

  const component = execute([
    "--json",
    "권한",
    path.join(fixtureDirectory, "input.txt"),
  ]);
  assert.equal(component.status, 0, component.stderr);
  assert.equal(JSON.parse(component.stdout.trim()).surface, "권한을");

  const broad = execute(["--broad", "--json", "pro:저"], {
    input: "전 약간 비린 느낌이었어요.\n",
  });
  assert.equal(broad.status, 0, broad.stderr);
  assert.equal(JSON.parse(broad.stdout.trim()).surface, "전");

  const disjunction = execute([
    "lit:걸어|lit:권한을",
    path.join(fixtureDirectory, "input.txt"),
  ]);
  assert.equal(disjunction.status, 0, disjunction.stderr);
  assert.match(
    disjunction.stdout,
    /input\.txt:1:7:걸어\n.*input\.txt:2:1:권한을\n$/s,
  );

  const stdin = execute(["--literal", "걸어"], {
    input: "다시 걸어 보자.\n",
  });
  assert.equal(stdin.status, 0, stdin.stderr);
  assert.equal(stdin.stdout, "<stdin>:1:4:걸어\n");

  const legacyInput = Buffer.from("b4d9bdc320b0c9beee20bab8c0da2e0d0a", "hex");
  for (const encoding of ["auto", "cp949", "euc-kr", "windows-949"]) {
    const encoded = execute(
      ["--encoding", encoding, "--literal", "--json", "걸어"],
      {
        input: legacyInput,
      },
    );
    assert.equal(encoded.status, 0, encoded.stderr);
    const hit = JSON.parse(encoded.stdout.trim());
    assert.equal(hit.surface, "걸어");
    assert.equal(hit.inputEncoding, "cp949");
    assert.equal(hit.offsetUnit, "utf16-code-units");
    assert.equal(hit.start, 3);
  }
  const invalidEncoding = execute(
    ["--encoding", "utf-8", "--literal", "걸어"],
    {
      input: legacyInput,
    },
  );
  assert.equal(invalidEncoding.status, 2);
  assert.equal(invalidEncoding.stdout, "");

  const literal = 'n:("걷다" |  \\길)';
  const literalCharacters = execute(
    ["--literal", "--text", "--json", literal],
    {
      input: `${literal.replace("  ", " ")}\n**${literal}**\n`,
    },
  );
  assert.equal(literalCharacters.status, 0, literalCharacters.stderr);
  const literalHit = JSON.parse(literalCharacters.stdout.trim());
  assert.equal(literalHit.line, 2);
  assert.equal(literalHit.surface, literal);

  const comments = execute(["--comments", "--json", "v:검증하다"], {
    input: "검증했다.\n// 🙂 검증**했다**.\n",
  });
  assert.equal(comments.status, 0, comments.stderr);
  const commentHit = JSON.parse(comments.stdout.trim());
  assert.equal(commentHit.line, 2);
  assert.equal(commentHit.surface, "검증**했다");
  const raw = execute(["--raw", "--json", "v:검증하다"], {
    input: "검증했다.\n// 🙂 검증**했다**.\n",
  });
  assert.equal(raw.status, 0, raw.stderr);
  assert.equal(JSON.parse(raw.stdout.trim()).line, 1);
  const oversizedMarkdown = path.join(fixtureDirectory, "oversized.md");
  fs.writeFileSync(
    oversizedMarkdown,
    "검증했다.\n검증**했다**. " + "word ".repeat(900_000),
  );
  const presentationLimited = execute([
    "--json",
    "v:검증하다",
    oversizedMarkdown,
  ]);
  assert.equal(presentationLimited.status, 2, presentationLimited.stderr);
  assert.match(
    presentationLimited.stderr,
    /oversized\.md: presentation-limit\r?\n$/,
  );
  assert.deepEqual(
    presentationLimited.stdout
      .trim()
      .split("\n")
      .map((line) => JSON.parse(line).surface),
    ["검증했다", "검증**했다"],
  );
  const physicalComment = execute(["--comments", "--literal", "**했다**"], {
    input: "**했다**\n// **했다**\n",
  });
  assert.equal(physicalComment.status, 0, physicalComment.stderr);
  assert.equal(physicalComment.stdout, "<stdin>:2:4:**했다**\n");

  const recovered = execute(
    ["--fuzzy", "--precise", "--comments", "--json", "adj:아니다"],
    {
      input: "// 🙂 답이 아니**다면** 고친다.\n",
    },
  );
  assert.equal(recovered.status, 0, recovered.stderr);
  const recoveredMatch = JSON.parse(recovered.stdout.trim());
  assert.equal(recoveredMatch.recovered, true);
  assert.equal(recoveredMatch.precision[0].queryAtomIndex, 0);
  assert.equal(recoveredMatch.precision[0].verification, "complete");
  const limitedVerification = execute(
    ["--fuzzy", "--precise", "--comments", "--json", "n:답 adj:아니다"],
    {
      input: `/// 🙂 답이 아니**다면** ${"x".repeat(70)}.`,
    },
  );
  assert.equal(limitedVerification.status, 2, limitedVerification.stderr);
  assert.match(limitedVerification.stderr, /: verification-limit\r?\n$/);
  assert.equal(
    JSON.parse(limitedVerification.stdout).precision[1].verification,
    "verification-limit",
  );
  const compound = execute(
    [
      "--fuzzy",
      "--precise",
      "--comments",
      "--json",
      "adj:아니다 (v:걷다 | v:고치다)",
    ],
    { input: "// 🙂 답이 아니**다면** 고친다.\n" },
  );
  assert.equal(compound.status, 0, compound.stderr);
  const compoundHit = JSON.parse(compound.stdout.trim());
  assert.equal(compoundHit.recovered, true);
  assert.equal(compoundHit.atoms.length, 2);

  const rejected = execute(["--broad", "--fuzzy", "v:걷다"], {
    input: "길을 걸었다.",
  });
  assert.equal(rejected.status, 2);
  assert.equal(rejected.stdout, "");
  assert.match(rejected.stderr, /requires Smart or Exact/);

  const nfd = "걸었다".normalize("NFD");
  const variants = { input: `걸었다.\n${nfd}.\n` };
  const canonical = execute(["--json", "v:걷다"], variants);
  assert.equal(canonical.status, 0, canonical.stderr);
  assert.deepEqual(
    canonical.stdout
      .trim()
      .split("\n")
      .map((line) => JSON.parse(line).surface),
    ["걸었다", nfd],
  );

  const noMatch = execute([
    "--literal",
    "없음",
    path.join(fixtureDirectory, "input.txt"),
  ]);
  assert.equal(noMatch.status, 1, noMatch.stderr);
  assert.equal(noMatch.stdout, "");

  for (const removed of [
    "--unknown",
    "--pos",
    "--expand",
    "--boundary",
    "--normalization",
    "--input-format",
  ]) {
    const invalid = execute([removed, "걷다"]);
    assert.equal(invalid.status, 2);
    assert.equal(invalid.stdout, "");
    assert.match(invalid.stderr, /알 수 없는 옵션/);
  }

  const morphology = {
    input: "중국요리와 요리를 골랐다. 길을 걸었다. 입력을 검증했다.\n",
  };
  for (const [flags, query, expected] of [
    [["--exact"], "n:요리", ["요리를"]],
    [["--broad"], "n:요리", ["요리와", "요리를"]],
    [["--exact"], "v:걷다", ["걸었다"]],
    [["--derived"], "n:검증", ["검증했다"]],
  ]) {
    const result = execute([...flags, "--json", query], morphology);
    assert.equal(result.status, 0, result.stderr);
    assert.deepEqual(
      result.stdout
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line).surface),
      expected,
    );
  }
  const conflictingModes = execute(["--exact", "--broad", "걷다"]);
  assert.equal(conflictingModes.status, 2);
  assert.match(conflictingModes.stderr, /검색 모드는 하나만/);

  const help = execute(["--help"]);
  assert.equal(help.status, 0, help.stderr);
  assert.match(help.stdout, /kfind \[옵션\]/);
  assert.match(help.stdout, /kfind '걷다\|사용자' src/);
  assert.match(help.stdout, /n:사용자 v:검증하다/);
  assert.doesNotMatch(help.stdout, /--pos/);

  const version = execute(["--version"]);
  assert.equal(version.status, 0, version.stderr);
  assert.equal(version.stdout, `${packageVersion}\n`);
} finally {
  fs.rmSync(fixtureDirectory, { force: true, recursive: true });
}
