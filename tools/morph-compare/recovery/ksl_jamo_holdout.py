"""Build the separated final-consonant holdout from KSL r2.18."""

import argparse
import csv
import json
from pathlib import Path
import unicodedata

from ksl_fixture import DIGESTS, LICENSE, author_group, source_rows


def normalize_sentence(text: str) -> str:
    return "".join(unicodedata.normalize("NFC", text).split())


def supports_edit(observed: str, canonical: str) -> bool:
    if observed[:-1] == canonical and "ㄱ" <= observed[-1] <= "ㅎ":
        return True
    source = unicodedata.normalize("NFD", observed)
    target = unicodedata.normalize("NFD", canonical)
    return target[:-1] == source and "ᆨ" <= target[-1] <= "ᇂ"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("source_dir", type=Path)
    parser.add_argument("excluded_cases", type=Path, nargs="+")
    args = parser.parse_args()
    excluded_rows = [
        json.loads(line)
        for path in args.excluded_cases
        for line in path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    excluded_authors = {author_group(row["sent_id"]) for row in excluded_rows}
    excluded_text = {normalize_sentence(row["text"]) for row in excluded_rows}
    sources = {split: source_rows(args.source_dir, split) for split in ("train", "test")}
    manifest = Path(__file__).with_name("ksl-jamo-holdout.tsv")
    with manifest.open(encoding="utf-8", newline="") as file:
        for row in csv.DictReader(file, delimiter="\t"):
            split, ident = row["source_split"], row["sent_id"]
            url, sentences = sources[split]
            sentence = sentences[ident]
            group = author_group(ident)
            if group in excluded_authors or normalize_sentence(sentence) in excluded_text:
                raise ValueError(f"{ident} overlaps an excluded author group or source sentence")
            observed, canonical = row["observed"], row["canonical"]
            if sentence.count(observed) != 1 or not supports_edit(observed, canonical):
                raise ValueError(f"{ident} does not have a unique annotated source edit")
            start = len(sentence[:sentence.index(observed)].encode())
            end = start + len(observed.encode())
            expected = row["expected"] == "1"
            print(json.dumps({
                "id": f"ksl-jamo:{ident}:{row['query']}",
                "sent_id": ident,
                "author_group": group,
                "text": sentence,
                "query": row["query"],
                "pos": row["pos"],
                "expected": expected,
                "gold_byte_start": start if expected else None,
                "gold_byte_end": end if expected else None,
                "observed_byte_start": start,
                "observed_byte_end": end,
                "canonical_excerpt": canonical,
                "source_url": url,
                "source_sha256": DIGESTS[split],
                "license": LICENSE,
                "noise_class": "hangul-typo",
                "noise_origin": "natural",
            }, ensure_ascii=False, sort_keys=True))


if __name__ == "__main__":
    main()
