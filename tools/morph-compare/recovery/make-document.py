"""Emit a fixed-size UTF-8 input without splitting a scalar or source sentence."""

import argparse
import sys
import unicodedata
from pathlib import Path


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("bytes", type=int)
    parser.add_argument("form", choices=("NFC", "NFD"))
    parser.add_argument("mode", choices=("repeated", "conllu", "conllu-noisy"))
    parser.add_argument("seed", help="repeated sentence or path to pinned CoNLL-U")
    args = parser.parse_args()
    if args.mode == "repeated":
        sentences = [args.seed]
    else:
        corpus = Path(args.seed).read_text(encoding="utf-8")
        sentences = list(dict.fromkeys(
            line.removeprefix("# text = ")
            for block in corpus.split("\n\n")
            if args.mode == "conllu" or "\tTypo=Yes\t" in block
            for line in block.splitlines()
            if line.startswith("# text = ")
        ))
    remaining = args.bytes
    for sentence in sentences:
        line = (unicodedata.normalize(args.form, sentence) + "\n").encode()
        copies = remaining // len(line) if args.mode == "repeated" else 1
        if remaining >= len(line):
            sys.stdout.buffer.write(line * copies)
            remaining -= len(line) * copies
    if remaining and args.mode != "repeated" and remaining >= args.bytes // 100:
        raise ValueError("corpus does not cover at least 99% of the requested bytes")
    sys.stdout.buffer.write(b" " * remaining)


if __name__ == "__main__":
    main()
