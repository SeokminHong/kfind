from __future__ import annotations

import argparse
import bz2
import hashlib
import json
import urllib.request
import xml.etree.ElementTree as etree
from pathlib import Path

from run import atomic_json


def pages(archive):
    with bz2.BZ2File(archive) as source:
        events = iter(etree.iterparse(source, events=("start", "end")))
        _, root = next(events)
        prefix = root.tag.partition("}")[0] + "}" if root.tag.startswith("{") else ""
        for event, node in events:
            if event != "end" or node.tag != f"{prefix}page":
                continue
            if (
                node.findtext(f"{prefix}ns") == "0"
                and node.find(f"{prefix}redirect") is None
            ):
                revision = node.find(f"{prefix}revision")
                body = revision.findtext(f"{prefix}text")
                if body:
                    yield {
                        "title": node.findtext(f"{prefix}title"),
                        "revision": revision.findtext(f"{prefix}id"),
                        "text": body,
                    }
            root.clear()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("source", help="Dated Wikimedia dump URL or local XML.bz2")
    parser.add_argument("output", type=Path)
    parser.add_argument("--bytes", required=True, type=int)
    args = parser.parse_args()
    if args.bytes <= 0:
        parser.error("byte budget must be positive")
    total = characters = documents = 0
    sha256 = hashlib.sha256()
    if args.source.startswith("https://"):
        request = urllib.request.Request(
            args.source, headers={"User-Agent": "kfind-benchmark/1.1"}
        )
        archive = urllib.request.urlopen(request)
    else:
        archive = Path(args.source).open("rb")
    output = args.output
    output.parent.mkdir(parents=True, exist_ok=True)
    pending = output.with_suffix(".tmp")
    with archive, pending.open("wb") as target:
        headers = getattr(archive, "headers", {})
        for page in pages(archive):
            encoded = (
                json.dumps(page, ensure_ascii=False, separators=(",", ":")).encode()
                + b"\n"
            )
            target.write(encoded)
            sha256.update(encoded)
            total += len(page["text"].encode()) + 1
            characters += len(page["text"]) + 1
            documents += 1
            if total >= args.bytes:
                break
    if total < args.bytes:
        raise ValueError(f"archive contained only {total} eligible UTF-8 bytes")
    pending.replace(output)
    atomic_json(
        output.with_suffix(".metadata.json"),
        {
            "source": args.source,
            "etag": headers.get("ETag"),
            "last_modified": headers.get("Last-Modified"),
            "license": "CC BY-SA 4.0 and Wikimedia article attribution terms",
            "license_url": "https://foundation.wikimedia.org/wiki/Policy:Terms_of_Use",
            "format": "MediaWiki namespace 0 wikitext, redirects excluded, dump order",
            "documents": documents,
            "characters": characters,
            "text_bytes": total,
            "jsonl_sha256": sha256.hexdigest(),
        },
    )


if __name__ == "__main__":
    main()
