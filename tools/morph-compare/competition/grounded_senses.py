"""Build dictionary-sense argument profiles from exact target and local relations."""

import json
import sys
import unicodedata
from collections import Counter, defaultdict
from importlib import import_module
from pathlib import Path

from automatic import TOKEN, read
from semantic import cosine
import same_lemma
arguments = import_module("grounded-semantic").arguments


def examples(archive, fixture):
    cases = read(fixture)
    needed = {part for row in cases for part in [row["entry"], *row["alternatives"].split(",")]}
    entries, _ = same_lemma.dictionary(archive, needed)
    for entry, (lemma, pos, senses) in sorted(entries.items()):
        for sense, (_, usage) in enumerate(senses):
            for index, example in enumerate(usage):
                example = unicodedata.normalize("NFC", example.strip())
                if (not example or len(example) > 60 or len(unicodedata.normalize("NFD", example).encode()) > 250
                        or any(ch in example for ch in "\t\r\n")):
                    continue
                print(json.dumps({"id": f"d{entry}-{sense}-{index}", "identity": f"{pos}:{lemma}",
                                  "entry": entry, "sense": sense, "text": example}, ensure_ascii=False))


def inverse_arguments(observation, target, text, predicates):
    words = [match.group() for match in TOKEN.finditer(text)]
    result = Counter()
    for edge in observation["edges"].split(","):
        kind, _, span = edge.partition(":")
        if kind not in {"NominativePredicate", "AccusativePredicate"}:
            continue
        start, end = map(int, span.split(">"))
        if start != target:
            continue
        for pos, stem in predicates.get(words[end - 1], ()):
            result[kind, pos, stem] += 1
    return result


def scope(row, observation, predicates):
    if row["identity"].startswith("NNG:"):
        values = inverse_arguments(observation, int(row["ordinal"]), row["text"], predicates)
        return values, values
    return arguments(observation, int(row["ordinal"]), row["text"])


def observations(path):
    return {row["id"]: row for row in read(path) if row["form"] == "NFC"}


def score(mecab, fixture, target_inventory, usage_file, usage_inventory):
    cases = read(fixture)
    examples = [json.loads(line) for line in usage_file.read_text().splitlines()]
    target_obs, usage_obs = observations(target_inventory), observations(usage_inventory)
    token_surfaces = {token.group() for row in (*cases, *examples) for token in TOKEN.finditer(row["text"])}
    predicates = same_lemma.predicate_evidence(mecab, token_surfaces)
    profiles = defaultdict(lambda: (Counter(), Counter()))
    for example in examples:
        if example["id"] not in usage_obs:
            continue
        context = scope(example, usage_obs[example["id"]], predicates)
        for profile, evidence in zip(profiles[example["entry"], example["sense"]], context, strict=True):
            profile.update(evidence)
    totals = Counter()
    for row in cases:
        context = scope({**row, "identity": row["pos"] + ":"}, target_obs[row["id"]], predicates)
        candidates = [row["entry"], *row["alternatives"].split(",")]
        methods = {}
        for index, method in enumerate(("core", "expanded")):
            scores = {entry: max((cosine(context[index], v[index])
                                  for (source, _), v in profiles.items() if source == entry),
                                 default=0) for entry in candidates}
            best = max(scores.values())
            winners = [entry for entry in scores if scores[entry] == best and best > 0]
            selected = winners[0] if len(winners) == 1 else None
            result = ("deferred" if selected is None else
                      "correct" if selected == row["entry"] else "wrong")
            totals[row["pos"], method, result] += 1
            methods[method] = {"selected": selected, "outcome": result, "score": scores}
        print(json.dumps({**row, "methods": methods}, ensure_ascii=False))
    print(f"{len(usage_obs)}/{len(examples)} usage relations", sorted(totals.items()), file=sys.stderr)


if __name__ == "__main__":
    operation, *paths = sys.argv[1:]
    {"examples": examples, "score": score}[operation](*map(Path, paths))
