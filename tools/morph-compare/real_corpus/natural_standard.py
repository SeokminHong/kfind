"""Generate the frozen document-span regression input from saved source HTML."""

import argparse
import hashlib
import json
import re
from html.parser import HTMLParser
from pathlib import Path


SOURCES = {
    "dongbaek": "15556b34a9ba084b0215cc8a5e2d139a6841ef4129265445c97cb32b3e093204",
    "unsu": "d5ed2eb183c99bfb6f27ae1ab674cd6c17b36e116f90d361fd2636ae6a3e9144",
    "hunmin": "83ce9ee304dad663d34c3cf19c7a1af45082e524b92e6012ac754bab3f6a2a86",
    "hunbeop-articles": "a5e6853c2518043159a838563faa58ccb295b2911de33cbf53981ee7295e4102",
}

# Each paragraph lists its exact source spans in reading order.
ANNOTATIONS = [
    ("dongbaek", "감자", "noun",
     {5: "감자", 14: "감자", 17: "감자가", 18: "감자", 19: "감자를", 26: "감자를"}),
    ("dongbaek", "읽다", "verb", {}),
    ("unsu", "돈", "noun",
     {3: "돈 돈이", 5: "돈을", 14: "돈 돈", 22: "돈이", 35: "돈", 42: "돈이",
      43: "돈을", 45: "돈", 47: "돈이", 48: "돈 돈을 돈을 돈의 돈이 돈을 돈 돈 돈은"}),
    ("unsu", "울다", "verb",
     {13: "울", 19: "우는", 48: "울었다", 55: "울기", 56: "우는", 61: "운다", 62: "우는",
      74: "운다 운대도 운다는 울다가 울다가 울"}),
    ("unsu", "읽다", "verb", {}),
    ("hunmin", "읽다", "verb", {1: "읽고", 2: "읽고", 18: "읽은 읽고 읽게"}),
    ("hunmin", "문자", "noun", {1: "문자의", 2: "문자가", 20: "문자", 23: "문자의"}),
    ("hunbeop-articles", "권리", "noun",
     {1: "권리를", 8: "권리를", 9: "권리가", 10: "권리를", 26: "권리 권리를", 28: "권리는"}),
    ("hunbeop-articles", "가지다", "verb",
     {1: "가지며 가진다 가지는", 5: "가진다", 8: "가진다", 10: "가진다", 15: "가진다",
      16: "가진다", 20: "가진다", 21: "가진다", 23: "가진다", 27: "가진다"}),
    ("hunbeop-articles", "읽다", "verb", {}),
]

VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
        "param", "source", "track", "wbr"}


class Paragraphs(HTMLParser):
    def __init__(self, law):
        super().__init__()
        self.law = law
        self.stack = []
        self.rows = []
        self.paragraph = None

    def handle_starttag(self, tag, attributes):
        classes = dict(attributes).get("class", "").split()
        in_body, excluded = self.stack[-1][1:] if self.stack else (False, False)
        in_body |= "mw-parser-output" in classes
        excluded |= tag in {"sup", "style", "script", "table"} or "reference" in classes
        if tag == "br" and self.paragraph is not None and not excluded:
            self.paragraph.append(" ")
        if tag not in VOID:
            self.stack.append((tag, in_body, excluded))
        selected = any(item.startswith("pty1_") for item in classes) if self.law else in_body
        if tag == "p" and not excluded and selected:
            self.paragraph = []

    def handle_endtag(self, tag):
        for index in range(len(self.stack) - 1, -1, -1):
            if self.stack[index][0] == tag:
                del self.stack[index:]
                break
        if tag == "p" and self.paragraph is not None:
            paragraph = re.sub(r"\s+", " ", "".join(self.paragraph)).strip()
            if paragraph:
                self.rows.append(paragraph)
            self.paragraph = None

    def handle_data(self, text):
        if self.paragraph is not None and self.stack and not self.stack[-1][2]:
            self.paragraph.append(text)


def extract(path, expected_sha):
    law = path.stem == "hunbeop-articles"
    source = path.read_text(encoding="utf-8")
    if not law:
        source = source.split('id="mw-content-text"', 1)[1]
        source = source.split('id="라이선스"', 1)[0]
    parser = Paragraphs(law)
    parser.feed(source)
    document = "\n".join(parser.rows) + "\n"
    actual_sha = hashlib.sha256(document.encode()).hexdigest()
    if actual_sha != expected_sha:
        raise ValueError(f"{path}: extracted source SHA-256 {actual_sha}, expected {expected_sha}")
    return document


def spans(document, annotations):
    offset = 0
    for number, paragraph in enumerate(document.splitlines(keepends=True), 1):
        cursor = 0
        for target in annotations.get(number, "").split():
            match = re.search(re.escape(target) + r"(?![가-힣])", paragraph[cursor:])
            if match is None:
                raise ValueError(f"paragraph {number}: missing annotation {target!r}")
            start, end = cursor + match.start(), cursor + match.end()
            yield [offset + len(paragraph[:start].encode()), offset + len(paragraph[:end].encode())]
            cursor = end
        offset += len(paragraph.encode())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("html_dir", type=Path)
    args = parser.parse_args()
    documents = {
        name: extract(args.html_dir / f"{name}.html", digest)
        for name, digest in SOURCES.items()
    }
    for name, lemma, pos, annotations in ANNOTATIONS:
        document = documents[name]
        ranges = list(spans(document, annotations))
        print(json.dumps({"id": f"{name}:{pos}:{lemma}", "query": lemma, "pos": pos,
                          "text": document, "expected": bool(ranges),
                          "reviewed_spans": ranges}, ensure_ascii=False))


if __name__ == "__main__":
    main()
