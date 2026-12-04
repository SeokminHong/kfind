import { readFile, writeFile } from 'node:fs/promises';

import init, { Kfind } from '../src/generated-wasm/kfind.js';

const wasm = new URL('../src/generated-wasm/', import.meta.url);
const readAsset = (name) => readFile(new URL(name, wasm));

const samples = {
  inflection: {
    query: '걷다',
    source: '어제 그 길을 걸었다. 매일 걷다 보면 익숙해진다.',
    anchorExamples: {
      stem: { input: '걷', anchor: '걷' },
      final: { input: '걷 + 다', anchor: '걷다' },
      vowel: { input: '걸 + 어', anchor: '걸어' },
      past: { input: '걸어 + ㅆ', anchor: '걸었' },
      eu: { input: '걸 + 으', anchor: '걸으' },
    },
  },
  boundary: {
    query: '사과',
    source: '사과를 먹었어요. 청사과를 샀어요.',
  },
  phrase: {
    query: '책 읽다',
    source: '책을 읽었어요. 책을 다시 읽었어요.',
    maxGap: 1,
  },
};

// These morphology profiles mirror SearchMode::compile_options. The final
// ranges come from the unified search, including its phrase and boundary rules.
const boundaries = [
  ['smart', 'smart'],
  ['exact', 'token'],
  ['broad', 'any'],
];

await init({ module_or_path: await readAsset('kfind_bg.wasm') });
const enrichedPredicates = await readAsset('predicates.enriched.tsv');
const engine = Kfind.withResources({
  fullPos: await readAsset('full-pos.bin'),
  enrichedPredicates: enrichedPredicates.toString('utf8'),
  component: await readFile(process.argv[2]),
});

function runSample({ query, source, maxGap, anchorExamples }, mode, boundary) {
  const matcher =
    boundary === undefined
      ? engine.compileLiteral(query)
      : engine.compile(query, {
          boundary,
          expand: 'inflection',
          normalization: 'canonical',
          ...(maxGap === undefined ? {} : { maxGap }),
        });
  try {
    const anchors = matcher
      .candidatePlan()
      .nodes.flatMap((node) => (node.kind === 'contains' ? [node.text] : []));
    if (boundary !== undefined && anchorExamples !== undefined) {
      for (const { anchor } of Object.values(anchorExamples)) {
        if (!anchors.includes(anchor)) {
          throw new Error(
            `Compiled ${mode} query ${query} is missing the example anchor ${anchor}`,
          );
        }
      }
    }
    const hits = anchors.flatMap((text) => {
      const spans = [];
      for (
        let start = source.indexOf(text);
        start !== -1;
        start = source.indexOf(text, start + 1)
      ) {
        spans.push({ text, start, end: start + text.length });
      }
      return spans;
    });
    hits.sort(
      (left, right) => left.start - right.start || right.end - left.end,
    );

    const { matches, progress } = engine.search(source, query, {
      mode,
      scope: 'raw',
      details: true,
      ...(boundary === undefined || maxGap === undefined ? {} : { maxGap }),
    });
    return {
      hits,
      matches,
      verification: progress.verification,
    };
  } finally {
    matcher.free();
  }
}

try {
  const output = Object.fromEntries(
    Object.entries(samples).map(([name, sample]) => [
      name,
      {
        ...sample,
        results: {
          ...Object.fromEntries(
            boundaries.map(([mode, boundary]) => [
              mode,
              runSample(sample, mode, boundary),
            ]),
          ),
          literal: runSample(sample, 'literal', undefined),
        },
      },
    ]),
  );
  await writeFile(
    new URL(
      '../src/generated-benchmark/site-search-pipeline.json',
      import.meta.url,
    ),
    JSON.stringify(output),
  );
} finally {
  engine.free();
}
