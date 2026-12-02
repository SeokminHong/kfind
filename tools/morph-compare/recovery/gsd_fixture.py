"""Use existing GSD span and contrast reviews for a separate natural-text replay."""

import argparse
import csv
import hashlib
import json
import re
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
REVIEWS = "raw-gsd-source-corpus-reviews.tsv"
SOURCE = "https://github.com/UniversalDependencies/UD_Korean-GSD/blob/r2.18/ko_gsd-ud-test.conllu"
SOURCE_HASH = "3d1df99bda4800235e14bcfd915baf706eafa1a3935a75ffd32420a51e57f5aa"
AUDIT_HASH = "eaafbae7757dbb62c9a0ca6b370dadf0f41b53c3e3d044f21b191c2aab8e3682"
CONTACT = re.compile(r"\b\S+@\S+\.\S+|\d{2,3}[- ]\d{3,4}[- ]\d{4}")


def without_space(text):
    return "".join(text.split())


def span_after_spacing(raw, corrected, start, end):
    if raw == corrected or without_space(raw) != without_space(corrected):
        return None
    data = raw.encode()
    left = data[:start].decode()
    core = data[start:end].decode()
    begin = len(without_space(left))
    length = len(without_space(core))
    if not length or core != core.strip():
        return None
    positions = [index for index, char in enumerate(corrected) if not char.isspace()]
    first, last = positions[begin], positions[begin + length - 1] + 1
    raw_first, raw_last = len(left), len(left) + len(core)
    before = lambda text, offset: 0 < offset and text[offset - 1].isspace()
    after = lambda text, offset: offset < len(text) and text[offset].isspace()
    changed = (
        core != corrected[first:last]
        or before(raw, raw_first) != before(corrected, first)
        or after(raw, raw_last) != after(corrected, last)
    )
    return first, last, changed


def cases(audit_path, canonical):
    audit_bytes = audit_path.read_bytes()
    if hashlib.sha256(audit_bytes).hexdigest() != AUDIT_HASH:
        raise ValueError("different GSD audit input")
    originals = {row["id"]: row for row in map(json.loads, audit_bytes.splitlines())}
    with (ROOT / REVIEWS).open(encoding="utf-8", newline="") as source:
        reviews = {row["case_id"]: row for row in csv.DictReader(source, delimiter="\t")}
    for line in (ROOT / "contract-contrast-evidence.jsonl").read_text(encoding="utf-8").splitlines():
        evidence = json.loads(line)
        if evidence["registry"] != f"tools/morph-compare/{REVIEWS}":
            continue
        case_id = evidence["id"]
        review = reviews[case_id]
        status = review["contract_status"]
        if status not in {"confirmed", "contract-negative"}:
            continue
        raw = evidence["source_text"]
        corrected = evidence["contrast_text"]
        if hashlib.sha256(raw.encode()).hexdigest() != review["text_sha256"]:
            raise ValueError(f"{case_id} differs from the review")
        if raw != originals[case_id]["text"]:
            raise ValueError(f"{case_id} differs from the fixed source input")
        if CONTACT.search(raw) or CONTACT.search(corrected):
            continue
        if status == "confirmed":
            if len(evidence["source_spans"]) != 1:
                continue
            span, = evidence["source_spans"]
            start, end = span["byte_start"], span["byte_end"]
            if not 0 <= start < end <= len(raw.encode()):
                raise ValueError(f"{case_id} has an invalid reviewed span")
            surface = raw.encode()[start:end].decode()
            if "surface" in span and surface != span["surface"]:
                raise ValueError(f"{case_id} has a different reviewed span")
            projected = span_after_spacing(raw, corrected, start, end)
            if projected is None:
                continue
            first, last, target_changed = projected
            if corrected[first:last] != evidence["contrast_surface"]:
                continue
            if canonical:
                start, end = len(corrected[:first].encode()), len(corrected[:last].encode())
            scope = "target-span" if target_changed else "context-only"
            noise_class = "spacing"
        else:
            if canonical:
                continue
            start = end = None
            scope = "normal-competitor"
            noise_class = scope
        yield {
            "id": f"gsd-recovery:{case_id}",
            "source_id": "ud-korean-gsd",
            "source_url": SOURCE,
            "source_revision": "r2.18",
            "source_sha256": SOURCE_HASH,
            "license": "CC BY-SA 4.0",
            "sent_id": case_id.split(":")[1],
            "text": corrected if canonical else raw,
            "query": review["query"],
            "pos": review["pos"],
            "expected": status == "confirmed",
            "gold_byte_start": start,
            "gold_byte_end": end,
            "noise_origin": "natural",
            "noise_scope": scope,
            "noise_class": noise_class,
            "canonical_excerpt": evidence["contrast_surface"],
            "alternative": evidence["note"],
            "annotation": f"{REVIEWS}:{case_id}",
        }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("fixed_gsd_positives", type=Path)
    parser.add_argument("--canonical", action="store_true")
    args = parser.parse_args()
    for row in cases(args.fixed_gsd_positives, args.canonical):
        print(json.dumps(row, ensure_ascii=False, sort_keys=True))


if __name__ == "__main__":
    main()
