from __future__ import annotations

import argparse
import importlib.metadata
import json
import re
import sqlite3
import sys
import tempfile
from bisect import bisect_left
from collections import defaultdict
from pathlib import Path
from time import perf_counter_ns as now

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from python.adapters import kiwi_candidates, mecab_candidates
from external_workers import external_batch


def load_analyzer(backend: str):
    if backend == "kiwi":
        from kiwipiepy import Kiwi

        analyzer = Kiwi(num_workers=1)
        analyzer.tokenize("")

        def tokenize(texts):
            return zip(texts, analyzer.tokenize(iter(texts)), strict=True)

        return (
            tokenize,
            kiwi_candidates,
            {
                package: importlib.metadata.version(package)
                for package in ("kiwipiepy", "kiwipiepy_model")
            },
        )

    from mecab_ko import Tagger

    analyzer = Tagger()
    analyzer.parse("")

    def tokenize(texts):
        return ((text, analyzer.parse(text)) for text in texts)

    return (
        tokenize,
        mecab_candidates,
        {
            package: importlib.metadata.version(package)
            for package in ("mecab-ko", "mecab-ko-dic")
        },
    )


def document_ids(query, count):
    return range(count) if query.get("document") is None else (query["document"],)


def literal_spans(body: bytes, needle: bytes):
    start = body.find(needle)
    while start >= 0:
        yield start, start + len(needle)
        start = body.find(needle, start + 1)


def sqlite_setup(db, mode):
    db.execute("CREATE TABLE documents(id INTEGER PRIMARY KEY, body TEXT NOT NULL)")
    if mode == "trigram":
        db.execute(
            "CREATE VIRTUAL TABLE grams USING fts5(body, content='', tokenize='trigram case_sensitive 1')"
        )
    else:
        db.execute(
            "CREATE TABLE hits(lemma TEXT, pos TEXT, doc INTEGER, start INTEGER, end INTEGER,"
            " PRIMARY KEY(lemma,pos,doc,start,end)) WITHOUT ROWID"
        )
        db.execute("CREATE INDEX hits_doc ON hits(doc)")


def index_insert(db, mode, doc, body, tokens):
    db.execute("INSERT INTO documents VALUES (?, ?)", (doc, body))
    if mode == "trigram":
        db.execute("INSERT INTO grams(rowid,body) VALUES (?,?)", (doc, body))
    else:
        db.executemany(
            "INSERT OR IGNORE INTO hits VALUES (?,?,?,?,?)",
            (
                (token.lemma, token.pos, doc, token.byte_start, token.byte_end)
                for token in tokens
            ),
        )


def index_delete(db, mode, doc, body):
    if mode == "trigram":
        db.execute(
            "INSERT INTO grams(grams,rowid,body) VALUES ('delete',?,?)", (doc, body)
        )
    else:
        db.execute("DELETE FROM hits WHERE doc=?", (doc,))
    db.execute("DELETE FROM documents WHERE id=?", (doc,))


def search_morphology(
    documents, queries, schedule, backend, mode, directory, stages, external, dictionary
):
    if external:
        by_doc, metadata = external_batch(backend, documents, external, stages, dictionary)
    else:
        started = now()
        tokenize, convert, version = load_analyzer(backend)
        stages["initialization"] = now() - started
        started = now()
        raw_tokens = list(tokenize(documents))
        stages["document_tokenize"] = now() - started
        started = now()
        by_doc = [convert(text, tokens) for text, tokens in raw_tokens]
        del raw_tokens
        stages["document_span_projection"] = now() - started
        metadata = {"version": version}
    metadata["tokens"] = sum(map(len, by_doc))
    db = None
    postings = defaultdict(list)
    if mode == "postings":
        started = now()
        for doc, tokens in enumerate(by_doc):
            for token in tokens:
                postings[token.lemma, token.pos].append(
                    (doc, token.byte_start, token.byte_end)
                )
        stages["index_build"] = now() - started
        del by_doc
    elif mode == "sqlite":
        db, values = build_sqlite(directory, mode, documents, by_doc, stages)
        metadata.update(values)
        del by_doc

    def search(query, key):
        docs = document_ids(query, len(documents))
        scoped = query.get("document")
        if db is not None:
            sql = "SELECT doc,start,end FROM hits WHERE lemma=? AND pos=?"
            hits = (
                db.execute(sql, key).fetchall()
                if scoped is None
                else db.execute(sql + " AND doc=?", (*key, scoped)).fetchall()
            )
        elif mode == "postings":
            rows = postings.get(key, ())
            hits = (
                rows
                if scoped is None
                else rows[
                    bisect_left(rows, (scoped,)) : bisect_left(rows, (scoped + 1,))
                ]
            )
        else:
            return len(docs), (
                (doc, token.byte_start, token.byte_end)
                for doc in docs
                for token in by_doc[doc]
                if (token.lemma, token.pos) == key
            )
        return len({row[0] for row in hits}), hits

    try:
        samples = measure_queries(
            queries, schedule, lambda q: (q["query"], q["pos"]), search
        )
        if db is not None:
            metadata["updates_ns"] = updates(
                db,
                mode,
                len(documents),
                lambda body: convert(*next(iter(tokenize([body])))),
                lambda term: [
                    row[0]
                    for row in db.execute(
                        "SELECT DISTINCT doc FROM hits WHERE lemma=? AND pos='noun'",
                        (term,),
                    )
                ],
            )
    finally:
        if db is not None:
            db.close()
    return metadata, samples


