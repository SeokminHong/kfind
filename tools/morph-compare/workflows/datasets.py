from __future__ import annotations

import csv
import hashlib
import json
import re
import unicodedata
from pathlib import Path


def digest(path: Path) -> str:
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def fixture(path: Path) -> tuple[list[dict], list[dict]]:
    if path.suffix == ".tsv":
        with path.open(encoding="utf-8", newline="") as source:
            cases = [
                {"id": str(index), **row, "expected": row["expected"] == "match"}
                for index, row in enumerate(csv.DictReader(source, delimiter="\t"))
            ]
    else:
        cases = [
            json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()
        ]
    documents = []
    by_text = {}
    for case in cases:
        text = case.pop("text")
        if text not in by_text:
            by_text[text] = len(documents)
            documents.append({"text": text})
        case["document"] = by_text[text]
    return documents, cases


def intent(path: Path) -> tuple[list[dict], list[dict]]:
    documents, cases = [], []
    with path.open(encoding="utf-8", newline="") as source:
        for row in csv.DictReader(source, delimiter="\t"):
            case = {
                "id": row["작업"],
                "genre": row["장르"],
                "pos": row["품사"],
                "query": row["질의"],
                "document": len(documents),
            }
            if "|" in case["pos"]:
                case["untagged_query"] = case["query"]
                case["pos"], case["query"] = case["pos"].split("|", 1)
                case["kind"] = "compound"
                case["pos"] = None
            body = row["문서"].replace(r"\n", "\n")
            spans, parts = [], []
            cursor = size = 0
            for match in re.finditer(r"‹([^›]*)›|⟦([^⟧]*)⟧|⟪([^⟫]*)⟫", body):
                prefix = body[cursor : match.start()]
                text = next(value for value in match.groups() if value is not None)
                start = size + len(prefix.encode())
                size = start + len(text.encode())
                if match.group(1) is not None:
                    spans.append([start, size])
                parts.extend([prefix, text])
                cursor = match.end()
            parts.append(body[cursor:])
            documents.append({"text": "".join(parts)})
            cases.append(
                {
                    **case,
                    "expected": bool(spans),
                    "gold_spans": spans,
                    "exhaustive": True,
                }
            )
    return documents, cases


def corpus(
    source_paths: list[Path], limit: int, layout: str, normalization: str
) -> tuple[list[dict], bool]:
    chunks = []
    total = 0
    for path in source_paths:
        with path.open(encoding="utf-8") as source:
            for line in source:
                if path.suffix == ".conllu":
                    if not line.startswith("# text = "):
                        continue
                    line = line.removeprefix("# text = ")
                elif path.suffix == ".jsonl":
                    line = json.loads(line)["text"] + "\n"
                form = normalization
                if form == "mixed":
                    form = "nfc" if len(chunks) % 2 == 0 else "nfd"
                if form != "raw":
                    line = unicodedata.normalize(form.upper(), line)
                size = len(line.encode())
                if total + size > limit:
                    return assemble(chunks, layout), True
                chunks.append(line)
                total += size
    return assemble(chunks, layout), False


def assemble(chunks: list[str], layout: str) -> list[dict]:
    if layout == "joined":
        return [{"text": "".join(chunks)}]
    return [{"text": line} for line in chunks]


CORPUS_QUERIES = [
    {"id": "noun", "query": "사람", "pos": "noun"},
    {"id": "predicate", "query": "보다", "pos": "verb"},
    {"id": "adjective", "query": "좋다", "pos": "adjective"},
    {"id": "determiner", "query": "어느", "pos": "determiner"},
    {"id": "adverb", "query": "매우", "pos": "adverb"},
    {"id": "rare", "query": "촉매", "pos": "noun"},
    {"id": "absent", "query": "크세논화합물", "pos": "noun"},
    {"id": "dense-particle", "query": "의", "pos": "particle"},
    {"id": "dense-predicate", "query": "하다", "pos": "verb"},
    {"id": "existential", "query": "있다", "pos": "adjective"},
    {"id": "become", "query": "되다", "pos": "verb"},
    {"id": "compound", "query": "(n:사람 | n:친구) v:보다", "kind": "compound"},
]
