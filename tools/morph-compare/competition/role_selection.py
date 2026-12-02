"""Compare observable roles and a type-only categorical role ranker."""

import argparse
import csv
import json
import math
import re
from collections import Counter, defaultdict
from pathlib import Path


LEFT = {
    "NominativePredicate": "Subject", "AccusativePredicate": "Object",
    "AdnominalHead": "Adnominal", "DeterminerHead": "Determiner",
    "GenitiveHead": "Genitive",
}
AUXILIARY = {"GoAuxiliary", "VowelAuxiliary", "ResultStateAuxiliary", "NegativeAuxiliary"}


def rows(path):
    with path.open(newline="", encoding="utf8") as source:
        return list(csv.DictReader(source, delimiter="\t"))


def split_items(value):
    return filter(None, value.split(","))


def roles(value):
    result = defaultdict(set)
    for item in split_items(value):
        pos, role = item.split(":")
        result[int(pos)].add(role)
    return result


def evidence(value):
    result = defaultdict(set)
    for item in split_items(value):
        relation, pair = item.split(":")
        left, right = map(int, pair.split(">"))
        if relation in LEFT:
            result[left].add(LEFT[relation])
        elif relation in AUXILIARY:
            result[left].add("Connective")
            result[right].add("Auxiliary")
    return result


def relative_features(observation, policy):
    features = defaultdict(set)
    if policy == "none":
        return features
    for item in split_items(observation["relative_constituents"]):
        start, predicate, head, uncertain = re.fullmatch(r"(\d+)\.\.(\d+)>(\d+)(\??)", item).groups()
        if uncertain and policy == "confirmed":
            continue
        state = "unresolved" if uncertain else "supported"
        features[int(predicate)].add(f"{state}:relative-predicate")
        features[int(head)].add(f"{state}:relative-nominal-head")
        if start != predicate:
            features[int(start)].add(f"{state}:relative-left-extent")
    return features


def samples(fixture, observations, constituents="none"):
    observed = {row["id"]: row for row in rows(observations) if row["form"] == "NFC"}
    for row in rows(fixture):
        gold = roles(row["roles"])
        actual = observed[row["id"]]
        candidates = roles(actual["roles"])
        unconfirmed = roles(actual["unresolved_roles"])
        token_count = len(re.findall(r"\w+", row["text"]))
        confirmed, uncertain = (evidence(actual[key]) for key in ("edges", "unresolved_edges"))
        structural = relative_features(actual, constituents)
        for at, expected in gold.items():
            if len(expected) != 1:
                raise ValueError(f"{row['id']} has multiple expected roles at {at}")
            allowed = candidates[at]
            features = {
                f"possible:{role}" for role in allowed
            } | {
                f"supported:{role}" for role in confirmed[at] & allowed
            } | {
                f"uncertain:{role}" for role in (uncertain[at] & allowed) - confirmed[at]
            } | {
                f"previous-syntax:{role}" for role in (candidates[at - 1] & {"Adnominal", "Connective", "Auxiliary"})
            } | {
                f"next-syntax:{role}" for role in (candidates[at + 1] & {"Nominal", "Subject", "Object", "Auxiliary"})
            }
            if at == 1:
                features.add("first")
            if at == token_count:
                features.add("last")
            if allowed and allowed <= unconfirmed[at]:
                features.add("unconfirmed-morphology")
            features.update(structural[at])
            yield row["id"], at, next(iter(expected)), allowed, confirmed[at], uncertain[at], features


def fit(dataset):
    sizes = Counter()
    occurrences = defaultdict(Counter)
    for _, _, expected, choices, _, _, features in dataset:
        if expected not in choices or "unconfirmed-morphology" in features:
            continue
        sizes[expected] += 1
        occurrences[expected].update(features)
    vocabulary = sorted({key for counts in occurrences.values() for key in counts})
    return sizes, occurrences, vocabulary


def rank(learned, features, choices):
    sizes, occurrences, vocabulary = learned
    found = {}
    for role in choices:
        size = sizes[role]
        log_score = math.log(size + 1)
        for feature in vocabulary:
            hits = occurrences[role][feature]
            count = hits if feature in features else size - hits
            log_score += math.log((count + 1) / (size + 2))
        found[role] = log_score
    return probability_rank(found)


def probability_rank(scores):
    if not scores:
        return None, 0
    maximum = max(scores.values())
    winners = [role for role, weight in scores.items() if weight == maximum]
    if len(winners) != 1:
        return None, 0
    return winners[0], 1 / sum(math.exp(v - maximum) for v in scores.values())


def linear_scores(weights, features, choices):
    return {label: sum(weights[label][key] for key in features) for label in sorted(choices)}


def fit_linear(dataset):
    known = [(expected, sorted(choices), sorted(features | {"bias"}))
             for _, _, expected, choices, _, _, features in dataset
             if expected in choices and "unconfirmed-morphology" not in features]
    classes = sorted({choice for _, choices, _ in known for choice in choices})
    weights = defaultdict(Counter)
    for _ in range(120):
        gradient = defaultdict(Counter)
        for expected, choices, features in known:
            logits = linear_scores(weights, features, choices)
            peak = max(logits.values())
            normalizer = sum(math.exp(logit - peak) for logit in logits.values())
            for role, logit in logits.items():
                error = (role == expected) - math.exp(logit - peak) / normalizer
                for feature in features:
                    gradient[role][feature] += error
        for label in classes:
            for feature, delta in gradient[label].items():
                weights[label][feature] = 0.99 * weights[label][feature] + 0.45 * delta / len(known)
    return weights


def assess(dataset, learned, weights):
    result = defaultdict(Counter)
    for _, _, expected, choices, confirmed, uncertain, features in dataset:
        def unique(values):
            return next(iter(values)) if len(values) == 1 else None

        predictions = [
            ("rank", rank(learned, features, choices)),
            ("linear", probability_rank(linear_scores(weights, sorted(features | {"bias"}), choices))),
        ]
        supported_choices = confirmed & choices
        unresolved_conflict = (uncertain & choices) - supported_choices
        options = {
            "morphology": unique(choices),
            "relations": unique(supported_choices or choices),
            "open_conflict": unique(supported_choices or choices)
            if not supported_choices or not unresolved_conflict else None,
        }
        for name, (best, confidence) in predictions:
            for minimum in (0.5, 0.7, 0.8, 0.9, 0.95, 0.97, 0.99):
                options[f"{name}_{minimum:g}"] = best if confidence >= minimum else None
        for method, selected in options.items():
            if "unconfirmed-morphology" in features:
                selected = None
            counts = result[method]
            counts["valid_candidate"] += expected in choices
            counts["lost_valid"] += selected is not None and selected != expected and expected in choices
            counts["true_negative"] += len(choices - {expected}) - (
                selected is not None and selected != expected
            )
            counts["abstain" if selected is None else "correct" if selected == expected else "wrong"] += 1
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("train", "training_observations", "test", "test_observations"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--relative-constituents", choices=("none", "confirmed", "all"), default="none")
    args = parser.parse_args()
    development = list(samples(args.train, args.training_observations, args.relative_constituents))
    evaluation = samples(args.test, args.test_observations, args.relative_constituents)
    result = assess(evaluation, fit(development), fit_linear(development))
    print(json.dumps(result, ensure_ascii=False, indent=2))
