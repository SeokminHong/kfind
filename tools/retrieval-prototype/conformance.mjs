import assert from "node:assert/strict";

// retrieve yields full original fields, then returns { exhausted }. It may be async.
export async function checkRetrieval(engine, fixture, scope, retrieve) {
  for (const { text, options } of fixture.queries) {
    const matcher = engine.compile(text, options);
    try {
      const originals = new Map(fixture.documents
        .filter(document => document.tenant === scope.tenant)
        .flatMap(document => scope.fields.filter(field => document[field] !== null).map(field =>
          [JSON.stringify([document.id, field]), { id: document.id, field,
            revision: document.revision, body: document[field] }])));
      const expected = new Map();
      for (const [key, original] of originals) {
        const result = matcher.findAllWithDiagnostics(original.body);
        if (result.matches.length) expected.set(key, result.matches);
      }
      const actual = new Map();
      const seen = new Set();
      const iterator = retrieve(matcher.candidatePlan(), scope);
      try {
        while (true) {
          const next = await iterator.next();
          if (next.done) {
            assert.equal(next.value?.exhausted, true, "candidate retrieval did not finish");
            break;
          }
          const original = next.value;
          const key = JSON.stringify([original.id, original.field]);
          assert.deepEqual(original, originals.get(key), "wrong scope or original revision");
          assert.ok(!seen.has(key), "duplicate candidate field");
          seen.add(key);
          const result = matcher.findAllWithDiagnostics(original.body);
          if (result.matches.length) actual.set(key, result.matches);
        }
      } finally {
        await iterator.return?.();
      }
      assert.deepEqual(actual, expected, text);
    } finally {
      matcher.free();
    }
  }
}
