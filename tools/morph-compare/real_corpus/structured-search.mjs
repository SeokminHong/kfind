import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [baseline, candidate, sourceDirectory, mode = "quality"] =
  process.argv.slice(2);
const baselineStructured = mode.endsWith("-paired");
if (
  !baseline ||
  !candidate ||
  !sourceDirectory ||
  !["quality", "performance", "quality-paired", "performance-paired"].includes(
    mode,
  )
) {
  throw new Error(
    "usage: node structured-search.mjs BASELINE CANDIDATE VERIFIED_SOURCE_DIR [quality|performance|quality-paired|performance-paired]",
  );
}

const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const posTags = { noun: "n", verb: "v", adjective: "adj", adverb: "adv", pronoun: "pro", determiner: "det", numeral: "num" };
const commentExtensions = {
  "c-comments": "c", "rust-comments": "rs", "hash-comments": "py",
  "sql-comments": "sql", "semicolon-comments": "scm", "html-comments": "html",
};
const manifest = JSON.parse(
  readFileSync(new URL("sources.json", import.meta.url), "utf8"),
);
const sources = new Map();
for (const source of manifest.sources) {
  for (const file of source.files) {
    const bytes = readFileSync(
      join(sourceDirectory, file.path.split("/").at(-1)),
    );
    if (digest(bytes) !== file.sha256) {
      throw new Error(`source checksum mismatch: ${source.id}/${file.path}`);
    }
    sources.set(file.path, bytes);
  }
}

