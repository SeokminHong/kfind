"""Compare role rankers with direction and competition of observed attachments."""

import argparse
import json
from collections import defaultdict
from pathlib import Path

from role_selection import assess, fit, fit_linear, rows, samples, split_items


def graph_features(row):
    direct = defaultdict(set)
    unresolved = defaultdict(set)
    for column, observations in (("edges", direct), ("unresolved_edges", unresolved)):
        for item in split_items(row[column]):
            kind, pair = item.split(":")
            left, right = map(int, pair.split(">"))
            observations[left, kind, "out"].add(right)
            observations[right, kind, "in"].add(left)

    result = defaultdict(set)
    for (token, relation, direction), destinations in direct.items():
        feature = f"{direction}:{relation}"
        result[token].add(f"direct:{feature}")
        if len(destinations) > 1:
            result[token].add(f"competing:{feature}")
        if unresolved[token, relation, direction] - destinations:
            result[token].add(f"uncertain-other:{feature}")
    return result


def annotated_samples(fixture, observations, add_direct):
    observed = {
        row["id"]: graph_features(row)
        for row in rows(observations) if row["form"] == "NFC"
    } if add_direct else {}
    for sentence, token, gold, candidates, direct, unresolved, features in samples(
            fixture, observations, "all"):
        if add_direct:
            features.update(observed[sentence][token])
        yield sentence, token, gold, candidates, direct, unresolved, features


parser = argparse.ArgumentParser(description=__doc__)
for name in ("train", "train_observations", "test", "test_observations"):
    parser.add_argument(name, type=Path)
args = parser.parse_args()
for add_direct in (False, True):
    train = list(annotated_samples(args.train, args.train_observations, add_direct))
    test = list(annotated_samples(args.test, args.test_observations, add_direct))
    result = assess(test, fit(train), fit_linear(train))
    print(json.dumps({"features": "direct-competition" if add_direct else "relative",
                      "tokens": len(test), "results": result}, ensure_ascii=False))
