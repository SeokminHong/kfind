"""Score every returned UTF-8 range against the document annotations."""

import argparse
from collections import Counter
import json
from pathlib import Path

from evaluate import load_json, load_jsonl, validate_profile_results, with_metrics


def score(cases, profile):
    confusion = Counter(tp=0, fp=0, tn=0, fn=0)
    differences = []
    for case, observed in zip(cases, profile["results"], strict=True):
        text = case["text"].encode()
        gold = {tuple(span) for span in case["reviewed_spans"]}
        predicted = {(span["byte_start"], span["byte_end"]) for span in observed["spans"]}
        missing = gold - predicted
        unexpected = predicted - gold
        confusion["tp"] += len(gold & predicted)
        confusion["fp"] += len(unexpected)
        confusion["fn"] += len(missing)
        confusion["tn"] += int(not gold and not predicted)
        if missing or unexpected:
            def forms(ranges):
                return [{"span": [start, end], "text": text[start:end].decode()}
                        for start, end in sorted(ranges)]

            differences.append({"id": case["id"], "fn": forms(missing), "fp": forms(unexpected)})
    return {"metrics": with_metrics(confusion), "differences": differences}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("annotations", type=Path)
    parser.add_argument("results", nargs="+", type=Path)
    args = parser.parse_args()
    cases = load_jsonl(args.annotations)
    data = {}
    for path in args.results:
        profile = load_json(path)
        validate_profile_results(str(path), profile, cases)
        data[str(path)] = score(cases, profile)
    print(json.dumps(data, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
