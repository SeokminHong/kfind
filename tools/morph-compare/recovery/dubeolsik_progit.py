"""Build the reviewed natural cases from the parents of typo-fix commits."""

import argparse
import csv
import json
from pathlib import Path
import re
import subprocess


def changed_lines(repo, revision, path):
    patch = subprocess.check_output(
        ["git", "-C", repo, "show", "--format=", "--unified=0", "--no-ext-diff",
         revision, "--", path],
        encoding="utf-8",
    )
    for block in re.split(r"^@@ [^\n]*\n", patch, flags=re.MULTILINE)[1:]:
        lines = block.splitlines()
        yield ([line[1:] for line in lines if line.startswith("-")],
               [line[1:] for line in lines if line.startswith("+")])


def word_pattern(word):
    return re.compile(r"(?<![가-힣])" + re.escape(word) + r"(?![가-힣])")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repository", type=Path)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    with args.manifest.open(encoding="utf-8", newline="") as manifest:
        with args.output.open("w", encoding="utf-8", newline="\n") as output:
            for entry in csv.DictReader(manifest, delimiter="\t"):
                revision = entry["revision"]
                path = entry["path"]
                observed, corrected = entry["observed"], entry["corrected"]
                query, pos = entry["query"], entry["pos"]
                pattern = word_pattern(observed)
                correction = word_pattern(corrected)
                pairs = []
                for before, after in changed_lines(args.repository, revision, path):
                    if any(correction.search(line) for line in after):
                        pairs.extend((line, *match.span()) for line in before
                                     for match in pattern.finditer(line))
                if len(pairs) != 1:
                    raise ValueError(f"{query}: expected one reviewed edit in {revision}, got {len(pairs)}")
                line, start, end = pairs[0]
                output.write(json.dumps({
                    "id": f"{revision}:{observed}", "query": query, "pos": pos, "text": line,
                    "expected": True, "gold_byte_start": len(line[:start].encode()),
                    "gold_byte_end": len(line[:end].encode()), "corrected": corrected,
                }, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
