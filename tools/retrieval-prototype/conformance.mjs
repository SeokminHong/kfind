import assert from "node:assert/strict";

export function accepts(plan, text) {
  assert.equal(plan.version, 1);
  const values = [];
  for (const node of plan.nodes) {
    switch (node.kind) {
      case "all": values.push(true); break;
      case "none": values.push(false); break;
      case "contains": values.push(text.includes(node.text)); break;
      case "and": values.push(node.children.every(child => values[child])); break;
      case "or": values.push(node.children.some(child => values[child])); break;
      default: assert.fail("unknown candidate node");
    }
  }
  return values[plan.root];
}

// retrieve yields full original fields, then returns { exhausted }. It may be async.
export async function checkRetrieval(engine, fixture, scope, retrieve) {
  const runs = [];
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
      const plan = matcher.candidatePlan();
      const seen = new Set();
      const iterator = retrieve(plan, scope);
      try {
        while (true) {
          const next = await iterator.next();
          if (next.done) {
            assert.equal(next.value?.exhausted, true, "candidate retrieval did not finish");
            runs.push({ text, ...next.value });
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
      for (const [key, original] of originals) {
        if (accepts(plan, original.body)) assert.ok(seen.has(key), `required candidate missing: ${key}`);
      }
      assert.deepEqual(actual, expected, text);
    } finally {
      matcher.free();
    }
  }
  return runs;
}
