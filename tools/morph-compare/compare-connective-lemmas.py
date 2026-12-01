"""Compare the lemma evidence on each frozen vowel-connective target."""

import argparse
import csv
import json
import re
from collections import Counter, defaultdict
from pathlib import Path


def rows(path):
    with path.open(encoding="utf-8", newline="") as source:
        return list(csv.DictReader(source, delimiter="\t"))


def component_inflections(path, targets):
    lemmas = defaultdict(set)
    with path.open(encoding="utf-8", newline="") as source:
        for fields in csv.reader(source):
            surface, _, _, _, _, _, _, _, kind, _, end, expression = fields
            if kind != "Inflect" or end != "EC" or surface not in targets:
                continue
            head, _, _ = expression.partition("+")
            stem, pos, _ = head.split("/")
            if pos in {"VV", "VA"}:
                lemmas[surface].add(f"{pos}:{stem}다")
    return lemmas


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixture", type=Path)
    parser.add_argument("observations", type=Path)
    parser.add_argument("--component-inflections", type=Path)
    args = parser.parse_args()

    observed = {row["id"]: row["records"] for row in rows(args.observations) if row["form"] == "NFC"}
    targets = [
        (case, re.findall(r"\w+", case["원문"])[int(case["어절"]) - 1])
        for case in rows(args.fixture)
    ]
    source = (
        component_inflections(args.component_inflections, {surface for _, surface in targets})
        if args.component_inflections else None
    )
    positions = {"Verb": "VV", "Adjective": "VA"}
    totals = defaultdict(Counter)
    for case, surface in targets:
        prefix = f'{case["어절"]}:Connective='
        generated, aligned = set(), set()
        for path in observed[case["id"]].split(","):
            if not path.startswith(prefix):
                continue
            payload = path.removeprefix(prefix)
            if payload.startswith("generated:"):
                _, lemma, pos, _ = payload.split(":")
                if pos in positions:
                    generated.add(f"{positions[pos]}:{lemma}")
            if "+aligned:" in payload:
                _, _, origin = payload.partition("+aligned:")
                lemma, pos = origin.split(":")
                aligned.add(f"{positions[pos]}:{lemma}")
        evidence = {"generated": generated, "aligned": aligned, "both": generated | aligned}
        if source is not None:
            evidence["inflect"] = source[surface]
            evidence["all"] = generated | aligned | source[surface]
        for name, candidates in evidence.items():
            score = totals[f'{case["분할"]} {name}']
            score["total"] += 1
            score["found"] += case["표제어"] in candidates
            score["alternatives"] += len(candidates - {case["표제어"]})
        print(json.dumps({"id": case["id"], "expected": case["표제어"],
                          "evidence": {key: sorted(values) for key, values in evidence.items()}},
                         ensure_ascii=False))
    print(json.dumps(totals, ensure_ascii=False, sort_keys=True))


if __name__ == "__main__":
    main()