def build_sqlite(directory, mode, documents, tokens, stages):
    path = directory / "index.sqlite3"
    started = now()
    db = sqlite3.connect(path)
    sqlite_setup(db, mode)
    stages["index_initialize"] = now() - started
    started = now()
    for doc, body in enumerate(documents):
        index_insert(db, mode, doc, body, tokens[doc] if tokens is not None else ())
    stages["index_insert"] = now() - started
    started = now()
    db.commit()
    stages["index_commit"] = now() - started
    size = path.stat().st_size
    db.close()
    started = now()
    db = sqlite3.connect(path)
    db.execute("SELECT name FROM sqlite_master").fetchall()
    stages["index_reopen_schema"] = now() - started
    return db, {"sqlite": sqlite3.sqlite_version, "index_with_source_bytes": size}


def updates(db, mode, doc, tokenize, matching_ids):
    before = "도서관"
    after = "축구장"
    started = now()
    with db:
        index_insert(db, mode, doc, before, tokenize(before))
    insert = now() - started
    assert doc in matching_ids(before)
    started = now()
    with db:
        index_delete(db, mode, doc, before)
        index_insert(db, mode, doc, after, tokenize(after))
    update = now() - started
    assert doc not in matching_ids(before) and doc in matching_ids(after)
    started = now()
    with db:
        index_delete(db, mode, doc, after)
    delete = now() - started
    assert doc not in matching_ids(after)
    started = now()
    with db:
        for offset in range(100):
            index_insert(db, mode, doc + offset, before, tokenize(before))
    batch_insert_100 = now() - started
    assert set(range(doc, doc + 100)).issubset(matching_ids(before))
    return {
        "insert": insert,
        "update": update,
        "delete": delete,
        "batch_insert_100": batch_insert_100,
    }


def trigram_ids(db, term):
    if len(term) < 3 or "\0" in term:
        return [row[0] for row in db.execute("SELECT id FROM documents")]
    return [
        row[0]
        for row in db.execute(
            "SELECT rowid FROM grams WHERE grams MATCH ?",
            ('"' + term.replace('"', '""') + '"',),
        )
    ]


def search_literal(documents, queries, schedule, mode, directory, stages):
    started = now()
    encoded = [body.encode() for body in documents]
    stages["encode_utf8"] = now() - started
    db = None
    metadata = {"version": sys.version.split()[0]}
    if mode == "trigram":
        db, values = build_sqlite(directory, mode, documents, None, stages)
        metadata.update(values)

    def search(query, prepared):
        docs = document_ids(query, len(documents))
        if db is not None:
            docs = [doc for doc in trigram_ids(db, query["query"]) if doc in docs]
        spans = (
            (lambda body: (m.span(1) for m in prepared.finditer(body)))
            if mode == "regex"
            else (lambda body: literal_spans(body, prepared))
        )
        return len(docs), ((doc, *span) for doc in docs for span in spans(encoded[doc]))

    def prepare(query):
        needle = query["query"].encode()
        return (
            re.compile(b"(?=(" + re.escape(needle) + b"))")
            if mode == "regex"
            else needle
        )

    try:
        samples = measure_queries(queries, schedule, prepare, search)
        if db is not None:
            metadata["updates_ns"] = updates(
                db,
                mode,
                len(documents),
                lambda _: (),
                lambda term: trigram_ids(db, term),
            )
    finally:
        if db is not None:
            db.close()
    return metadata, samples


def measure_queries(queries, schedule, prepare, search):
    prepared, samples = {}, []
    for index in schedule:
        start = now()
        first = index not in prepared
        if first:
            prepared[index] = prepare(queries[index])
        compile_ns = now() - start if first else None
        started = now()
        candidates, found = search(queries[index], prepared[index])
        hits = list(found)
        search_ns = now() - started
        started = now()
        hits.sort()
        result_ns = now() - started
        samples.append(
            {
                "query": index,
                "compile_ns": compile_ns,
                "search_ns": search_ns,
                "result_ns": result_ns,
                "total_ns": now() - start,
                "candidate_documents": candidates,
                "hits": hits if first else None,
            }
        )
    return samples


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "backend",
        choices=["literal", "kiwi", "mecab-ko", "lindera", "komoran", "kuromoji", "hephaex"],
    )
    parser.add_argument(
        "mode", choices=["scan", "regex", "trigram", "postings", "sqlite"]
    )
    parser.add_argument("--external")
    parser.add_argument("--dictionary")
    args = parser.parse_args()
    started = now()
    workload = json.load(sys.stdin)
    documents = [doc["text"] for doc in workload["documents"]]
    stages = {"input": now() - started}
    with tempfile.TemporaryDirectory(prefix="kfind-benchmark-") as directory:
        inputs = (documents, workload["queries"], workload["schedule"])
        if args.backend == "literal":
            metadata, samples = search_literal(
                *inputs, args.mode, Path(directory), stages
            )
        else:
            metadata, samples = search_morphology(
                *inputs, args.backend, args.mode, Path(directory), stages, args.external,
                args.dictionary,
            )
    json.dump(
        {**metadata, "stages_ns": stages, "samples": samples},
        sys.stdout,
        separators=(",", ":"),
    )
