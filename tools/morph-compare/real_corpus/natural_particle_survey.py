"""Recreate the frozen three-source document audit without redistributing source texts."""

import argparse
import hashlib
import json
import re
from pathlib import Path

from natural_standard import Paragraphs, spans

SOURCE_DIGESTS = {
    "buckwheat": "69e42d3aca08c3a450d5dacb45e89e753ca001ec63b184bf21abb70f1c937f5e",
    "museum": "c77a264ba5173bd157fa776669ed95357405d8ca98f084ab860fdf7292c994da",
    "ownership": "4592739f0c742b8f4e8210f4152259cbe596d8c32530b0e3399c4ba8da3201e9",
}

# Source token and expected query component, justified by nominalization or the
# registered dictionary-voice relation. Other compound analyses retain raw labels.
CONTRACT_ADDITIONS = {
    ("buckwheat", "걷다"): [(51, "걸음도", "걸음도"), (99, "걸음도", "걸음도")],
    ("buckwheat", "웃다"): [(36, "웃음소리에", "웃음"), (91, "웃음이", "웃음이")],
    ("buckwheat", "울다"): [(24, "울렸다", "울렸다"), (99, "울렸다", "울렸다")],
}

INTENT_QUERIES = {("buckwheat", "걷다"), ("buckwheat", "건너다"), ("ownership", "사용하다")}


def read_documents(directory):
    buckwheat = (directory / "buckwheat.html").read_text().split('id="mw-content-text"', 1)[1]
    museum = (directory / "museum.html").read_text().split('<div class="board-view-content">', 1)[1]
    museum = museum.split('class="txt">국립중앙박물관이', 1)[0]
    documents = {}
    for name, fragment in (("buckwheat", buckwheat.split('id="라이선스"', 1)[0]), ("museum", museum)):
        parser = Paragraphs(False)
        parser.feed('<div class="mw-parser-output">' + fragment + "</div>")
        documents[name] = parser.rows
    ownership = (directory / "ownership.md").read_text()
    ownership = re.sub(r"(?ms)^```[^\n]*\n.*?^```[^\n]*\n", "\n", ownership)
    ownership = re.sub(r"(?s)<!--.*?-->", "", ownership)
    ownership = re.sub(r"\[([^\]\n]+)\]\([^\n)]*\)", r"\1", ownership)
    documents["ownership"] = [
        " ".join(block.replace("`", "").replace("*", "").split())
        for block in re.split(r"\n\s*\n", ownership)
        if re.search(r"[가-힣]", block) and not block.startswith(("#", "[", "<", ">", "!"))
    ]
    for name, rows in documents.items():
        document = "\n".join(rows) + "\n"
        digest = hashlib.sha256(document.encode()).hexdigest()
        if digest != SOURCE_DIGESTS[name]:
            raise ValueError(f"{name}: unexpected SHA-256 {digest}")
        documents[name] = document
    return documents


def contract_spans(source, additions):
    for paragraph, whole_token, component in additions:
        [(start, _)] = list(spans(source, {paragraph: whole_token}))
        yield [start, start + len(component.encode())]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source_directory", type=Path)
    parser.add_argument("--scoring", choices=("raw", "reviewed", "contract-adjusted", "user-intent"), default="raw")
    args = parser.parse_args()
    documents = read_documents(args.source_directory)
    annotations_path = Path(__file__).with_name("natural-particle-survey.tsv")
    for row in annotations_path.read_text(encoding="utf-8").splitlines():
        if not row or row.startswith("#"):
            continue
        document, pos, query, *annotations = row.split("\t")
        annotations = {int(key): values for key, _, values in (group.partition("=") for group in annotations)}
        source = documents[document]
        key = (document, query)
        if args.scoring == "user-intent":
            if key not in INTENT_QUERIES:
                continue
            if query == "걷다":
                del annotations[7]
            if query == "건너다":
                annotations[41] = "건너간다"
        ranges = list(spans(source, annotations))
        if args.scoring == "contract-adjusted":
            ranges = sorted([*ranges, *contract_spans(source, CONTRACT_ADDITIONS.get(key, []))])
        print(json.dumps({"id": f"{document}:{pos}:{query}", "query": query, "pos": pos, "text": source,
                          "expected": bool(ranges), "reviewed_spans": ranges}, ensure_ascii=False))


if __name__ == "__main__":
    main()