function searchInput(format, input, run) {
  const extension = commentExtensions[format];
  if (!extension) {
    return run([format === "markdown" || format === "prose" ? "--text" : "--raw"], "-", input);
  }
  const directory = mkdtempSync(join(tmpdir(), "kfind-structured-corpus-"));
  try {
    const path = join(directory, `input.${extension}`);
    writeFileSync(path, input);
    return run(["--comments"], path, undefined);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
}

function search(binary, query, input, format, flags = []) {
  const result = searchInput(format, input, (options, path, stdin) => {
    const args = ["--embedded", "--threads", "1", ...flags, ...options, "--", query, path];
    return spawnSync(binary, args, { input: stdin, encoding: "utf8" });
  });
  if (![0, 1].includes(result.status)) {
    throw new Error(
      `${binary} ${query}: ${result.error ?? result.stderr}`,
    );
  }
  return result.stdout;
}

function fragments(source, tokens) {
  const bytes = Buffer.from(source);
  let from = 0;
  return tokens.map((parts) =>
    parts.map((part) => {
      const start = bytes.indexOf(Buffer.from(part), from);
      if (start < 0) throw new Error(`missing annotated fragment ${part}`);
      const end = start + Buffer.byteLength(part);
      from = end;
      return [start, end];
    }),
  );
}

function quality() {
  const phrase = "입력을 검증하다";
  const controlled = [
    [
      "same-line",
      "prose",
      phrase,
      "사용자의 입력을\t  검증했다",
      [["입력을"], ["검증했다"]],
    ],
    [
      "prose-wrap",
      "prose",
      phrase,
      "사용자의 입력을\r\n  검증했다",
      [["입력을"], ["검증했다"]],
    ],
    [
      "hash-wrap",
      "hash-comments",
      phrase,
      "# 입력을\r\n\t# 검증했다",
      [["입력을"], ["검증했다"]],
    ],
    [
      "c-wrap",
      "c-comments",
      phrase,
      "// 입력을\n // 검증했다",
      [["입력을"], ["검증했다"]],
    ],
    [
      "rust-doc-wrap",
      "rust-comments",
      phrase,
      "/// 입력을\n\t/// 검증했다",
      [["입력을"], ["검증했다"]],
    ],
    [
      "rust-inner-doc-wrap",
      "rust-comments",
      phrase,
      "//! 입력을\n//! 검증했다",
      [["입력을"], ["검증했다"]],
    ],
    [
      "sql-wrap",
      "sql-comments",
      phrase,
      "-- 입력을\n-- 검증했다",
      [["입력을"], ["검증했다"]],
    ],
    [
      "semicolon-wrap",
      "semicolon-comments",
      phrase,
      "; 입력을\n; 검증했다",
      [["입력을"], ["검증했다"]],
    ],
    [
      "block-wrap",
      "c-comments",
      phrase,
      "/**\n * 입력을\n * 검증했다\n */",
      [["입력을"], ["검증했다"]],
    ],
    [
      "html-wrap",
      "html-comments",
      phrase,
      "<!-- 입력을\n 검증했다 -->",
      [["입력을"], ["검증했다"]],
    ],
    [
      "markdown-wrap",
      "markdown",
      phrase,
      "> 입력을\n> 검증했다",
      [["입력을"], ["검증했다"]],
    ],
    [
      "strong-inner",
      "markdown",
      "검증하다",
      "🙂 검증**했다**",
      [["검증", "했다"]],
    ],
    [
      "nested",
      "markdown",
      "v:검증하다",
      "***검증***~~했다~~",
      [["검증", "했다"]],
    ],
    [
      "particle",
      "markdown",
      "n:사용자",
      "**사용자**의 입력",
      [["사용자", "의"]],
    ],
    [
      "link",
      "markdown",
      "n:사용자",
      "[사용자](url)의 입력",
      [["사용자", "의"]],
    ],
    [
      "inline-code",
      "markdown",
      "config를 수정하다",
      "`config`를 수정했다",
      [["config", "를"], ["수정했다"]],
    ],
    [
      "html-inline",
      "markdown",
      "n:데이터베이스",
      "데이터<strong>베이스</strong>에서",
      [["데이터", "베이스", "에서"]],
    ],
    [
      "entity",
      "markdown",
      "v:검증하다",
      "&#44160;증**했다**",
      [["&#44160;증", "했다"]],
    ],
    [
      "nfd",
      "markdown",
      "v:검증하다",
      "검증**했다**".normalize("NFD"),
      [["검증".normalize("NFD"), "했다".normalize("NFD")]],
    ],
    [
      "literal",
      "markdown",
      '"검증**했다**"',
      "검증**했다**",
      [["검증**했다**"]],
    ],
    ["paragraphs", "markdown", phrase, "입력을\n\n검증했다", []],
    ["tasks", "markdown", phrase, "- [x] 입력을\n- [ ] 검증했다", []],
    ["heading", "markdown", phrase, "# 입력을\n검증했다", []],
    ["table-cells", "markdown", phrase, "입력을 | 검증했다\n--- | ---", []],
    ["code-block", "markdown", "v:검증하다", "```\n검증**했다**\n```", []],
    ["inline-code-literal", "markdown", "v:검증하다", "`검증**했다**`", []],
    ["escaped", "markdown", "v:검증하다", "검증\\*했다\\*", []],
    ["unclosed", "markdown", "v:검증하다", "검증**했다", []],
    [
      "link-destination",
      "markdown",
      "n:사용자",
      "[설명](https://example.test/사용자)",
      [],
    ],
    [
      "independent-comments",
      "c-comments",
      phrase,
      "/* 입력을 */ /* 검증했다 */",
      [],
    ],
    [
      "c-string",
      "c-comments",
      "v:검증하다",
      'char *s = "https://host/검증했다";',
      [],
    ],
    [
      "comment-tag",
      "rust-comments",
      phrase,
      "/// @param 입력을\n/// @return 검증했다",
      [],
    ],
    ["raw-hashtag", "raw", "n:사용자", "#사용자", [["사용자"]]],
  ].map(([id, format, query, text, tokens]) => ({
    id,
    format,
    query,
    text,
    gold: fragments(text, tokens),
    flags: ["--max-gap", "1"],
  }));
  const natural = readFileSync(new URL("cases.jsonl", import.meta.url), "utf8")
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line))
    .map((entry) => ({
      id: entry.id,
      format:
        entry.artifact_type === "source-comment" ? "rust-comments" : "markdown",
      query: `${posTags[entry.pos]}:${entry.query}`,
      text: entry.text,
      gold: entry.expected
        ? [[[entry.gold_byte_start, entry.gold_byte_end]]]
        : [],
      flags: [],
      overlapGold: true,
    }));
  for (const [path, first, last, format, query, tokens, maxGap = "1"] of [
    [
      "exercises/11_hashmaps/hashmaps2.rs",
      2,
      3,
      "rust-comments",
      "이름을 나타내다",
      [["이름을"], ["나타내고"]],
    ],
    [
      "exercises/20_threads/threads1.rs",
      2,
      3,
      "rust-comments",
      "스레드가 끝나다",
      [["스레드가"], ["끝날"]],
    ],
    [
      "exercises/11_hashmaps/hashmaps2.rs",
      2,
      3,
      "rust-comments",
      "n:이름 v:나타내다",
      [["이름을"], ["나타내고"]],
    ],
    [
      "exercises/20_threads/threads1.rs",
      2,
      3,
      "rust-comments",
      "n:스레드 v:끝나다",
      [["스레드가"], ["끝날"]],
    ],
    [
      "exercises/06_move_semantics/move_semantics2.rs",
      17,
      18,
      "rust-comments",
      "v:접근하다 v:고치다",
      [["접근할"], ["고쳐봐"]],
      "40",
    ],
    [
      "content/ko/docs/concepts/containers/cri.md",
      39,
      40,
      "markdown",
      "v:실패하다 에러를 v:보고하다",
      [["실패하고"], ["에러를"], ["보고한다"]],
    ],
    [
      "content/ko/docs/tasks/debug/debug-cluster/crictl.md",
      17,
      18,
      "markdown",
      "검사하고 디버그하다",
      [["검사하고"], ["디버그하는"]],
    ],
    [
      "content/ko/docs/concepts/policy/limit-range.md",
      67,
      67,
      "markdown",
      "v:확인하다 v:않다",
      [["확인하지"], ["않는다"]],
    ],
  ]) {
    const text = sources
      .get(path)
      .toString()
      .split(/\r?\n/)
      .slice(first - 1, last)
      .join("\n");
    natural.push({
      id: `${path}:${first}-${last}:${query}`,
      format,
      query,
      text,
      gold: fragments(text, tokens),
      flags: ["--max-gap", maxGap],
    });
  }

  function observations(binary, cases, structured) {
    return Object.fromEntries(
      cases.map(
        ({ id, text, format, query, gold, flags, overlapGold = false }) => {
          const starts = [0];
          Buffer.from(text).forEach((byte, index) => {
            if (byte === 10) starts.push(index + 1);
          });
          const actual = [];
          const records = search(
            binary,
            query,
            text,
            structured ? format : null,
            ["--json", ...flags],
          );
          for (const line of records.trim().split("\n").filter(Boolean)) {
            const record = JSON.parse(line);
            const base = record.absolute_byte_offset ?? starts[record.line - 1];
            for (const span of record.spans) {
              if (span.atom === 0) actual.push([]);
              actual
                .at(-1)
                .push(
                  (span.token_fragments ?? [span.token]).map(
                    ({ start, end }) => [base + start, base + end],
                  ),
                );
            }
          }
          return [id, { gold, actual, overlapGold }];
        },
      ),
    );
  }

  function summarize(observations) {
    let tp = 0,
      fp = 0,
      tn = 0,
      fn = 0,
      exactRangeHits = 0,
      unexpectedHits = 0;
    for (const { gold, actual, overlapGold } of Object.values(observations)) {
      const exact =
        gold.length !== 0 &&
        actual.filter((hit) => JSON.stringify(hit) === JSON.stringify(gold))
          .length;
      const hits =
        overlapGold && gold.length
          ? actual.filter((hit) =>
              hit[0].some(
                ([start, end]) => start < gold[0][0][1] && gold[0][0][0] < end,
              ),
            ).length
          : Number(exact);
      exactRangeHits += Number(Boolean(exact));
      unexpectedHits += actual.length - hits;
      if (gold.length) hits ? tp++ : fn++;
      else actual.length ? fp++ : tn++;
    }
    const precision = tp / (tp + fp);
    const recall = tp / (tp + fn);
    return {
      tp,
      fp,
      tn,
      fn,
      precision,
      recall,
      f1: (2 * precision * recall) / (precision + recall),
      exactRangeHits,
      unexpectedHits,
    };
  }

  const groups = { controlled, natural };
  if (baselineStructured) {
    const user = "n:사용자 v:검증하다";
    groups.commentMarkdown = [
      [
        "rust-markup",
        "rust-comments",
        user,
        "/// **사용자**의 입력을\n/// 검증**했다**.",
        [
          ["사용자", "의"],
          ["검증", "했다"],
        ],
      ],
      [
        "rust-quote",
        "rust-comments",
        user,
        "/// > **사용자**의 입력을\n/// > 검증**했다**.",
        [
          ["사용자", "의"],
          ["검증", "했다"],
        ],
      ],
      [
        "c-link",
        "c-comments",
        user,
        "/**\n * [사용자](url)의 입력을\n * 검증**했다**.\n */",
        [
          ["사용자", "의"],
          ["검증", "했다"],
        ],
      ],
      [
        "hash-markup-nfd",
        "hash-comments",
        user,
        "# `사용자`의 입력을\r\n# 검증~~했다~~.".normalize("NFD"),
        [
          ["사용자", "의"],
          ["검증", "했다"],
        ].map((parts) => parts.map((part) => part.normalize("NFD"))),
      ],
      [
        "html-markup",
        "html-comments",
        user,
        "<!-- **사용자**의 입력을\n 검증**했다**. -->",
        [
          ["사용자", "의"],
          ["검증", "했다"],
        ],
      ],
      [
        "rust-distinct-items",
        "rust-comments",
        phrase,
        "/// - 입력을\n/// - 검증했다",
        [],
      ],
      [
        "rust-distinct-comments",
        "rust-comments",
        phrase,
        "/// 입력을\n\n/// 검증**했다**.",
        [],
      ],
      [
        "rust-link-destination",
        "rust-comments",
        "n:사용자",
        "/// [안내](https://example.test/사용자)",
        [],
      ],
      [
        "rust-literal",
        "rust-comments",
        '"검증**했다**"',
        "/// 검증**했다**.",
        [["검증**했다**"]],
      ],
    ].map(([id, format, query, text, tokens]) => ({
      id,
      format,
      query,
      text,
      gold: fragments(text, tokens),
      flags: [],
    }));
  }
  return Object.fromEntries(
    Object.entries(groups).map(([name, cases]) => {
      const before = observations(baseline, cases, baselineStructured);
      const after = observations(candidate, cases, true);
      return [
        name,
        {
          count: cases.length,
          sha256: digest(JSON.stringify(cases)),
          baseline: summarize(before),
          candidate: summarize(after),
          recovered: Object.keys(after).filter(
            (id) =>
              after[id].gold.length &&
              before[id].actual.length === 0 &&
              after[id].actual.length !== 0,
          ),
          newFalsePositives: Object.keys(after).filter(
            (id) =>
              !after[id].gold.length &&
              before[id].actual.length === 0 &&
              after[id].actual.length !== 0,
          ),
          changes: Object.fromEntries(
            Object.entries(after)
              .filter(
                ([id, value]) =>
                  JSON.stringify(value.actual) !==
                    JSON.stringify(before[id].actual) ||
                  JSON.stringify(value.actual) !==
                    JSON.stringify(value.gold.length ? [value.gold] : []),
              )
              .map(([id, value]) => [
                id,
                {
                  gold: value.gold,
                  baseline: before[id].actual,
                  candidate: value.actual,
                  overlapGold: value.overlapGold,
                },
              ]),
          ),
        },
      ];
    }),
  );
}

