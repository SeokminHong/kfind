"""Native/npm의 실제 파일·stdin 디코딩과 원문 좌표를 비교한다."""

import argparse
import base64
import hashlib
import json
import os
import platform
import shutil
import subprocess
import tempfile
from pathlib import Path


def run(command, data=None, expected_encoding=None):
    result = subprocess.run(
        command, input=data, capture_output=True, timeout=60, check=False
    )
    records = []
    for line in result.stdout.decode("utf-8-sig").splitlines():
        item = json.loads(line)
        if expected_encoding:
            assert (
                item.get("input_encoding", item.get("inputEncoding"))
                == expected_encoding
            ), item
        for key in ("path", "input_encoding", "inputEncoding"):
            item.pop(key, None)
        records.append(item)
    return result.returncode, records, result.stderr.decode("utf-8", errors="replace")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--native", type=Path, required=True)
    parser.add_argument("--data-dir", type=Path, required=True)
    parser.add_argument("--npm", type=Path, required=True)
    parser.add_argument("--runtime", choices=["native", "npm"], action="append")
    parser.add_argument("--large-auto", action="store_true")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    native = str(args.native.resolve())
    npm = str(args.npm.resolve())
    runtimes = {
        "native": [native, "--data-dir", str(args.data_dir.resolve()), "--no-pager"],
        "npm": [shutil.which("node"), npm],
    }
    profiles = [
        ([], "v:검증하다"),
        (["--exact"], "v:검증하다"),
        (["--broad"], "v:검증하다"),
        (["--derived"], "n:검증"),
        (["--literal"], "입력"),
        (["--fuzzy"], "v:검증하다"),
        (["--precise"], "v:검증하다"),
        (["--fuzzy", "--precise"], "v:검증하다"),
        ([], "n:사용자 v:검증하다"),
        ([], "v:검증하다|v:걷다"),
    ]
    text = "뷁 똠 사용자가 입력을 검증했다.\r\n다시 걸었다.\r\n"
    variants = [
        ("utf8", "utf-8", "auto"),
        ("utf8-explicit", "utf-8", "utf-8"),
        ("utf8-bom", "utf-8-sig", "auto"),
        ("le-bom", "utf-16", "auto"),
        ("be-bom", "utf-16-be", "auto"),
        ("le-explicit", "utf-16-le", "utf-16le"),
        ("be-explicit", "utf-16-be", "utf-16be"),
        ("cp949-auto", "cp949", "auto"),
        ("cp949", "cp949", "cp949"),
        ("euc-kr-alias", "cp949", "euc-kr"),
        ("windows-949", "cp949", "windows-949"),
    ]
    checks = []
    hashes = {}
    references = {}
    report = {
        "platform": platform.platform(),
        "python": platform.python_version(),
        "revision": subprocess.check_output(
            ["git", "rev-parse", "HEAD"], text=True
        ).strip(),
        "node": subprocess.check_output(["node", "--version"], text=True).strip(),
        "npm_cli_sha256": hashlib.sha256(Path(npm).read_bytes()).hexdigest(),
        "resource_sha256": {
            path.name: hashlib.sha256(path.read_bytes()).hexdigest()
            for path in args.data_dir.glob("*")
            if path.is_file()
        },
        "native_sha256": hashlib.sha256(Path(native).read_bytes()).hexdigest(),
        "input_sha256": hashes,
        "reference_results": references,
        "unavailable": [],
        "checks": checks,
    }

    def save():
        report["passed"] = len(checks)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )

    with tempfile.TemporaryDirectory(prefix="kfind-인코딩-") as directory:
        root = Path(directory)
        source = root / "한글 원문.rs"
        for runtime, entry in runtimes.items():
            if args.runtime and runtime not in args.runtime:
                continue
            for scope in [[], ["--raw"], ["--text"], ["--comments"]]:
                document = "".join(
                    "// " + line for line in text.splitlines(keepends=True)
                )
                for flags, query in profiles:
                    baseline = run(
                        entry + scope + flags + ["--json", query, "-"],
                        document.encode(),
                    )
                    assert baseline[0] == 0 and baseline[1], (
                        runtime,
                        scope,
                        flags,
                        baseline,
                    )
                    references[f"{runtime}:{scope}:{flags}:{query}"] = {
                        "records": baseline[1],
                        "sha256": hashlib.sha256(
                            json.dumps(
                                baseline[1], ensure_ascii=False, sort_keys=True
                            ).encode()
                        ).hexdigest(),
                    }
                    for label, codec, encoding in variants:
                        data = document.encode(codec)
                        if label == "be-bom":
                            data = b"\xfe\xff" + data
                        hashes[label] = hashlib.sha256(data).hexdigest()
                        source.write_bytes(data)
                        command = (
                            entry
                            + scope
                            + flags
                            + ["--encoding", encoding, "--json", query]
                        )
                        for kind, path, stdin in [
                            ("file", str(source), None),
                            ("stdin", "-", data),
                        ]:
                            selected = (
                                "utf-8"
                                if codec.startswith("utf-8")
                                else "cp949"
                                if codec == "cp949"
                                else "utf-16be"
                                if codec == "utf-16-be"
                                else "utf-16le"
                            )
                            actual = run(command + [path], stdin, selected)
                            assert actual == baseline, (
                                runtime,
                                scope,
                                flags,
                                label,
                                kind,
                                actual,
                                baseline,
                            )
                            checks.append([runtime, scope, flags, label, kind])
                print(f"{runtime} {scope or ['auto']}: {len(checks)}", flush=True)
                save()

            # CP949의 모든 현대 한글과 긴 ASCII 접두부를 독립적으로 확인한다.
            for name, document, query in [
                ("hangul", "".join(map(chr, range(0xAC00, 0xD7A4))), "뷁"),
                ("ascii-prefix", "a" * (128 * 1024 + 7) + "\n뷁 똠\r\n", "뷁 똠"),
                ("euc-kr-subset", "사용자가 입력을 검증했다.\r\n", "검증했다"),
                (
                    "ambiguous-first-pair",
                    "타입 표준 캐시 트리 사용자가 입력을 검증했다.\r\n",
                    "검증했다",
                ),
            ]:
                expected = run(
                    entry + ["--literal", "--json", query, "-"], document.encode()
                )
                codec = "euc_kr" if name == "euc-kr-subset" else "cp949"
                for encoding in ["auto", "cp949", "euc-kr", "windows-949"]:
                    actual = run(
                        entry
                        + ["--encoding", encoding, "--literal", "--json", query, "-"],
                        document.encode(codec),
                    )
                    assert actual == expected, (
                        runtime,
                        name,
                        encoding,
                        actual,
                        expected,
                    )
                    checks.append([runtime, name, encoding])

            for encoding, data in [
                ("auto", b"\xff broken"),
                ("utf-8", b"\xea\xb0"),
                ("cp949", b"\xb0"),
                ("utf-16le", b"a"),
            ]:
                actual = run(
                    entry
                    + ["--encoding", encoding, "--literal", "--json", "검증", "-"],
                    data,
                )
                assert actual[0] == 2 and not actual[1], (runtime, encoding, actual)
                checks.append([runtime, "malformed", encoding])

            mixed = root / runtime
            mixed.mkdir()
            for label, codec, _ in variants:
                # BOM 없는 UTF-16은 명시적인 인코딩 지정이 필요한 계약이다.
                if label in ["le-explicit", "be-explicit"]:
                    continue
                data = text.encode(codec)
                if label == "be-bom":
                    data = b"\xfe\xff" + data
                (mixed / f"{label}.txt").write_bytes(data)
            actual = run(entry + ["--literal", "--json", "검증했다", str(mixed)])
            expected = run(
                entry + ["--literal", "--json", "검증했다", "-"], text.encode()
            )
            assert actual[0] == 0 and not actual[2], (runtime, actual)
            file_count = len(list(mixed.iterdir()))
            assert actual[1] == expected[1] * file_count, (runtime, actual)
            checks.append([runtime, "mixed-encoding-directory", file_count])

            if runtime == "native":
                colored = subprocess.run(
                    entry + ["--literal", "--color", "always", "검증했다", "-"],
                    input=text.encode("cp949"),
                    capture_output=True,
                    timeout=60,
                    check=False,
                )
                assert colored.returncode == 0 and b"\x1b[" in colored.stdout, (
                    runtime,
                    colored.returncode,
                    colored.stderr,
                )
                assert "검증했다" in colored.stdout.decode("utf-8"), runtime
                checks.append([runtime, "UTF-8 ANSI output from CP949 input"])

            if runtime == "native" and args.large_auto:
                # EOF 처리만으로 통과하지 않도록 진행 창 두 개보다 크게 만든다.
                corpus = Path(
                    "site/public/playground/korean-wikipedia-20231101-ko-1mib.txt"
                )
                original = corpus.read_bytes()
                original *= 32 * 1024 * 1024 // len(original) + 1
                large_source = root / "자연 원문.txt"
                large_source.write_bytes(original)
                command = entry + ["--json", "걷다"]
                expected = run(command + [str(large_source)], expected_encoding="utf-8")
                assert expected[0] == 0 and expected[1] and not expected[2], expected
                actual = run(command + ["-"], original, "utf-8")
                assert actual == expected, actual
                hashes["large-auto:original-utf8"] = hashlib.sha256(
                    original
                ).hexdigest()
                references["native:large-auto-original"] = {"records": expected[1]}
                checks.extend(
                    [
                        [runtime, "large-original-auto", kind]
                        for kind in ["file", "stdin"]
                    ]
                )
                lines = []
                for line in corpus.read_text(encoding="utf-8").splitlines(
                    keepends=True
                ):
                    try:
                        line.encode("cp949")
                    except UnicodeEncodeError:
                        continue
                    lines.append(line)
                paragraph = "".join(lines)
                document = paragraph * (32 * 1024 * 1024 // len(paragraph.encode()) + 1)
                large_source.write_bytes(document.encode())
                expected = run(command + [str(large_source)], expected_encoding="utf-8")
                assert expected[0] == 0 and expected[1] and not expected[2], expected
                references["native:large-auto"] = {"records": expected[1]}
                for codec, selected in [
                    ("utf-8", "utf-8"),
                    ("cp949", "cp949"),
                    ("utf-16", "utf-16le"),
                    ("utf-16-be", "utf-16be"),
                ]:
                    data = document.encode(codec)
                    if codec == "utf-16-be":
                        data = b"\xfe\xff" + data
                    hashes[f"large-auto:{codec}"] = hashlib.sha256(data).hexdigest()
                    large_source.write_bytes(data)
                    for kind, path, stdin in [
                        ("file", str(large_source), None),
                        ("stdin", "-", data),
                    ]:
                        actual = run(command + [path], stdin, selected)
                        assert actual == expected, (codec, kind, actual)
                        checks.append([runtime, "large-natural-auto", codec, kind])
                save()

        if os.name == "nt":
            source.write_bytes(text.encode("cp949"))
            for shell in ["powershell", "pwsh"]:
                executable = shutil.which(shell)
                if not executable:
                    report["unavailable"].append(shell)
                    continue
                for codepage in [949, 65001]:
                    destination = root / f"{shell}-{codepage}.jsonl"
                    script = f"""
chcp {codepage} > $null
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
& '{native}' --no-pager --literal --json '검증했다' '{source}' | Out-File -Encoding utf8 -LiteralPath '{destination}'
exit $LASTEXITCODE
"""
                    encoded = base64.b64encode(script.encode("utf-16le")).decode()
                    result = subprocess.run(
                        [executable, "-NoProfile", "-EncodedCommand", encoded],
                        capture_output=True,
                        timeout=60,
                        check=False,
                    )
                    assert result.returncode == 0, (shell, codepage, result.stderr)
                    record = json.loads(destination.read_text(encoding="utf-8-sig"))
                    assert "검증했다" in record["text"], record
                    checks.append([shell, codepage, "UTF-8 pipeline and redirect"])
                    save()
            for codepage in [949, 65001]:
                destination = root / f"cmd-{codepage}.jsonl"
                script = f'chcp {codepage} >nul & "{native}" --no-pager --literal --json 검증했다 "{source}" > "{destination}"'
                result = subprocess.run(
                    f'cmd.exe /d /s /c "{script}"',
                    capture_output=True,
                    timeout=60,
                    check=False,
                )
                assert result.returncode == 0, (codepage, result.stderr)
                assert (
                    "검증했다"
                    in json.loads(destination.read_text(encoding="utf-8"))["text"]
                )
                checks.append(["cmd", codepage, "UTF-8 redirect"])
                save()

    save()
    print(f"입력 인코딩 검증 {len(checks)}건 통과: {args.output}")


if __name__ == "__main__":
    main()
