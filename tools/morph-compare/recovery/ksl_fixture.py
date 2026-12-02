"""Project reviewed KSL excerpts from fixed source files without storing sentences."""

from __future__ import annotations

import argparse
import csv
import hashlib
import json
from pathlib import Path
import re


REVISION = "r2.18"
LICENSE = "CC BY-SA 4.0"
ROOT = "https://github.com/UniversalDependencies/UD_Korean-KSL"
DIGESTS = {
    "train": "80659ebe423e6b39fdcd4a5eed3251de5f78b3ddede837f69cf98934e1f5c8bd",
    "dev": "b986979df5137ab1554e7c38a0d7257ce7182a7e76eb82b586610733a289e15b",
    "test": "62574d11b83f62217494a53fd2a7cbf75b7fc3fe5df74021a91e66df65149033",
}


def pilot_document_id(sent_id: str) -> str:
    if sent_id.startswith("KH-"):
        return "-".join(sent_id.split("-")[:2])
    if sent_id.startswith("KL-"):
        return "-".join(sent_id.split("-")[:3])
    if sent_id.startswith("ARG-"):
        return "_".join(sent_id.split("_")[:3])
    raise ValueError(f"no document grouping for {sent_id}")


def author_group(sent_id: str) -> str:
    if sent_id.startswith("ARG-"):
        return "_".join(sent_id.split("_")[:2])
    if sent_id.startswith("KL-H_"):
        return "KL-H_" + sent_id.split("_")[2]
    return pilot_document_id(sent_id)


def source_rows(source_dir: Path, split: str) -> tuple[str, dict[str, str]]:
    name = f"ko_ksl-ud-{split}.conllu"
    data = (source_dir / name).read_bytes()
    if hashlib.sha256(data).hexdigest() != DIGESTS[split]:
        raise ValueError(f"{name} checksum differs from {REVISION}")
    sentences = {}
    sent_id = None
    for line in data.decode("utf-8").splitlines():
        if line.startswith("# sent_id = "):
            sent_id = line.removeprefix("# sent_id = ")
            if sent_id in sentences:
                raise ValueError(f"duplicate sentence {sent_id}")
            sentences[sent_id] = ""
        elif sent_id is not None and line.startswith("# text = "):
            sentences[sent_id] = line.removeprefix("# text = ")
        elif not line:
            sent_id = None
    return f"{ROOT}/blob/{REVISION}/{name}", sentences


def fixture(source_dir: Path, reviews: Path, split: str) -> list[dict[str, object]]:
    sources = {key: source_rows(source_dir, key) for key in DIGESTS}
    excluded = {pilot_document_id(key) for key in sources["test"][1]}
    test_authors = {author_group(key) for key in sources["test"][1]}
    normalize = lambda text: re.sub(r"\s+", "", text)
    test_text = {normalize(text) for text in sources["test"][1].values() if text}
    partitions = {"train": set(), "dev": set(), "reserve": set()}
    pilot_lemmas = set()
    reserve_lemmas = set()
    pilot_authors = set()
    pilot_text = set()
    reserve_text = set()
    rows = []
    with reviews.open(encoding="utf-8", newline="") as review:
        for row in csv.DictReader(review, delimiter="\t"):
            partition = row["split"]
            sent_id = row["sent_id"]
            source_split = "dev" if partition == "dev" else "train"
            author = author_group(sent_id)
            url, sentences = sources[source_split]
            text = sentences[sent_id]
            document = pilot_document_id(sent_id)
            if partition == "reserve":
                if author in test_authors or normalize(text) in test_text:
                    raise ValueError(f"{sent_id} shares an author group or sentence with test")
                document = author
                reserve_lemmas.add(row["query"])
                reserve_text.add(normalize(text))
            elif document in excluded:
                raise ValueError(f"{sent_id} shares a document with the existing Robust fixture")
            else:
                pilot_authors.add(author)
                pilot_lemmas.add(row["query"])
                pilot_text.add(normalize(text))
            partitions[partition].add(document)
            if partition != split:
                continue
            observed = row["observed"]
            target = row["target"]
            if text.count(observed) != 1 or observed.count(target) != 1:
                raise ValueError(f"{sent_id} excerpt is absent or ambiguous")
            start = text.index(observed) + observed.index(target)
            raw_start = len(text[:start].encode())
            raw_end = raw_start + len(target.encode())
            if row["expected"] not in {"1", "0"}:
                raise ValueError(f"{sent_id} expected must be 0 or 1")
            expected = row["expected"] == "1"
            rows.append({
                "id": f"ksl-{split}:{sent_id}:{raw_start}:{row['query']}",
                "source_id": "ud-korean-ksl",
                "source_url": url,
                "source_revision": REVISION,
                "source_sha256": DIGESTS[source_split],
                "license": LICENSE,
                "document_id": document,
                "sent_id": sent_id,
                "text": text,
                "query": row["query"],
                "pos": row["pos"],
                "fine_pos": row["fine_pos"],
                "expected": expected,
                "gold_byte_start": raw_start if expected else None,
                "gold_byte_end": raw_end if expected else None,
                "observed_byte_start": raw_start,
                "observed_byte_end": raw_end,
                "noise_origin": "natural",
                "noise_class": row["noise_class"],
                "canonical_excerpt": row["canonical"],
                "alternative": row["alternative"],
                "annotation": "source-anchored excerpt review",
            })
    if partitions["train"] & partitions["dev"]:
        raise ValueError("review partitions share a source document")
    if partitions["reserve"] & pilot_authors or reserve_lemmas & pilot_lemmas or reserve_text & pilot_text:
        raise ValueError("reserve overlaps the pilot's author groups, lemmas or sentences")
    return rows


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("source_dir", type=Path)
    parser.add_argument("split", choices=("train", "dev", "reserve"))
    parser.add_argument("--reviews", type=Path, default=Path(__file__).with_name("ksl-review.tsv"))
    args = parser.parse_args()
    for row in fixture(args.source_dir, args.reviews, args.split):
        print(json.dumps(row, ensure_ascii=False, sort_keys=True))


if __name__ == "__main__":
    main()
