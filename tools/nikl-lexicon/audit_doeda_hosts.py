#!/usr/bin/env python3
"""사전에서 분절을 명시한 -되다 파생 용언의 앞 성분을 추출한다."""

import argparse
from collections import defaultdict
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).parent / "python"))

from nikl_catalog import load_catalog_records  # noqa: E402
from nikl_import import (  # noqa: E402
    OPENDICT_SHA256,
    STDICT_SHA256,
    descendant_texts,
    lexical_status,
    normalize_headword,
)


def hosts(entry, source, suffix="되다"):
    word_info = entry.find("word_info" if source == "stdict" else "wordInfo")
    if word_info is None:
        return
    raw = word_info.findtext("word", "")
    if not raw.rstrip("0123456789").endswith(f"-{suffix}"):
        return
    lemma, _ = normalize_headword(raw)
    host = lemma.removesuffix(suffix)
    if not host:
        return
    senses = (
        word_info.findall("pos_info")
        if source == "stdict"
        else entry.findall("senseInfo")
    )
    if any(
        sense.findtext("pos") in {"동사", "형용사"}
        and lexical_status(
            descendant_texts(sense, (".//type",)),
            descendant_texts(sense, (".//definition",)),
        )
        == "일반어"
        for sense in senses
    ):
        yield host, f"{source}:{entry.findtext('target_code')}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stdict", type=Path, required=True)
    parser.add_argument("--opendict", type=Path, required=True)
    parser.add_argument("--cache-dir", type=Path, required=True)
    args = parser.parse_args()

    references = defaultdict(set)
    for source, snapshot, checksum in (
        ("stdict", args.stdict, STDICT_SHA256),
        ("opendict", args.opendict, OPENDICT_SHA256),
    ):
        for host, reference in load_catalog_records(
            source, snapshot, checksum, "item",
            lambda entry: hosts(entry, source), args.cache_dir,
        ):
            references[host].add(reference)

    # 인천연구원 1329의 개보수되었다. 개보수와 어미 사이의 -되- 활용을 확인한다.
    references["개보수"].add("incheon-institute:1329")
    print("// -되다 파생 용언의 앞 성분과 출처.")
    print("&[")
    for host, source_ids in sorted(references.items()):
        print(f'    "{host}", // {" | ".join(sorted(source_ids))}')
    print("]")


if __name__ == "__main__":
    main()
