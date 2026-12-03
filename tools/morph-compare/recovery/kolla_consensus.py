"""Compare KoLLA v2.0 source text with KSL and export reviewed spelling queries."""

import argparse
import csv
import hashlib
import json
import re
import sys
import unicodedata
from pathlib import Path

from ksl_fixture import DIGESTS, source_rows


SOURCE_SHA256 = "d848bac8095bf4280e9c8f6bb7ef2733434cf0eb2c2977d34fd4a0eb6c061ed4"


def comparable_text(text: str) -> str:
    return "".join(unicodedata.normalize("NFC", text).split())


def is_single_jamo_edit(raw: str, corrected: str) -> bool:
    left, right = (unicodedata.normalize("NFD", text) for text in (raw, corrected))
    if left == right or abs(len(left) - len(right)) > 1:
        return False
    difference = next(
        (index for index, (a, b) in enumerate(zip(left, right)) if a != b),
        min(len(left), len(right)),
    )
    left_tail = difference + (len(left) >= len(right))
    right_tail = difference + (len(right) >= len(left))
    return left[left_tail:] == right[right_tail:]


def read_consensus(path: Path) -> tuple[list[str], dict[tuple[int, int], str], dict[str, int]]:
    source = path.read_bytes()
    if hashlib.sha256(source).hexdigest() != SOURCE_SHA256:
        raise ValueError("KoLLA v2.0 source checksum mismatch")
    sentences = []
    corrections = {}
    counts = {"agreed": 0, "single_token": 0, "hangul_only": 0, "single_jamo": 0}
    for record, block in enumerate(source.decode().strip().split("\n\n"), 1):
        sentence, *annotations = block.splitlines()
        if not sentence.startswith("S "):
            raise ValueError(f"missing source sentence in record {record}")
        text = sentence[2:]
        sentences.append(text)
        tokens = text.split(" ")
        votes = {}
        for annotation in annotations:
            if not annotation.startswith("A "):
                raise ValueError(f"invalid annotation in record {record}")
            bounds, kind, corrected, _, _, annotator = annotation[2:].split("|||")
            if kind == "R:SPELL":
                votes.setdefault((bounds, corrected), set()).add(annotator)
        for (bounds, corrected), annotators in votes.items():
            if annotators != {"0", "1"}:
                continue
            counts["agreed"] += 1
            start, end = map(int, bounds.split())
            if not 0 <= start < end <= len(tokens):
                raise ValueError(f"invalid spelling edit range in record {record}")
            if end - start != 1 or " " in corrected:
                continue
            counts["single_token"] += 1
            if not all(re.fullmatch("[가-힣]+", token) for token in (tokens[start], corrected)):
                continue
            counts["hangul_only"] += 1
            if is_single_jamo_edit(tokens[start], corrected):
                counts["single_jamo"] += 1
                corrections[record, start] = corrected
    return sentences, corrections, counts


def reviewed_cases(path: Path, sentences: list[str], corrections: dict[tuple[int, int], str]):
    with path.open(encoding="utf-8", newline="") as source:
        for row in csv.DictReader(source, delimiter="\t"):
            record, token_index = int(row["record"]), int(row["token"])
            corrected = corrections[record, token_index]
            text = sentences[record - 1]
            tokens = text.split(" ")
            start = sum(len(token.encode()) + 1 for token in tokens[:token_index])
            raw_token = tokens[token_index].encode()
            lexical_bytes = int(row["lexical_bytes"]) if row.get("lexical_bytes") else len(raw_token)
            if not 0 < lexical_bytes <= len(raw_token):
                raise ValueError(f"invalid reviewed span in record {record}")
            raw_token[:lexical_bytes].decode()
            yield {
                "id": f"kolla:{record}:{token_index}:{row['query']}",
                "query": row["query"],
                "pos": row["pos"],
                "text": text,
                "expected": True,
                "gold_byte_start": start,
                "gold_byte_end": start + lexical_bytes,
                "observed_byte_start": start,
                "observed_byte_end": start + len(raw_token),
                "canonical_excerpt": corrected,
                "noise_class": "hangul-typo",
            }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kolla_m2", type=Path)
    parser.add_argument("ksl_dir", type=Path)
    parser.add_argument("--reviews", type=Path)
    args = parser.parse_args()
    sentences, corrections, counts = read_consensus(args.kolla_m2)
    ksl = {
        split: {comparable_text(text) for text in source_rows(args.ksl_dir, split)[1].values()}
        for split in DIGESTS
    }
    ksl["all"] = set().union(*ksl.values())
    cases = list(reviewed_cases(args.reviews, sentences, corrections)) if args.reviews else []
    populations = {"sentences": sentences, "reviewed_cases": [case["text"] for case in cases]}
    for name, values in populations.items():
        normalized = [comparable_text(text) for text in values]
        overlap = {split: sum(text in source for text in normalized) for split, source in ksl.items()}
        summary = {
            "population": name,
            "rows": len(values),
            "unique_texts": len(set(normalized)),
            "ksl_overlap": overlap,
        }
        print(json.dumps(summary), file=sys.stderr)
    print(json.dumps({"consensus_spelling_edits": counts}), file=sys.stderr)
    for case in cases:
        print(json.dumps(case, ensure_ascii=False, separators=(",", ":")))


if __name__ == "__main__":
    main()
