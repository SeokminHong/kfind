"""크기가 다른 파일의 UTF-8·혼합 인코딩 디렉터리 검색을 대조한다."""

import argparse
import hashlib
import json
import math
import platform
import tempfile
from pathlib import Path

from benchmark import measure


def main():
    parser = argparse.ArgumentParser()
    for name in ["baseline", "candidate", "data-dir", "output"]:
        parser.add_argument(f"--{name}", type=Path, required=True)
    for name in ["baseline-revision", "candidate-revision"]:
        parser.add_argument(f"--{name}", required=True)
    args = parser.parse_args()
    source = Path(
        "site/public/playground/korean-wikipedia-20231101-ko-1mib.txt"
    ).read_bytes()
    lines = []
    for line in source.decode().splitlines(keepends=True):
        try:
            line.encode("cp949")
        except UnicodeEncodeError:
            continue
        lines.append(line)
    paragraph = ("뷁 똠\n" + "".join(lines)).encode()
    variants = {
        "baseline-utf8": (args.baseline.resolve(), ["utf-8"] * 3),
        "candidate-utf8": (args.candidate.resolve(), ["utf-8"] * 3),
        "candidate-mixed": (args.candidate.resolve(), ["utf-8", "cp949", "utf-16"]),
    }
    report = {
        "revisions": {
            "baseline": args.baseline_revision,
            "candidate": args.candidate_revision,
        },
        "platform": platform.platform(),
        "python": platform.python_version(),
        "source_sha256": hashlib.sha256(source).hexdigest(),
        "binary_sha256": {
            name: hashlib.sha256(path.read_bytes()).hexdigest()
            for name, path in [
                ("baseline", args.baseline),
                ("candidate", args.candidate),
            ]
        },
        "resource_sha256": {
            path.name: hashlib.sha256(path.read_bytes()).hexdigest()
            for path in args.data_dir.glob("*")
            if path.is_file()
        },
        "warmups": 1,
        "runs": 5,
        "inputs": {},
        "rows": [],
    }
    with tempfile.TemporaryDirectory(prefix="kfind-mixed-bench-") as directory:
        root = Path(directory)
        documents = []
        for size in [4096, 65536, 1024**2, 16 * 1024**2]:
            text = (paragraph * math.ceil(size / len(paragraph)))[:size].decode(
                errors="ignore"
            )
            for index in range(3):
                documents.append((root / f"한글-{size}-{index}.txt", text, index))
        for workload, flags, query in [
            ("literal-missing", ["--literal", "--count"], "missing-anchor-9f23"),
            ("smart-raw-count", ["--count"], "v:걷다"),
        ]:
            values = {name: [] for name in variants}
            commands = {}
            for iteration in range(-1, 5):
                order = list(variants)
                if iteration % 2:
                    order.reverse()
                for name in order:
                    binary, codecs = variants[name]
                    inputs = []
                    for path, text, index in documents:
                        data = text.encode(codecs[index])
                        path.write_bytes(data)
                        inputs.append(
                            {
                                "name": path.name,
                                "codec": codecs[index],
                                "bytes": len(data),
                                "decoded_utf8_bytes": len(text.encode()),
                                "sha256": hashlib.sha256(data).hexdigest(),
                            }
                        )
                    report["inputs"][name] = inputs
                    command = [
                        str(binary),
                        "--data-dir",
                        str(args.data_dir.resolve()),
                        "--raw",
                        "--threads",
                        "1",
                        "--sort",
                        "path",
                        "--no-pager",
                        *flags,
                        query,
                        str(root),
                    ]
                    commands[name] = command
                    value = measure(command)
                    assert value["exit"] in (0, 1) and not value["stderr"], (
                        name,
                        value,
                    )
                    if iteration >= 0:
                        values[name].append(value)
            assert (
                len({v["stdout_sha256"] for group in values.values() for v in group})
                == 1
            )
            report["rows"].append(
                {"workload": workload, "commands": commands, "observations": values}
            )
            print(workload, "전체 출력 일치", flush=True)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
