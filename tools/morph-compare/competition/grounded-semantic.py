"""Compare dictionary noun matches linked to the searched predicate in each example."""

import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from automatic import BREAK, MARKERS, TOKEN, attach_core, get_roles, read
from semantic import cosine


def arguments(observation, target, text):
    tokens = list(TOKEN.finditer(text))
    core = Counter()
    for source, (role, particle) in attach_core(observation, target, tokens):
        token = tokens[source - 1].group()
        core[role, token.removesuffix(particle)] += 1
    oblique = Counter()
    roles = get_roles(observation)
    for source in range(target - 1, 0, -1):
        left, right = tokens[source - 1:source + 1]
        if BREAK.search(text[left.end():right.start()]):
            break
        token_roles = roles.get(source, set())
        if token_roles & {"Adnominal", "Connective", "Final"} and not token_roles & {"Adverbial", "Nominal", "Subject", "Object"}:
            break
        suffix = MARKERS.search(left.group())
        if "Adverbial" in token_roles and suffix and suffix[0] not in {"이", "가", "을", "를"}:
            oblique["oblique", left.group().removesuffix(suffix[0])] += 1
    return core, core + oblique


def main():
    fixture, target_ordinals, contrasts, examples, example_inventory = map(Path, sys.argv[1:])
    positions = dict(row.split("\t") for row in target_ordinals.read_text().splitlines())
    targets = {row["id"]: row for row in read(contrasts) if row["form"] == "NFC"}
    sources = {row["id"]: row for row in read(example_inventory) if row["form"] == "NFC"}
    reference = defaultdict(lambda: (Counter(), Counter()))
    for row in map(json.loads, examples.read_text().splitlines()):
        if row["id"] not in sources:
            continue
        vectors = arguments(sources[row["id"]], row["ordinal"], row["text"])
        prior = reference[row["identity"], row["sense"]]
        for previous, vector in zip(prior, vectors, strict=True):
            previous.update(vector)
    metrics = Counter()
    for row in read(fixture):
        gold, competing = row["gold"], row["competitor"]
        no, text = int(positions[row["id"]]), row["text"]
        evidence = arguments(targets[row["id"]], no, text)
        scores = {
            key: [max((cosine(observed, ref[i]) for (entry, _), ref in reference.items() if entry == key),
                      default=0) for i, observed in enumerate(evidence)]
            for key in (gold, competing)
        }
        choices = {}
        for i, method in enumerate(("core", "expanded")):
            a, b = scores[gold][i], scores[competing][i]
            winner = gold if a > b else competing if b > a else None
            result = "deferred" if winner is None else "correct" if winner == gold else "wrong"
            choices[method] = winner
            metrics[row["split"], method, result] += 1
        print(json.dumps({"id": row["id"], "choices": choices, "scores": scores}, ensure_ascii=False))
    print(len(sources), dict(metrics), file=sys.stderr)


if __name__ == "__main__":
    main()
