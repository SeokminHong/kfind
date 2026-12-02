"""Produce exact raw spans for the controlled recovery and contrast pairs."""

import csv
import json
from pathlib import Path


def main() -> None:
    with Path(__file__).with_name("paired.tsv").open(encoding="utf-8", newline="") as handle:
        for row in csv.DictReader(handle, delimiter="\t"):
            text = row["text"]
            target = row["target"]
            offset = text.index(target) if target else None
            if target and text.count(target) != 1:
                raise ValueError(f"{row['pair']} has an ambiguous control target")
            start = len(text[:offset].encode()) if offset is not None else None
            end = start + len(target.encode()) if start is not None else None
            payload = {
                "id": f"{row['pair']}:{row['side']}",
                "paired_case_id": row["pair"],
                "side": row["side"],
                "query": row["query"],
                "pos": row["pos"],
                "text": text,
                "expected": bool(target),
                "gold_byte_start": start,
                "gold_byte_end": end,
                "noise_origin": "synthetic",
                "noise_class": row["pair"],
            }
            if row["rule_id"]:
                payload["gold_rule_id"] = row["rule_id"]
                payload["gold_edit_cost"] = 1
            print(json.dumps(payload, ensure_ascii=False, sort_keys=True))


if __name__ == "__main__":
    main()
