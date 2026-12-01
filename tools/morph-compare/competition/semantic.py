"""Compare character, lexical and semantic evidence in dictionary example anchors."""

import csv
import json
import math
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

from audit_predicate_frames import iter_entries
from nikl_import import direct_feat, normalize_headword


HANGUL = re.compile("[가-힣]+")
CASE = {
    "에서": "locative", "에게": "dative", "한테": "dative", "께": "dative",
    "으로": "instrument", "로": "instrument", "에": "locative",
    "을": "object", "를": "object", "이": "subject", "가": "subject",
}
POS = {"동사": "VV", "형용사": "VA", "명사": "NNG"}


def tokens(text):
    return HANGUL.findall(text)


def char_vector(words):
    return Counter(word[i:i + 2] for word in words for i in range(len(word) - 1))


def anchors(words, nouns):
    for word in words:
        for marker, case in CASE.items():
            if not word.endswith(marker) or len(word) == len(marker):
                continue
            noun = word[:-len(marker)]
            if noun not in nouns:
                continue
            final = (ord(noun[-1]) - ord("가")) % 28
            if (
                (marker in {"이", "을"} and not final)
                or (marker in {"가", "를"} and final)
                or (marker == "로" and final not in {0, 8})
                or (marker == "으로" and final in {0, 8})
            ):
                continue
            yield case, noun
            break


def lexical_vector(words, nouns, categories):
    result = Counter()
    for role, noun in anchors(words, nouns):
        result["lemma", role, noun] += 1
        for category in categories.get(noun, ()):
            result["category", role, category] += 1
    return result


def cosine(left, right):
    dot = sum(a * right.get(key, 0) for key, a in left.items())
    return dot / math.sqrt(sum(a * a for a in left.values()) * sum(b * b for b in right.values())) if dot else 0


def read(path):
    with path.open(encoding="utf-8", newline="") as source:
        return list(csv.DictReader(source, delimiter="\t"))


def read_examples(archive, needed):
    examples, categories = defaultdict(list), defaultdict(set)
    for entry in iter_entries(archive):
        pos = POS.get(direct_feat(entry, "partOfSpeech"))
        lemma = entry.find("./Lemma")
        if pos is None or lemma is None:
            continue
        written, _ = normalize_headword(direct_feat(lemma, "writtenForm") or "")
        if pos == "NNG":
            category = direct_feat(entry, "semanticCategory")
            if category:
                categories[written].add(category)
        key = f"{pos}:{written}"
        if key not in needed:
            continue
        for sense in entry.findall("./Sense"):
            texts = [x.get("val", "") for x in sense.findall('./SenseExample/feat[@att="example"]')]
            examples[key].append((direct_feat(sense, "definition") or "", texts))
    return examples, categories


def main():
    archive, fixture, target_ordinals, mecab_nouns = map(Path, sys.argv[1:5])
    cases = read(fixture)
    ordinals = dict(tuple(row.split("\t")) for row in target_ordinals.read_text().splitlines())
    needed = {key for row in cases for key in (row["gold"], row["competitor"])}
    samples, categories = read_examples(archive, needed)
    if sys.argv[5:] == ["--examples"]:
        for key in sorted(samples):
            for sense, (_, texts) in enumerate(samples[key]):
                for number, example in enumerate(texts):
                    if 2 <= len(tokens(example)) and len(example) <= 40:
                        print(json.dumps({"id": f"{key}/{sense}/{number}", "identity": key,
                                          "sense": sense, "text": example}, ensure_ascii=False))
        return
    with mecab_nouns.open(encoding="utf-8", newline="") as source:
        nouns = {row[0] for row in csv.reader(source) if HANGUL.fullmatch(row[0])} | categories.keys()
    reference = defaultdict(list)
    for identity, senses in samples.items():
        for definition, texts in senses:
            flattened = [word for text in texts for word in tokens(text)]
            reference[identity].append((
                char_vector(tokens(definition) + flattened),
                lexical_vector(flattened, nouns, categories),
            ))
    totals = defaultdict(Counter)
    for row in cases:
        words = tokens(row["text"])
        words.pop(int(ordinals[row["id"]]) - 1)
        lexical = lexical_vector(words, nouns, categories)
        lexical_only = Counter({k: v for k, v in lexical.items() if k[0] == "lemma"})
        char = char_vector(words)
        scores = {}
        for identity in (row["gold"], row["competitor"]):
            keys = ("characters", "lemmas", "categories")
            scores[identity] = {key: 0 for key in keys}
            for chars, lex in reference[identity]:
                only = Counter({k: v for k, v in lex.items() if k[0] == "lemma"})
                for key, value in zip(keys, (cosine(char, chars), cosine(lexical_only, only),
                                             cosine(lexical, lex)), strict=True):
                    scores[identity][key] = max(scores[identity][key], value)
        choices = {}
        for key in ("characters", "lemmas", "categories", "agreement"):
            gold, competitor = row["gold"], row["competitor"]
            if key == "agreement":
                chosen = choices["lemmas"] if choices["lemmas"] == choices["categories"] else None
            else:
                a, b = scores[gold][key], scores[competitor][key]
                chosen = gold if a > b else competitor if b > a else None
            choices[key] = chosen
            outcome = "deferred" if chosen is None else "correct" if chosen == gold else "wrong"
            totals[row["split"], key][outcome] += 1
        print(json.dumps({"id": row["id"], "choices": choices, "scores": scores}, ensure_ascii=False))
    print({split + " " + key: dict(values) for (split, key), values in totals.items()}, file=sys.stderr)


if __name__ == "__main__":
    main()
