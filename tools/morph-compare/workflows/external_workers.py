from __future__ import annotations

import base64
import json
import os
import platform
import subprocess
import tempfile
from pathlib import Path
from time import perf_counter_ns as now

from python.adapters import (
    candidate,
    komoran_utf16_candidates,
    lindera_candidates,
    mecab_candidates,
)


def lindera_batch(documents, runner, stages):
    with tempfile.TemporaryDirectory(prefix="kfind-lindera-") as directory:
        source = Path(directory) / "cases.jsonl"
        output = Path(directory) / "tokens.json"
        started = now()
        with source.open("w", encoding="utf-8") as file:
            for index, text in enumerate(documents):
                file.write(
                    json.dumps({"id": str(index), "text": text}, ensure_ascii=False)
                    + "\n"
                )
        stages["document_bridge_input"] = now() - started
        started = now()
        subprocess.run([runner, source, output], check=True)
        stages["analyzer_process_inclusive"] = now() - started
        started = now()
        result = json.loads(output.read_text(encoding="utf-8"))
        if [row["id"] for row in result["results"]] != list(
            map(str, range(len(documents)))
        ):
            raise ValueError("Lindera response has different document IDs")
        by_doc = [lindera_candidates(row["tokens"]) for row in result["results"]]
        stages["document_bridge_output"] = now() - started
    return by_doc, {
        "version": {
            "package": result["version"],
            "dictionary": result.get("dictionary", "embedded-ko-dic"),
        },
        "analyzer_stages_ns": {
            "initialization": round(result["initialization_seconds"] * 1e9),
            "document_analysis_inclusive": round(result["evaluation_seconds"] * 1e9),
        },
    }


def komoran_batch(documents, class_directory, stages):
    started = now()
    payload = b"\n".join(base64.b64encode(text.encode()) for text in documents) + b"\n"
    stages["document_bridge_input"] = now() - started
    started = now()
    process = subprocess.run(
        [
            "java",
            "-XX:ActiveProcessorCount=1",
            "-cp",
            os.pathsep.join(
                (class_directory, str(Path(class_directory) / "komoran.jar"))
            ),
            "KomoranRunner",
        ],
        input=payload,
        check=True,
        capture_output=True,
    )
    stages["analyzer_process_inclusive"] = now() - started
    started = now()
    lines = process.stdout.decode().splitlines()
    if len(lines) != len(documents):
        raise ValueError("KOMORAN response has a different document count")
    by_doc = []
    unmappable = 0
    for text, output in zip(documents, lines, strict=True):
        tokens = []
        for fields in filter(None, output.split(";")):
            morph, tag, begin, end = fields.split(",")
            tokens.append(
                {
                    "morph": base64.b64decode(morph).decode(),
                    "pos": tag,
                    "begin": int(begin),
                    "end": int(end),
                }
            )
        candidates, zero_width = komoran_utf16_candidates(text, tokens)
        by_doc.append(candidates)
        unmappable += zero_width
    (performance,) = [
        line
        for line in process.stderr.decode().splitlines()
        if line.startswith("KFIND_PERF\t")
    ]
    _, initialization, analysis, _ = performance.split("\t")
    stages["document_bridge_output"] = now() - started
    return by_doc, {
        "version": {"package": "3.3.9", "model": "FULL"},
        "zero_width_tokens": unmappable,
        "analyzer_stages_ns": {
            "initialization": int(initialization),
            "document_analysis_inclusive": int(analysis),
        },
    }


def kuromoji_batch(documents, binding, stages):
    started = now()
    payload = json.dumps(documents, ensure_ascii=False).encode()
    stages["document_bridge_input"] = now() - started
    started = now()
    process = subprocess.run(
        ["node", Path(__file__).with_name("kuromoji_worker.mjs"), binding],
        input=payload,
        check=True,
        capture_output=True,
    )
    stages["analyzer_process_inclusive"] = now() - started
    started = now()
    result = json.loads(process.stdout)
    by_doc = [
        mecab_candidates(text, parsed)
        for text, parsed in zip(documents, result["results"], strict=True)
    ]
    stages["document_bridge_output"] = now() - started
    return by_doc, {
        "version": {"package": result["version"], "dictionary": "bundled"},
        "analyzer_stages_ns": {
            key: result[key]
            for key in ("initialization", "document_analysis_inclusive")
        },
    }


def hephaex_projection(source, tokens, offset):
    # The lattice removes Unicode White_Space before assigning byte offsets.
    compact = bytearray()
    starts, ends = {}, {}
    source_byte = offset
    for character in source:
        encoded = character.encode()
        if not character.isspace() or character in "\x1c\x1d\x1e\x1f":
            starts[len(compact)] = source_byte
            compact.extend(encoded)
            ends[len(compact)] = source_byte + len(encoded)
        source_byte += len(encoded)
    candidates = set()
    for token in tokens:
        start, end = token["start"], token["end"]
        if (
            start not in starts
            or end not in ends
            or compact[start:end] != token["surface"].encode()
        ):
            raise ValueError(
                "MeCab-Ko Rust returned a token outside its compact source span"
            )
        result = candidate(
            token.get("lemma") or token["surface"],
            token["pos"],
            starts[start],
            ends[end],
        )
        if result is not None:
            candidates.add(result)
    return candidates


def hephaex_batch(documents, executable, dictionary, stages):
    started = now()
    lines = []
    for doc_id, document in enumerate(documents):
        offset = 0
        for line in document.split("\n"):
            # The official CLI analyzes each nonempty physical line on stdin.
            if body := line.removesuffix("\r"):
                lines.append((doc_id, offset, body))
            offset += len(line.encode()) + 1
    payload = ("\n".join(line for _, _, line in lines) + "\n").encode()
    stages["document_bridge_input"] = now() - started
    started = now()
    process = subprocess.run(
        [executable, "--dicdir", dictionary, "-O", "json"],
        input=payload,
        check=True,
        capture_output=True,
    )
    stages["analyzer_process_inclusive"] = now() - started
    started = now()
    output = process.stdout.decode("utf-8")
    decoder = json.JSONDecoder()
    position = 0
    by_doc = [set() for _ in documents]
    for doc_id, offset, source in lines:
        while position < len(output) and output[position].isspace():
            position += 1
        tokens, position = decoder.raw_decode(output, position)
        by_doc[doc_id].update(hephaex_projection(source, tokens, offset))
    if output[position:].strip():
        raise ValueError(
            "MeCab-Ko Rust emitted extra results after the last source line"
        )
    stages["document_bridge_output"] = now() - started
    version = subprocess.check_output([executable, "--version"], text=True).strip()
    return by_doc, {
        "version": {"package": version, "dictionary": Path(dictionary).name}
    }


def external_batch(backend, documents, executable, stages, dictionary=None):
    if platform.system() not in {"Linux", "Darwin"}:
        raise RuntimeError("외부 분석기 RSS 측정은 Linux와 macOS에서 지원합니다.")
    import resource

    run = {
        "lindera": lindera_batch,
        "komoran": komoran_batch,
        "kuromoji": kuromoji_batch,
        "hephaex": hephaex_batch,
    }[backend]
    by_doc, metadata = (
        run(documents, executable, dictionary, stages)
        if backend == "hephaex"
        else run(documents, executable, stages)
    )
    peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    metadata["analyzer_peak_rss_bytes"] = peak * (
        1024 if platform.system() == "Linux" else 1
    )
    return by_doc, metadata
