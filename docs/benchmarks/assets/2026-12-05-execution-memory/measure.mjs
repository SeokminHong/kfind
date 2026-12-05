import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { closeSync, mkdtempSync, openSync, readFileSync, rmSync, writeFileSync, writeSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { utf8JsonWithoutEncoding } from '../encoding-aware-json.mjs';

const [baseline, candidate, resources] = process.argv.slice(2, 5).map(path => resolve(path));
const kind = process.argv[5] ?? 'detail';
const rounds = Number(process.argv[6] ?? 6);
const levels = (process.argv[7] ?? '4').split(',').map(Number);
const directory = mkdtempSync(join(tmpdir(), 'kfind-execution-memory-'));
const builds = [['baseline', baseline], ['candidate', candidate]];
const previous = process.env.KFIND_BENCH_DECODER_REFERENCE;
if (kind === 'literal-utf8' && previous) builds.splice(1, 0, ['previous', resolve(previous)]);
const digest = value => createHash('sha256').update(value).digest('hex');

async function measure(binary, args, input, keepText, compareUtf8Header) {
  const start = performance.now();
  const child = spawn('/usr/bin/time', ['-l', binary, ...args], {
    cwd: directory,
    stdio: [input ? 'pipe' : 'ignore', 'pipe', 'pipe'],
  });
  const finished = once(child, 'close');
  const hash = createHash('sha256');
  const canonical = compareUtf8Header ? utf8JsonWithoutEncoding() : null;
  let bytes = 0;
  let firstMs;
  let diagnostics = '';
  let stdout = '';
  child.stdout.on('data', chunk => {
    firstMs ??= performance.now() - start;
    bytes += chunk.length;
    hash.update(chunk);
    canonical?.update(chunk);
    if (keepText) stdout += chunk;
  });
  child.stderr.setEncoding('utf8');
  child.stderr.on('data', chunk => { diagnostics += chunk; });
  if (input) await pipeline(Readable.from(input), child.stdin);
  const [exit, signal] = await finished;
  assert.equal(signal, null);
  return {
    exit, firstMs, totalMs: performance.now() - start, bytes, sha256: hash.digest('hex'),
    rss: Number(diagnostics.match(/(\d+)\s+maximum resident set size/)?.[1]),
    diagnostics: diagnostics.split('\n').filter(line => /^(kfind|error):/.test(line)),
    ...(keepText ? { stdout } : {}),
    ...(canonical ? { canonical: canonical.finish() } : {}),
  };
}

async function compare(workload, args, input, keepText) {
  let expected;
  for (let round = 0; round < rounds; round += 1) {
    const order = round % 2 ? builds.toReversed() : builds;
    const start = builds.length === 3 ? Math.floor(round / 2) % builds.length : 0;
    for (const [build, binary] of order.slice(start).concat(order.slice(0, start))) {
      const result = await measure(binary, args, input, keepText,
        build === 'candidate' && args.includes('--json') && process.env.KFIND_BENCH_UTF8_JSON === '1');
      const { exit, bytes, sha256, diagnostics } = result;
      const contract = { exit, diagnostics, ...(result.canonical ?? { bytes, sha256 }) };
      expected ??= contract;
      console.log(JSON.stringify({ workload, round, build, ...result }));
      if (kind !== 'scaling' && kind !== 'link') assert.deepEqual(contract, expected);
      if (kind === 'literal-utf8') assert.deepEqual([exit, result.stdout, diagnostics], [1, '0\n', []]);
    }
  }
}

try {
  if (kind === 'literal') {
    const row = `${'z'.repeat(1023)}\n`;
    const chunk = Buffer.from(`left\nright\n${row.repeat(1023)}${'z'.repeat(1012)}\n`);
    assert.equal(chunk.length, 1024 ** 2);
    const chunks = Array.from({ length: 256 }, () => chunk);
    const hash = createHash('sha256');
    chunks.forEach(chunk => hash.update(chunk));
    const encoding = process.env.KFIND_BENCH_LITERAL_ENCODING ?? 'auto';
    await compare({ kind, encoding, bytes: 256 * chunk.length, sha256: hash.digest('hex') },
      ['--raw', '--literal', '--count', '--encoding', encoding, '--', 'left\nright', '-'], chunks, true);
  } else if (kind === 'literal-utf8') {
    const chunk = readFileSync(new URL('../../../../site/public/playground/korean-wikipedia-20231101-ko-1mib.txt', import.meta.url));
    assert.equal(chunk.length, 1024 ** 2);
    const query = '조합전용미존재표식왁삯옿쀍';
    assert(!chunk.includes(query));
    const hash = createHash('sha256');
    const file = openSync(join(directory, 'wiki.txt'), 'w');
    try {
      for (let repeat = 0; repeat < 256; repeat += 1) {
        assert.equal(writeSync(file, chunk), chunk.length);
        hash.update(chunk);
      }
    } finally {
      closeSync(file);
    }
    const sha256 = hash.digest('hex');
    for (const encoding of ['auto', 'utf-8']) {
      await compare({ kind, encoding, bytes: 256 * chunk.length, sha256 },
        ['--raw', '--literal', '--count', '--encoding', encoding, '--', query, 'wiki.txt'], undefined, true);
    }
  } else if (kind === 'link') {
    for (const mib of levels) {
      const prefix = '[사용자](https://example.org/';
      const suffix = '/권한) 저장했다.\n';
      const source = prefix + 'a'.repeat(mib * 1024 ** 2 - Buffer.byteLength(prefix + suffix)) + suffix;
      writeFileSync(join(directory, 'link.md'), source);
      for (const [scope, query] of [['text', 'n:사용자'], ['text', 'n:권한'], ['auto', 'n:권한']]) {
        await compare({ kind, mib, scope, query, bytes: Buffer.byteLength(source), sha256: digest(source) },
          ['--data-dir', resources, '--threads', '1', ...(scope === 'text' ? ['--text'] : []),
            '--count', '--', query, 'link.md'], undefined, true);
      }
    }
  } else {
    assert(kind === 'detail' || kind === 'scaling');
    const unit = '**권핟**을 검증했다. ';
    for (const mib of levels) {
      const source = unit.repeat(Math.floor(mib * 1024 ** 2 / Buffer.byteLength(unit)));
      writeFileSync(join(directory, 'dense.md'), source);
      for (const scope of ['auto', 'text']) {
        await compare({ kind, mib, scope, bytes: Buffer.byteLength(source), sha256: digest(source) },
          ['--data-dir', resources, ...(scope === 'text' ? ['--text'] : []), '--fuzzy', '--precise',
            kind === 'detail' ? '--json' : '--count', '--', 'n:권한 v:검증하다', 'dense.md'], undefined, kind !== 'detail');
      }
    }
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
