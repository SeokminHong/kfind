"""Generate controlled one-key cases with an external libhangul reference IME."""

import argparse
import csv
import ctypes
import json
from pathlib import Path


class Composer:
    def __init__(self, library):
        self.lib = ctypes.CDLL(str(library.resolve()))
        self.lib.hangul_ic_new.argtypes = [ctypes.c_char_p]
        self.lib.hangul_ic_new.restype = ctypes.c_void_p
        self.lib.hangul_ic_delete.argtypes = [ctypes.c_void_p]
        self.lib.hangul_ic_delete.restype = None
        self.lib.hangul_ic_process.argtypes = [ctypes.c_void_p, ctypes.c_int]
        self.lib.hangul_ic_process.restype = ctypes.c_bool
        for getter in (self.lib.hangul_ic_get_commit_string, self.lib.hangul_ic_flush):
            getter.argtypes = [ctypes.c_void_p]
            getter.restype = ctypes.POINTER(ctypes.c_uint32)
        self.context = self.lib.hangul_ic_new(b"2")
        if not self.context:
            raise RuntimeError("the standard two-set keyboard is unavailable")

    def close(self):
        self.lib.hangul_ic_delete(self.context)

    def compose(self, keys):
        committed = []
        for key in keys:
            if not self.lib.hangul_ic_process(self.context, ord(key)):
                raise ValueError(f"not a two-set input key: {key!r}")
            self.read(self.lib.hangul_ic_get_commit_string(self.context), committed)
        self.read(self.lib.hangul_ic_flush(self.context), committed)
        return "".join(committed)

    @staticmethod
    def read(buffer, output):
        index = 0
        while buffer[index]:
            output.append(chr(buffer[index]))
            index += 1


ROWS = ("qwertyuiop", "asdfghjkl", "zxcvbnm")
SHIFT = "qwertop"
LETTER_KEYS = "".join(ROWS) + SHIFT.upper()


def substitutions(key):
    positions = {letter: (row, index * 4 + offset)
                 for row, (characters, offset) in enumerate(zip(ROWS, (0, 1, 3)))
                 for index, letter in enumerate(characters)}
    row, column = positions[key.lower()]
    if key.lower() in SHIFT:
        yield "shift", key.swapcase()
    for letter, (other_row, other_column) in positions.items():
        if letter != key.lower() and abs(row - other_row) <= 1 and abs(column - other_column) <= 4:
            yield "neighbor", letter


def one_key_edits(keys):
    for index, key in enumerate(keys):
        left, right = keys[:index], keys[index + 1:]
        yield "missing", left + right
        yield "duplicate", left + key + key + right
        if right and right[0] != key:
            yield "transpose", left + right[0] + key + right[1:]
        for kind, replacement in substitutions(key):
            yield kind, left + replacement + right
    for index in range(len(keys) + 1):
        adjacent = keys[max(0, index - 1):index + 1]
        nearby = keys[max(0, index - 2):index + 2]
        for key in LETTER_KEYS:
            if key not in adjacent:
                kind = "duplicate" if key in nearby else "extra"
                yield kind, keys[:index] + key + keys[index:]


def repeated_block_edits(keys):
    for start in range(len(keys)):
        for size in range(2, min(5, len(keys) - start) + 1):
            end = start + size
            yield f"repeat-{size}-keys", keys[:start] + keys[start:end] + keys[start:]


def cases(seeds, composer, edits=one_key_edits):
    for seed in seeds:
        standard = seed["surface"]
        keys = seed["keys"]
        if composer.compose(keys) != standard:
            raise ValueError(f"incorrect keys for {seed['id']}")
        seen = set()
        for kind, observed_keys in edits(keys):
            observed = composer.compose(observed_keys)
            if observed == standard or not observed or not all("가" <= c <= "힣" for c in observed):
                continue
            if (kind, observed) in seen:
                continue
            seen.add((kind, observed))
            start = len(seed["before"].encode())
            yield {
                "id": f"{seed['id']}:{kind}:{observed_keys}",
                "query": seed["query"], "pos": seed["pos"],
                "text": seed["before"] + observed + seed["after"],
                "expected": True, "gold_byte_start": start,
                "gold_byte_end": start + len(observed.encode()),
                "seed": seed["id"], "error": kind, "standard": standard,
                "keys": keys, "observed_keys": observed_keys,
            }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--libhangul", type=Path, required=True)
    parser.add_argument("--seeds", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--repeated-blocks", action="store_true")
    args = parser.parse_args()
    composer = Composer(args.libhangul)
    edits = repeated_block_edits if args.repeated_blocks else one_key_edits
    try:
        with args.seeds.open(encoding="utf-8", newline="") as seeds:
            with args.output.open("w", encoding="utf-8", newline="\n") as output:
                for row in cases(csv.DictReader(seeds, delimiter="\t"), composer, edits):
                    output.write(json.dumps(row, ensure_ascii=False) + "\n")
    finally:
        composer.close()


if __name__ == "__main__":
    main()
