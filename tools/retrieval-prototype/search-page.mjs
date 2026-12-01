// Reuse one compiled matcher for the lifetime of a search snapshot.
export function searchPage(matcher, retrieve, scope, { after, limit, signal }) {
  if (!Number.isSafeInteger(limit) || limit < 1) throw new RangeError("invalid result limit");
  const candidates = retrieve(matcher.candidatePlan(), scope, signal, after);
  const hits = [];
  let structuralVerificationIncomplete = false;
  try {
    while (true) {
      signal?.throwIfAborted();
      const next = candidates.next();
      if (next.done) return { hits, structuralVerificationIncomplete, status: next.value.exhausted ? "exhausted" : "incomplete" };
      const original = next.value;
      const result = matcher.findAllWithDiagnostics(original.body);
      structuralVerificationIncomplete ||= result.structuralVerificationIncomplete;
      if (!result.matches.length) continue;
      hits.push({ ...original, matches: result.matches });
      if (hits.length === limit) {
        const cursor = { field: original.field, id: original.id };
        return { hits, structuralVerificationIncomplete, status: "page", cursor };
      }
    }
  } catch (error) {
    if (!signal?.aborted || error !== signal.reason) throw error;
    return { hits, structuralVerificationIncomplete, status: "cancelled" };
  } finally {
    candidates.return?.();
  }
}

// Render these segments as text nodes and <mark> nodes on the client.
export function highlight(text, match) {
  return [
    { text: text.slice(0, match.start) },
    { text: text.slice(match.start, match.end), matched: true },
    { text: text.slice(match.end) },
  ];
}
