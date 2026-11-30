#!/usr/bin/env python3
"""접두사 분절과 -하다 결합이 모두 확인된 어기를 추출한다."""

import argparse
import csv
from collections import defaultdict
from pathlib import Path

from audit_doeda_hosts import OPENDICT_SHA256, STDICT_SHA256, hosts, load_catalog_records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stdict", type=Path, required=True)
    parser.add_argument("--opendict", type=Path, required=True)
    parser.add_argument("--cache-dir", type=Path, required=True)
    parser.add_argument("--components", type=Path, required=True)
    args = parser.parse_args()

    with args.components.open(encoding="utf-8", newline="") as source:
        aligned = {
            row[0] for row in csv.reader(source)
            if row[4] in {"XPN+XR", "XPN+XR+NNG"}
        }
    references = defaultdict(set)
    for source, snapshot, checksum in (
        ("stdict", args.stdict, STDICT_SHA256),
        ("opendict", args.opendict, OPENDICT_SHA256),
    ):
        for host, reference in load_catalog_records(
            source, snapshot, checksum, "item",
            lambda entry: (row for row in hosts(entry, source, "하다") if row[0] in aligned),
            args.cache_dir,
        ):
            references[host].add(reference)

    print("// 접두사 분절과 -하다 결합을 확인한 어기와 출처.")
    print("&[")
    for host, source_ids in sorted(references.items()):
        print(f'    "{host}", // {" | ".join(sorted(source_ids))}')
    print("]")


if __name__ == "__main__":
    main()
