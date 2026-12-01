from __future__ import annotations

import argparse
import json
import sys
from collections import Counter
from pathlib import Path
from unicodedata import category

from dataset import (
    conllu_sentences,
    locate_token_spans,
    select_manifest_sources,
    sha256,
)


CASE_ROLES = {
    "jcs": "Subject",
    "jks": "Subject",
    "jco": "Object",
    "jko": "Object",
    "jcm": "Genitive",
    "jkg": "Genitive",
    "jca": "Adverbial",
    "jkb": "Adverbial",
}
CONNECTIVES = {"ec", "ecc", "ecs", "ecx"}
AUXILIARIES = {"px", "vx"}
PREDICATES = {"pvg", "paa", "pad", "jp", "vv", "va", "vcp", "vcn", "xsv", "xsa"}
NOMINALS = {"ncn", "nq", "ncpa", "ncps", "nbn", "nbu", "npp", "npd", "nnc",
            "nno", "nng", "nnp", "nnb", "np", "nr", "sn", "xsn"}
NOMINAL_UPOS = {"NOUN", "PROPN", "PRON", "NUM"}


def token_character(character: str) -> bool:
    return character == "_" or category(character)[0] in "LNM"


def token_spans(text: str) -> dict[tuple[int, int], int]:
    spans: dict[tuple[int, int], int] = {}
    offset = 0
    start = None
    for character in text + " ":
        if token_character(character):
            if start is None:
                start = offset
        elif start is not None:
            spans[start, offset] = len(spans) + 1
            start = None
        offset += len(character.encode("utf-8"))
    return spans


def projected_role(row: list[str]) -> str | None:
    tags = row[4].lower().split("+")
    first, last = tags[0], tags[-1]
    if last == "etm":
        return "Adnominal"
    if first in AUXILIARIES and (last == "ef" or last in CONNECTIVES):
        return "Auxiliary"
    if any(tag in PREDICATES for tag in tags):
        if last == "ef":
            return "Final"
        if last in CONNECTIVES:
            return "Connective"
    if first in NOMINALS and last in CASE_ROLES:
        return CASE_ROLES[last]
    if row[3] in NOMINAL_UPOS and first in NOMINALS:
        return "Nominal"
    if row[3] == "DET" and first in {"mm", "mma", "mmd"}:
        return "Determiner"
    if row[3] == "ADV" and first == "mag":
        return "Adverbial"
    return None


def projected_relation(
    dependency: str, role: str, head_role: str, head_upos: str
) -> str | None:
    if head_role in {"Adnominal", "Auxiliary", "Connective", "Final"}:
        if dependency == "nsubj" and role == "Subject":
            return "NominativePredicate"
        if dependency == "obj" and role == "Object":
            return "AccusativePredicate"
    if head_upos in NOMINAL_UPOS or head_role in {"Subject", "Object", "Genitive"}:
        if dependency == "acl" and role == "Adnominal":
            return "AdnominalHead"
        if dependency == "det" and role == "Determiner":
            return "DeterminerHead"
        if dependency == "nmod" and role == "Genitive":
            return "GenitiveHead"
    return None


def project(
    text: str, rows: list[list[str]], counts: Counter[str]
) -> tuple[list[str], list[str]]:
    rows = [row for row in rows if row[0].isdigit()]
    spans = locate_token_spans(text, (row[1] for row in rows))
    ordinals = token_spans(text)
    nodes = {}
    for row, span in zip(rows, spans, strict=True):
        ordinal = ordinals.get(span)
        if ordinal is None:
            counts["unaligned_nonpunctuation_tokens"] += row[3] != "PUNCT"
            continue
        role = projected_role(row)
        if role is None:
            counts["unmapped_roles"] += 1
            continue
        nodes[row[0]] = ordinal, role, row
    counts["source_tokens"] += len(rows)
    counts["projected_roles"] += len(nodes)
    edges = []
    roles = []
    for ordinal, role, row in sorted(nodes.values()):
        roles.append(f"{ordinal}:{role}")
        if head := nodes.get(row[6]):
            head_ordinal, head_role, head_row = head
            relation = projected_relation(row[7].split(":")[0], role, head_role, head_row[3])
            if relation is not None:
                edges.append(f"{relation}:{ordinal}>{head_ordinal}")
    counts["projected_edges"] += len(edges)
    return edges, roles


def main() -> None:
    parser = argparse.ArgumentParser(
        description="고정 UD 원문에서 검토 전 국소 관계와 역할을 투영합니다."
    )
    parser.add_argument("manifest", type=Path)
    parser.add_argument("source_directory", type=Path)
    parser.add_argument("source")
    parser.add_argument("split", choices=("dev", "test"))
    args = parser.parse_args()
    manifest = json.loads(args.manifest.read_text(encoding="utf-8"))
    [source] = select_manifest_sources(manifest, [args.source])
    split = source["splits"][args.split]
    path = args.source_directory / split["data_file"]
    if sha256(path) != split["data_sha256"]:
        raise ValueError(f"CoNLL-U SHA-256 mismatch: {path}")

    counts: Counter[str] = Counter()
    print("id\tedges\talternative_edges\troles\ttext")
    for sent_id, text, rows in conllu_sentences(path):
        counts["source_sentences"] += 1
        try:
            edges, roles = project(text, rows, counts)
        except ValueError as error:
            counts["unaligned_sentences"] += 1
            print(f"{sent_id}: {error}", file=sys.stderr)
            continue
        if roles:
            counts["projected_sentences"] += 1
            print(sent_id, ",".join(edges), "", ",".join(roles), text, sep="\t")
    print(json.dumps(counts, sort_keys=True), file=sys.stderr)


if __name__ == "__main__":
    main()
