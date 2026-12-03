"""Recreate the frozen natural document evaluation used for regional ending recovery."""

import argparse
import hashlib
import json
from pathlib import Path

from natural_standard import Paragraphs, spans


SOURCE_DIGESTS = {
    "bombom": "c1a59e1d2728e3485bb8be129160538d09363ebff69c437a76baaaedc8f2424b",
    "subway": "a5fb6761dcb443c082853fe48d9255bb684b20dbc881fbabc00c95cdf0447d94",
    "freesw": "4619e518373f96f0df330201262783b3d5c1b0fe02a5834f3754c6de63136cca",
}

# Paragraph spans fixed before examining any search result.
RAW = [
    ("bombom", "싸우다", "verb", {10: "싸운", 72: "싸운", 76: "싸운", 87: "싸웠지"}),
    ("bombom", "자라다", "verb", {3: "자라야지", 4: "자라야", 5: "자랐다니까 자라는 자라야",
        6: "자라는 자라는지 자라는", 7: "자라기만", 11: "자라서", 40: "자랐다", 61: "자라야",
        64: "자랐더니 자라지유"}),
    ("bombom", "울다", "verb", {123: "우는 우는"}),
    ("bombom", "배포하다", "verb", {}),
    ("subway", "돌다", "verb", {6: "도는 돈다", 7: "돈"}),
    ("subway", "걸리다", "verb", {8: "걸리는"}),
    ("subway", "연장하다", "verb", {12: "연장한"}),
    ("subway", "기준점", "noun", {6: "기준점은 기준점이"}),
    ("subway", "그러나", "adverb", {10: "그러나"}),
    ("subway", "울다", "verb", {}),
    ("freesw", "배포하다", "verb", {2: "배포할", 3: "배포할", 8: "배포할 배포할 배포하는데",
        10: "배포하려는"}),
    ("freesw", "아니다", "adjective", {1: "아닙니다 아닌", 7: "아닙니다", 8: "아니라면"}),
    ("freesw", "코드", "noun", {2: "코드에", 5: "코드에 코드에"}),
    ("freesw", "그러나", "adverb", {6: "그러나", 8: "그러나 그러나"}),
    ("freesw", "자라다", "verb", {}),
]
REVIEWED_ADDITIONS = {("bombom", "자라다"): {50: "자란"}}


def extract(path):
    name = path.stem
    page = path.read_text(encoding="utf-8")
    extractor = Paragraphs(False)
    if name == "freesw":
        article = page.split('<div class="article">', 1)[1].split('id="backtotop"', 1)[0]
        page = '<div class="mw-parser-output">' + article + "</div>"
    else:
        page = page.split('id="mw-content-text"', 1)[1]
        if name == "bombom":
            page = page.split('id="라이선스"', 1)[0]
    extractor.feed(page)
    document = "\n".join(extractor.rows) + "\n"
    digest = hashlib.sha256(document.encode()).hexdigest()
    if digest != SOURCE_DIGESTS[name]:
        raise ValueError(f"{path}: extracted source SHA-256 {digest}")
    return document


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("html_dir", type=Path)
    parser.add_argument("--reviewed", action="store_true")
    args = parser.parse_args()
    documents = {name: extract(args.html_dir / f"{name}.html") for name in SOURCE_DIGESTS}
    for document, query, pos, annotations in RAW:
        text = documents[document]
        if args.reviewed:
            annotations = annotations | REVIEWED_ADDITIONS.get((document, query), {})
        print(json.dumps({"id": f"{document}:{pos}:{query}", "query": query, "pos": pos,
                          "text": text, "expected": bool(annotations),
                          "reviewed_spans": list(spans(text, annotations))}, ensure_ascii=False))


if __name__ == "__main__":
    main()
