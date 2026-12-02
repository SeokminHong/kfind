"""Score the overt extent and nominal head of marked relative clauses."""

import argparse
import json
import unicodedata
from collections import Counter, defaultdict
from pathlib import Path

from role_selection import rows


def edges(text):
    for item in text.split(","):
        if item:
            kind, bounds = item.split(":")
            left, right = map(int, bounds.split(">"))
            yield kind, left, right


def starts(available, predicate):
    arguments = defaultdict(set)
    modifiers = defaultdict(set)
    for kind, left, right in available:
        if kind in {"NominativePredicate", "AccusativePredicate",
                    "GoAuxiliary", "ResultStateAuxiliary", "VowelAuxiliary", "NegativeAuxiliary"}:
            arguments[right].add(left)
        elif kind in {"DeterminerHead", "GenitiveHead"}:
            modifiers[right].add(left)
    attached = arguments[predicate]
    leftmost = min(attached, default=predicate)
    covered = {predicate, *attached}
    pending = list(attached)
    while pending:
        target = pending.pop()
        for token in (arguments[target] | modifiers[target]) - covered:
            covered.add(token)
            pending.append(token)
    return leftmost, min(covered)


def token_spans(text):
    start = None
    for offset, char in enumerate(text + " "):
        if char == "_" or char.isalnum() or unicodedata.category(char).startswith("M"):
            if start is None:
                start = offset
        elif start is not None:
            yield start, offset
            start = None


def evaluate(fixture, corpus, observations):
    observed = {row["id"]: row for row in rows(observations) if row["form"] == "NFC"}
    texts = {row["id"]: row["text"] for row in rows(corpus)}
    totals = Counter()
    for row in rows(fixture):
        start, predicate, head = (int(row[key]) for key in ("start", "predicate", "head"))
        actual = observed[row["id"]]
        if "relative_constituents" in actual:
            candidates = [
                (int(bounds.split("..", 1)[0]), item.endswith("?"))
                for item in actual["relative_constituents"].split(",")
                if (bounds := item.removesuffix("?")).endswith(f"..{predicate}>{head}")
            ]
            totals["constituent_heads"] += bool(candidates)
            totals["constituent_exact"] += any(left == start for left, _ in candidates)
            totals["constituent_exact_without_conflict"] += (start, False) in candidates
            if candidates and not any(left == start for left, _ in candidates):
                totals["constituent_too_long"] += min(left for left, _ in candidates) < start
                totals["constituent_too_short"] += min(left for left, _ in candidates) > start
        confirmed = set(edges(actual["edges"]))
        relative = ("AdnominalHead", predicate, head)
        totals["heads"] += relative in confirmed
        totals["total"] += 1
        if relative not in confirmed:
            continue
        direct, expanded = starts(confirmed, predicate)
        text = texts[row["id"]]
        units = list(token_spans(text))

        def adjacent_to_previous(ordinal):
            if ordinal <= 1:
                return False
            between = text[units[ordinal - 2][1]:units[ordinal - 1][0]]
            return all(char.isspace() and char not in "\n\r\u2028\u2029" for char in between)

        local_adverbs = set()
        for record in actual["records"].split(","):
            if ":Adverbial=" in record and record.endswith(":MAG"):
                token, _ = record.split(":", 1)
                local_adverbs.add(int(token))
        adjacent = expanded
        while adjacent - 1 in local_adverbs and adjacent_to_previous(adjacent):
            adjacent -= 1
        # Treat bare nominal and adverbial predecessors as a wider hypothesis.
        expandable = set()
        for record in actual["records"].split(","):
            index, colon, description = record.partition(":")
            if colon and (
                description.startswith("Adverbial=")
                or (description.startswith("Nominal=") and description.endswith((":NNP", ":NNG")))
            ):
                expandable.add(int(index))
        broad = adjacent
        while broad - 1 in expandable and adjacent_to_previous(broad):
            broad -= 1
        totals["direct_exact"] += direct == start
        totals["expanded_exact"] += expanded == start
        totals["expanded_too_short"] += expanded > start
        totals["expanded_too_long"] += expanded < start
        totals["adjacent_exact"] += adjacent == start
        totals["adjacent_too_short"] += adjacent > start
        totals["adjacent_too_long"] += adjacent < start
        totals["broad_exact"] += broad == start
        totals["broad_too_short"] += broad > start
        totals["broad_too_long"] += broad < start
    return totals


def argument_evidence(fixture, observations):
    observed = {row["id"]: row for row in rows(observations) if row["form"] == "NFC"}
    totals = defaultdict(Counter)
    for row in rows(fixture):
        actual = observed[row["id"]]
        edge = (row["relation"], int(row["left"]), int(row["right"]))
        if edge in set(edges(actual["edges"])):
            state = "direct"
        elif edge in set(edges(actual["unresolved_edges"])):
            state = "unresolved"
        else:
            state = "absent"
        totals[row["judgment"]][state] += 1
    return totals


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("fixture", "corpus", "observations"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--argument-gold", type=Path)
    args = parser.parse_args()
    result = evaluate(args.fixture, args.corpus, args.observations)
    if args.argument_gold:
        result["arguments"] = argument_evidence(args.argument_gold, args.observations)
    print(json.dumps(result, ensure_ascii=False))
