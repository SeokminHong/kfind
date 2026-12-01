// Reference index for documents(id, tenant, revision, title, body).
// The application owns the schema and performs every write through one transaction.
const fields = ["title", "body"];
const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const term = text => "g" + Buffer.from(text).toString("hex");

function indexText(text) {
  const scalars = [...(text ?? "")];
  const terms = new Set();
  for (let start = 0; start < scalars.length; start++) {
    for (let length = 1; length <= 3 && start + length <= scalars.length; length++) {
      terms.add(term(scalars.slice(start, start + length).join("")));
    }
  }
  return [...terms].join(" ");
}

// A null predicate scans the authorized scope. An empty predicate has no candidates.
export function candidateMatch(plan) {
  if (plan.version !== 1) return null;
  const nodes = [];
  for (const node of plan.nodes) {
    let entry;
    switch (node.kind) {
      case "all": entry = { match: null, depth: 0 }; break;
      case "none": entry = { match: "", depth: 0 }; break;
      case "contains":
        entry = { match: term([...node.text].slice(0, 3).join("")), depth: 0 };
        break;
      case "and": case "or": {
        const isAnd = node.kind === "and";
        const absorbing = isAnd ? "" : null;
        const identity = isAnd ? null : "";
        const children = node.children.map(index => nodes[index]);
        if (children.some(child => child.match === absorbing)) {
          entry = { match: absorbing, depth: 0 };
          break;
        }
        const active = children.filter(child => child.match !== identity);
        const terms = [...new Set(active.map(child => child.match))];
        if (!terms.length) { entry = { match: identity, depth: 0 }; break; }
        if (terms.length === 1) { entry = active[0]; break; }
        const depth = 1 + active.reduce((max, child) => Math.max(max, child.depth), 0);
        // Bound the size of a shared graph when expanding it into an FTS expression.
        const bytes = terms.reduce((total, text) => total + text.length + 5, 2);
        entry = depth > 24 || bytes > 16_384 ? { match: null, depth: 0 } : {
          match: "(" + terms.join(isAnd ? " AND " : " OR ") + ")", depth,
        };
        break;
      }
      default: return null;
    }
    nodes.push(entry);
  }
  return nodes[plan.root].match;
}

export function openIndex(db) {
  const writeDocument = db.prepare(`INSERT INTO documents(id, tenant, revision, title, body) VALUES (?, ?, ?, ?, ?)
    ON CONFLICT(id) DO UPDATE SET tenant=excluded.tenant, revision=excluded.revision,
      title=excluded.title, body=excluded.body`);
  const deleteDocument = db.prepare("DELETE FROM documents WHERE id=?");
  function postingStatement(sql) {
    const statement = db.prepare(sql);
    // FTS5 can assign internal 64-bit rowids during contentless deletes and merges.
    statement.setReadBigInts(true);
    return statement;
  }
  function transaction(action) {
    db.exec("BEGIN IMMEDIATE");
    try {
      action();
      db.exec("COMMIT");
    } catch (error) {
      db.exec("ROLLBACK");
      throw error;
    }
  }

  return {
    install() {
      transaction(() => {
        db.exec(`CREATE VIRTUAL TABLE postings USING fts5(
          title, body, tokenize='ascii', detail=column, content='', contentless_delete=1
        )`);
        const insert = postingStatement("INSERT INTO postings(rowid,title,body) VALUES (?,?,?)");
        for (const row of db.prepare("SELECT id, CAST(title AS BLOB) AS title, CAST(body AS BLOB) AS body FROM documents").iterate()) {
          insert.run(row.id, ...fields.map(field => indexText(row[field] && decoder.decode(row[field]))));
        }
      });
    },
    save(document) {
      transaction(() => {
        writeDocument.run(document.id, document.tenant, document.revision, document.title, document.body);
        postingStatement("DELETE FROM postings WHERE rowid=?").run(document.id);
        postingStatement("INSERT INTO postings(rowid,title,body) VALUES (?,?,?)")
          .run(document.id, indexText(document.title), indexText(document.body));
      });
    },
    remove(id) {
      transaction(() => {
        deleteDocument.run(id);
        postingStatement("DELETE FROM postings WHERE rowid=?").run(id);
      });
    },
    *retrieve(plan, scope, signal, after) {
      const match = candidateMatch(plan);
      signal?.throwIfAborted();
      if (match === "") return { exhausted: true, indexed: false };
      if (scope.fields.some(field => !fields.includes(field))) throw new Error("unknown search field");
      const selected = fields.filter(field => scope.fields.includes(field));
      const first = after ? selected.indexOf(after.field) : 0;
      if (first < 0) throw new Error("cursor outside the search fields");
      for (const field of selected.slice(first)) {
        const restriction = match === null ? "" :
          "AND id IN (SELECT rowid FROM postings WHERE postings MATCH ?)";
        const bindings = match === null ? [] : [`${field} : ${match}`];
        const scan = db.prepare(`SELECT id, revision, CAST(${field} AS BLOB) AS body FROM documents
          WHERE tenant=? AND (? IS NULL OR id>?) AND ${field} IS NOT NULL ${restriction}
          ORDER BY id`);
        const cursor = field === after?.field ? after.id : null;
        for (const row of scan.iterate(scope.tenant, cursor, cursor, ...bindings)) {
          signal?.throwIfAborted();
          yield { id: row.id, field, revision: row.revision, body: decoder.decode(row.body) };
        }
      }
      return { exhausted: true, indexed: match !== null };
    },
  };
}
