"""Prepare final document checks from saved editions of the source pages."""

import argparse
import hashlib
from html import unescape
import json
from pathlib import Path
import re

from natural_standard import Paragraphs, spans

SOURCE_DIGESTS = {
    "poem": "ca55785f47000274c539bb88ca60ba1a94e4a8ed8838b580aa63115da6500875",
    "privacy": "d9dd8ff8a7af67892f0b62474f42032acdbfa59896a2fd9922aae92044e87b66",
    "museum": "38204d7b0fe1e6dd335b2c36592177b43a9436acbb04527f00c4f8b9d7788e11",
}

def documents(directory):
    poem_page = (directory / "poem.html").read_text(encoding="utf-8")
    modern_poem = poem_page.split("<b>현대어</b>", 1)[1].split('<div class="poem">', 1)[1].split("</div>", 1)[0]
    verse = unescape(re.sub(r"<[^>]+>", "", modern_poem))
    yield "poem", "\n".join(line.strip() for line in verse.splitlines() if line.strip()) + "\n"

    law_page = (directory / "privacy.html").read_text(encoding="utf-8")
    parser = Paragraphs(True)
    for paragraph in re.findall(r'<p class="pty1_[^>]+>.*?</p>', law_page, re.DOTALL):
        parser.feed(paragraph)
    yield "privacy", "\n".join(parser.rows) + "\n"

    museum_page = (directory / "museum.html").read_text(encoding="utf-8")
    body = museum_page.split('<div class="board-view-content">', 1)[1].split('<div class="codeView03 codeCopyright">', 1)[0]
    # This source omits the closing tag immediately before a block quotation.
    body = body.replace('\n<p class="quot">', '</p>\n<p class="quot">', 1)
    parser = Paragraphs(False)
    parser.feed('<div class="mw-parser-output">' + body + "</div>")
    yield "museum", "\n".join(parser.rows) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source_directory", type=Path)
    parser.add_argument("--show-sources", action="store_true")
    parser.add_argument("--scoring", choices=("raw", "reviewed", "contract-adjusted", "user-intent"), default="raw")
    args = parser.parse_args()
    texts = dict(documents(args.source_directory))
    if args.show_sources:
        for name, text in texts.items():
            print(name, len(text.encode()), hashlib.sha256(text.encode()).hexdigest())
            for number, line in enumerate(text.splitlines(), 1):
                print(number, line)
        return
    for name, text in texts.items():
        digest = hashlib.sha256(text.encode()).hexdigest()
        if digest != SOURCE_DIGESTS[name]:
            raise ValueError(f"{name}: unexpected source SHA-256 {digest}")
    manifest = Path(__file__).with_name("final-natural-reserve.tsv")
    for line in manifest.read_text(encoding="utf-8").splitlines():
        if not line or line.startswith("#"):
            continue
        name, pos, query, *labels = line.split("\t")
        annotations = {int(key): forms for key, _, forms in (label.partition("=") for label in labels)}
        text = texts[name]
        expected = list(spans(text, annotations))
        if args.scoring in {"contract-adjusted", "user-intent"} and (name, query) == ("privacy", "개인정보"):
            # The statute uses a compound for the legal entity responsible for processing data.
            for match in re.finditer(r"(?<![가-힣])개인정보처리자는(?![가-힣])", text):
                start = len(text[:match.start()].encode())
                expected.append([start, start + len("개인정보".encode())])
            expected.sort()
        if args.scoring == "user-intent" and (name, query) not in {
            ("poem", "가다"), ("privacy", "개인정보"), ("museum", "피우다"),
        }:
            continue
        print(json.dumps({"id": f"{name}:{pos}:{query}", "query": query, "pos": pos, "text": text,
                          "expected": bool(expected), "reviewed_spans": expected}, ensure_ascii=False))


if __name__ == "__main__":
    main()
