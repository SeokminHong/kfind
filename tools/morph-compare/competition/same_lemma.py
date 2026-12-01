"""Compare dictionary entries which share both headword and part of speech."""

import csv
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from audit_predicate_frames import iter_entries
from nikl_import import direct_feat, normalize_headword
from semantic import CASE, POS, anchors, char_vector, cosine, read, tokens


def dictionary(archive, needed):
    entries = {}
    categories = defaultdict(set)
    for e in iter_entries(archive):
        lemma = e.find("./Lemma")
        if lemma is None:
            continue
        word, _ = normalize_headword(direct_feat(lemma, "writtenForm") or "")
        pos = POS.get(direct_feat(e, "partOfSpeech"))
        if pos is None:
            continue
        if pos == "NNG" and (category := direct_feat(e, "semanticCategory")):
            categories[word].add(category)
        identity = e.get("val")
        if identity in needed:
            senses = []
            for sense in e.findall("./Sense"):
                definition = direct_feat(sense, "definition") or ""
                examples = [x.get("val", "") for x in sense.findall('./SenseExample/feat[@att="example"]')]
                senses.append((definition, examples))
            entries[identity] = (word, pos, senses)
    return entries, categories


def predicate_evidence(mecab, wanted):
    evidence = defaultdict(set)
    for filename in ("VV.csv", "VA.csv", "Inflect.csv"):
        with (mecab / filename).open(encoding="utf-8", newline="") as source:
            for row in csv.reader(source):
                surface, _, _, _, pos, _, _, _, kind, _, _, expression = row
                if surface not in wanted:
                    continue
                if kind == "Inflect":
                    head = expression.partition("+")[0].split("/")
                    if len(head) == 3 and head[1] in {"VV", "VA"}:
                        evidence[surface].add((head[1], head[0]))
                elif pos in {"VV", "VA"}:
                    evidence[surface].add((pos, surface))
    return evidence


def vectors(words, nouns, predicates, categories):
    lexical = Counter()
    semantic = Counter()
    for word in words:
        for pos, stem in predicates.get(word, ()):
            lexical["predicate", pos, stem] += 1
        if word in nouns:
            lexical["nominal", word] += 1
            for cat in categories.get(word, ()):
                semantic["category", cat] += 1
    for _, noun in anchors(words, nouns):
        lexical["nominal", noun] += 1
        for cat in categories.get(noun, ()):
            semantic["category", cat] += 1
    return char_vector(words), lexical, lexical + semantic


def main():
    archive, mecab, fixture = map(Path, sys.argv[1:])
    cases = read(fixture)
    candidate_sets = {c["id"]: [c["entry"], *c["alternatives"].split(",")] for c in cases}
    needed = {entry for subset in candidate_sets.values() for entry in subset}
    entries, categories = dictionary(archive, needed)
    wanted = {word for c in cases for word in tokens(c["text"])}
    for _, _, senses in entries.values():
        for definition, examples in senses:
            wanted.update(tokens(definition + " " + " ".join(examples)))
    predicates = predicate_evidence(mecab, wanted)
    nominal_surfaces = wanted | {
        word[:-len(marker)]
        for word in wanted for marker in CASE
        if word.endswith(marker) and len(word) > len(marker)
    }
    with (mecab / "NNG.csv").open(encoding="utf-8", newline="") as source:
        nouns = {row[0] for row in csv.reader(source) if row[0] in nominal_surfaces}
    nouns.update(categories)
    reference = {}
    for entry, (_, _, senses) in entries.items():
        reference[entry] = [
            vectors(tokens(definition + " " + " ".join(examples)), nouns, predicates, categories)
            for definition, examples in senses
        ]
    totals = Counter()
    for case in cases:
        candidates = candidate_sets[case["id"]]
        forms = {entries[entry][:2] for entry in candidates}
        if len(forms) != 1 or any(pos != case["pos"] for _, pos in forms):
            raise ValueError(f"{case['id']}: expected one {case['pos']} headword, found {forms}")
        text = tokens(case["text"])
        text.pop(int(case["ordinal"]) - 1)
        context = vectors(text, nouns, predicates, categories)
        methods = {}
        for index, method in enumerate(("characters", "lemmas", "categories")):
            scores = {entry: max((cosine(context[index], variation[index])
                                  for variation in reference[entry]), default=0) for entry in candidates}
            best = max(scores.values(), default=0)
            winners = [entry for entry, score in scores.items() if score > 0 and score == best]
            selected = winners[0] if len(winners) == 1 else None
            outcome = "deferred" if selected is None else "correct" if selected == case["entry"] else "wrong"
            totals[case["pos"], method, outcome] += 1
            methods[method] = {"selected": selected, "outcome": outcome, "score": scores}
        print(json.dumps({**case, "methods": methods}, ensure_ascii=False))
    print(sorted(totals.items()), file=sys.stderr)


if __name__ == "__main__":
    main()
