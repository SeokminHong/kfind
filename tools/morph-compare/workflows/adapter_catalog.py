from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path

from python.adapters import coarse_pos

HERE = Path(__file__).resolve().parent


SEJONG_TAGS = """NNG NNP NNB NNBC NP NR SN VV VX VA VCP VCN MM MAG MAJ
                 JKS JKC JKG JKO JKB JKV JKQ JX JC IC""".split()


@dataclass(frozen=True)
class Adapter:
    name: str
    semantics: str
    command: tuple[str, ...]
    language: str
    artifacts: tuple[str, ...] = ()
    resources: tuple[tuple[str, str], ...] = ()
    compound: bool = False

    def supports(self, query):
        if query.get("kind") == "compound":
            return self.compound
        if self.semantics == "analyzed-lemma-pos":
            return any(coarse_pos(tag) == query.get("pos") for tag in SEJONG_TAGS)
        return True


def adapters(args, resources):
    for mode in ("scan", "regex", "trigram"):
        yield Adapter(
            f"literal-{mode}",
            "raw-literal",
            (args.python, str(HERE / "python_worker.py"), "literal", mode),
            "python",
        )
    for backend, modes in [
        ("kiwi", ("scan", "postings", "sqlite")),
        ("mecab-ko", ("scan",)),
    ]:
        for mode in modes:
            yield Adapter(
                f"{backend}-{mode}",
                "analyzed-lemma-pos",
                (args.python, str(HERE / "python_worker.py"), backend, mode),
                "python",
            )
    for backend, external in (("lindera", args.lindera), ("komoran", args.komoran)):
        if external:
            artifacts = (
                (str(external),)
                if backend == "lindera"
                else tuple(
                    str(external / name)
                    for name in ("KomoranRunner.class", "komoran.jar")
                )
            )
            yield Adapter(
                f"{backend}-scan",
                "analyzed-lemma-pos",
                (
                    args.python,
                    str(HERE / "python_worker.py"),
                    backend,
                    "scan",
                    "--external",
                    str(external),
                ),
                "python",
                artifacts,
            )
    if args.garu:
        package = args.garu.parent.parent
        yield Adapter(
            "garu-scan",
            "analyzed-lemma-pos",
            ("node", str(HERE / "node_worker.mjs"), "garu", str(args.garu)),
            "node",
            tuple(
                str(package / item)
                for item in (
                    "package.json",
                    "pkg/garu_wasm_bg.wasm",
                    "models/base.gmdl",
                )
            ),
        )
    if args.hephaex:
        executable = args.hephaex.resolve()
        dictionary = args.hephaex_dictionary.resolve()
        yield Adapter(
            "hephaex-scan",
            "analyzed-lemma-pos",
            (
                args.python,
                str(HERE / "python_worker.py"),
                "hephaex",
                "scan",
                "--external",
                str(executable),
                "--dictionary",
                str(dictionary),
            ),
            "python",
            (
                str(executable),
                *(str(file) for file in sorted(dictionary.iterdir()) if file.is_file()),
            ),
        )
    if args.kuromoji:
        package = args.kuromoji.parent.parent
        dictionary = sorted((package / "dict").glob("*.gz"))
        yield Adapter(
            "kuromoji-scan",
            "analyzed-lemma-pos",
            (
                args.python,
                str(HERE / "python_worker.py"),
                "kuromoji",
                "scan",
                "--external",
                str(args.kuromoji),
            ),
            "node",
            tuple(map(str, (
                args.kuromoji, package / "package.json",
                HERE / "kuromoji_worker.mjs", *dictionary,
            ))),
        )
    common = {
        key: value
        for key, value in resources.items()
        if key != "KFIND_PREDICATE_FRAMES"
    }
    if args.native and "KFIND_FULL_POS_LEXICON" in common:
        yield Adapter(
            "native-embedded-any",
            "kfind-morphology",
            (
                str(args.native),
                "inflection",
                "any",
                "explicit",
                "off",
                "off",
            ),
            "rust",
            compound=True,
        )
    for label, expand, boundary, tagging, robust, precision in [
        ("literal", "literal", "any", "untagged", "off", "off"),
        ("inflection-any", "inflection", "any", "explicit", "off", "off"),
        ("inflection-token", "inflection", "token", "explicit", "off", "off"),
        ("inflection-smart", "inflection", "smart", "explicit", "off", "off"),
        ("smart-untagged", "inflection", "smart", "untagged", "off", "off"),
        ("derivation", "derivation", "smart", "explicit", "off", "off"),
        ("exploratory", "inflection", "smart", "explicit", "exploratory", "off"),
        ("syntax", "inflection", "smart", "explicit", "off", "syntax"),
        ("frame", "inflection", "smart", "explicit", "off", "frame"),
        ("frame-fuzzy", "inflection", "smart", "explicit", "exploratory", "frame"),
        ("exact-fuzzy", "inflection", "token", "explicit", "exploratory", "off"),
        ("exact-frame", "inflection", "token", "explicit", "off", "frame"),
        ("broad-frame", "inflection", "any", "explicit", "off", "frame"),
    ]:
        required = "KFIND_COMPONENT_RESOURCE" in resources or boundary != "smart"
        if (
            args.native
            and required
            and (precision != "frame" or "KFIND_PREDICATE_FRAMES" in resources)
        ):
            profile = resources if precision == "frame" else common
            semantics = (
                "raw-literal" if expand == "literal" else "kfind-morphology"
            )
            yield Adapter(
                f"native-{label}",
                semantics,
                (str(args.native), expand, boundary, tagging, robust, precision),
                "rust",
                resources=tuple(sorted(profile.items())),
                compound=expand != "literal",
            )
    for label, binding in args.wasm:
        yield Adapter(
            f"wasm-{label}",
            "kfind-morphology",
            (
                "node",
                str(HERE / "node_worker.mjs"),
                "kfind",
                str(binding),
            ),
            "node",
            (
                str(binding.with_name("kfind_bg.wasm")),
                str(binding.parent / "package.json"),
            ),
            tuple(sorted(common.items())),
            compound=True,
        )
    if args.nori:
        jars = tuple(str(path) for path in sorted(args.nori.glob("*.jar")))
        binary = str(args.nori / "NoriSearch.class")
        yield Adapter(
            "nori-lucene",
            "nori-term-union",
            (
                "java",
                "-XX:ActiveProcessorCount=1",
                "-cp",
                os.pathsep.join((str(args.nori), *jars)),
                "NoriSearch",
            ),
            "jvm",
            (binary, str(HERE / "NoriSearch.java"), *jars),
        )
