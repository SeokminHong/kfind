"""Compare character evidence with the words that belong to the target predicate."""

import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from automatic import TOKEN, attach_core
from semantic import char_vector, cosine, read, read_examples, tokens


def scope(observation, target, text):
    ordinary = list(TOKEN.finditer(text))
    linked = {source for source, _ in attach_core(observation, target, ordinary)}
    subordinate = set()
    for edge in observation["edges"].split(","):
        if not edge.startswith("AdnominalHead:"):
            continue
        modifier, head = map(int, edge.split(":")[1].split(">"))
        if head not in linked or modifier >= target:
            continue
        subordinate.add(modifier)
        subordinate.update(source for source, _ in attach_core(observation, modifier, ordinary))
    return [word.group() for word in ordinary], subordinate, linked


def compare(archive, fixture, targets, native, frames_report=None):
    cases = read(fixture)
    ordinals = dict(tuple(line.split("\t")) for line in targets.read_text().splitlines())
    observations = {row["id"]: row for row in read(native) if row["form"] == "NFC"}
    frames = {}
    if frames_report is not None:
        for line in frames_report.read_text().splitlines():
            record = json.loads(line)
            frames[record["id"]] = record["methods"]
    keys = {row[field] for row in cases for field in ("gold", "competitor")}
    examples, _ = read_examples(archive, keys)
    reference = defaultdict(list)
    for identity, senses in examples.items():
        for definition, sentences in senses:
            reference[identity].append(char_vector(tokens(definition) + [
                word for sentence in sentences for word in tokens(sentence)
            ]))
    totals = Counter()
    for row in cases:
        target = int(ordinals[row["id"]])
        words, subordinate, linked = scope(observations[row["id"]], target, row["text"])
        vectors = {
            "characters": char_vector(word for i, word in enumerate(words, 1) if i != target),
            "scope": char_vector(word for i, word in enumerate(words, 1)
                                 if i != target and i not in subordinate),
            "supported_scope": char_vector(word for i, word in enumerate(words, 1)
                                           if i != target and (i not in subordinate or i in linked)),
            "bound": char_vector(words[i - 1] for i in linked),
        }
        choices = {}
        for method, context in vectors.items():
            gold, competitor = row["gold"], row["competitor"]
            a, b = [max((cosine(context, ref) for ref in reference[identity]), default=0)
                    for identity in (gold, competitor)]
            chosen = gold if a > b else competitor if b > a else None
            outcome = "deferred" if chosen is None else "correct" if chosen == gold else "wrong"
            choices[method] = chosen
            totals[row["split"], method, outcome] += 1
        methods = frames.get(row["id"], {}).copy()
        support = methods.get("scoped", {}).get("selected")
        agreement = choices["characters"] if choices["characters"] == choices["scope"] else None
        for method, selected in choices.items():
            methods[method] = {"selected": selected}
        for method, selected in {**choices, "agree": agreement}.items():
            if support is not None and selected not in {None, support}:
                selected = None
            elif support is not None:
                selected = support
            methods[f"combined-{method}"] = {"selected": selected}
        print(json.dumps({**row, "methods": methods, "excluded": sorted(subordinate)},
                         ensure_ascii=False))
    print(sorted(totals.items()), file=sys.stderr)


if __name__ == "__main__":
    compare(*map(Path, sys.argv[1:]))
