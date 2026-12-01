#!/usr/bin/env python3
"""고정 한국어기초사전에서 뜻풀이별 문형을 추출하거나 조회합니다."""

from __future__ import annotations

import argparse
import csv
import json
import sys
import xml.etree.ElementTree as ET
from collections.abc import Iterator
from dataclasses import asdict
from pathlib import Path

from audit_predicate_frames import iter_entries
from nikl_frames import FRAME_COLUMNS, POS, load_frames
from nikl_import import direct_feat, normalize_headword, normalize_text


def iter_rows(archive: Path) -> Iterator[tuple[str, ...]]:
    for entry in iter_entries(archive):
        source_pos = direct_feat(entry, "partOfSpeech") or ""
        pos = POS.get(source_pos)
        lemma_element = entry.find("Lemma")
        if pos is None or lemma_element is None:
            continue
        lemma, _ = normalize_headword(direct_feat(lemma_element, "writtenForm") or "")
        if not lemma.endswith("다"):
            continue
        entry_id = entry.get("val")
        status = direct_feat(entry, "lexicalStatus") or ""
        for sense in entry.findall("Sense"):
            sense_id = sense.get("val")
            if not entry_id or not sense_id:
                raise ValueError(f"뜻풀이 식별자를 찾을 수 없습니다. {lemma} {entry_id}")
            yield (
                lemma, pos, "krdict", source_pos, entry_id, sense_id, status,
                json.dumps(feature_values(sense, "syntacticPattern"), ensure_ascii=False),
                json.dumps(feature_values(sense, "syntacticAnnotation"), ensure_ascii=False),
                json.dumps(feature_values(sense, "annotation", descendants=False), ensure_ascii=False),
            )


def feature_values(
    element: ET.Element, field: str, *, descendants: bool = True
) -> tuple[str, ...]:
    prefix = ".//" if descendants else "./"
    return tuple(
        value
        for feature in element.findall(f'{prefix}feat[@att="{field}"]')
        if (value := feature.get("val", "")).strip()
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    subcommands = parser.add_subparsers(dest="command", required=True)
    export = subcommands.add_parser("export")
    export.add_argument("archive", type=Path)
    lookup = subcommands.add_parser("lookup")
    lookup.add_argument("resource", type=Path)
    lookup.add_argument("keys", nargs="+", metavar="품사:표제어")
    args = parser.parse_args()
    if args.command == "export":
        writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
        writer.writerow(FRAME_COLUMNS)
        writer.writerows(iter_rows(args.archive))
        return
    index = load_frames(args.resource)
    for key in args.keys:
        pos, _, lemma = key.partition(":")
        if pos not in POS.values() or not lemma:
            parser.error(f"품사:표제어 형식이 필요합니다. {key}")
        lemma = normalize_text(lemma)
        print(json.dumps({
            "lemma": lemma, "pos": pos,
            "senses": [asdict(sense) for sense in index.get((lemma, pos), ())],
        }, ensure_ascii=False))


if __name__ == "__main__":
    main()
