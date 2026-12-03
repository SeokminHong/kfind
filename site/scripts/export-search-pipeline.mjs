import { readFile, writeFile } from 'node:fs/promises';

import init, { Kfind } from '../src/generated-wasm/kfind.js';

const wasm = new URL('../src/generated-wasm/', import.meta.url);
const readAsset = (name) => readFile(new URL(name, wasm));

const samples = {
  inflection: {
    query: 'v:걷다',
    source: '매일 걷다 보면 어제 걸었던 길도 다시 걸어요.',
  },
  boundary: {
    query: '사과',
    source: '사과를 먹었어요. 사과나무가 자랐어요. 청사과를 샀어요.',
  },
  normalization: {
    query: '서울',
    source: `NFC 서울 · NFD ${'서울'.normalize('NFD')}`,
  },
  phrase: {
    query: 'n:책 (v:읽다|v:보다)',
    source: '책을 읽었어요. 책을 봤어요. 책을 다시 읽었어요.',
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

function runSample({ query, source, maxGap }, mode, boundary) {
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
      anchorCount: anchors.length,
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