function performance() {
  const copies = (text, mebibytes = 2) =>
    text.repeat(Math.ceil((mebibytes * 1024 * 1024) / Buffer.byteLength(text)));
  const markdown = sources
    .get("content/ko/docs/concepts/containers/cri.md")
    .toString();
  const comments = sources.get("exercises/11_hashmaps/hashmaps2.rs").toString();
  const prose = "사용자의 입력을 검증한 후 저장한다.\n";
  const workloads = [
    ["startup", null, "", "입력을 검증하다"],
    ["raw", null, copies(prose), "입력을 검증하다"],
    [
      "markdown",
      "markdown",
      copies(`${markdown}\n\n`),
      "v:실패하다 에러를 v:보고하다",
    ],
    [
      "rust-comments",
      "rust-comments",
      copies(`${comments}\n\n`),
      "n:이름 v:나타내다",
    ],
    [
      "markdown-large",
      "markdown",
      copies(`${markdown}\n\n`, 16),
      "v:실패하다 에러를 v:보고하다",
    ],
    [
      "rust-comments-large",
      "rust-comments",
      copies(`${comments}\n\n`, 16),
      "n:이름 v:나타내다",
    ],
  ];
  const darwin = process.platform === "darwin";
  if (baselineStructured) {
    workloads.push([
      "annotated-rust-comments",
      "rust-comments",
      copies("/// **사용자**의 입력을\n/// 검증**했다**.\n\n"),
      "입력을 검증하다",
    ]);
  }
  const timingArgs = darwin ? ["-l", "-p"] : ["-f", "rss-kib %M\nreal %e"];
  return Object.fromEntries(
    workloads.map(([name, format, input, query]) => {
      function sample(binary, selected) {
        const args = [
          "--embedded",
          "--threads",
          "1",
          "--count",
          "--max-gap",
          "1",
        ];
        const { result, elapsedMs } = searchInput(selected, input, (options, path, stdin) => {
          const started = process.hrtime.bigint();
          const result = spawnSync(
            "/usr/bin/time",
            [...timingArgs, binary, ...args, ...options, "--", query, path],
            { input: stdin, encoding: "utf8" },
          );
          return { result, elapsedMs: Number(process.hrtime.bigint() - started) / 1e6 };
        });
        if (![0, 1].includes(result.status))
          throw new Error(result.error ?? result.stderr);
        const rssBytes = darwin
          ? Number(result.stderr.match(/(\d+)\s+maximum resident set size/)[1])
          : 1024 * Number(result.stderr.match(/rss-kib (\d+)/)[1]);
        return {
          elapsedMs,
          rssBytes,
          count: Number(result.stdout.trim().split(":").at(-1)),
        };
      }
      const baselineFormat = baselineStructured ? format : null;
      sample(baseline, baselineFormat);
      sample(candidate, format);
      const before = [],
        after = [];
      for (let iteration = 0; iteration < 5; iteration++) {
        before.push(sample(baseline, baselineFormat));
        after.push(sample(candidate, format));
      }
      return [
        name,
        {
          bytes: Buffer.byteLength(input),
          sha256: digest(input),
          query,
          baseline: before,
          candidate: after,
        },
      ];
    }),
  );
}

console.log(
  JSON.stringify(
    mode.startsWith("quality") ? quality() : performance(),
    null,
    2,
  ),
);
