"""Windows Native CLI의 인코딩별 프로세스 시간과 최대 RSS를 교대로 측정한다."""

import argparse
import ctypes
import hashlib
import json
import math
import platform
import statistics
import subprocess
import tempfile
import time
from ctypes import wintypes
from pathlib import Path


class MemoryCounters(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
        (name, ctypes.c_size_t)
        for name in [
            "peak_rss",
            "rss",
            "peak_paged",
            "paged",
            "peak_nonpaged",
            "nonpaged",
            "pagefile",
            "peak_pagefile",
        ]
    ]


def measure(command, *, normalize_native_json=False):
    started = time.perf_counter_ns()
    process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    first = process.stdout.read(1)
    first_ns = time.perf_counter_ns() - started if first else None
    remaining, error = process.communicate(timeout=180)
    elapsed = time.perf_counter_ns() - started
    counters = MemoryCounters()
    counters.cb = ctypes.sizeof(counters)
    get_memory = ctypes.WinDLL("psapi").GetProcessMemoryInfo
    get_memory.argtypes = [
        wintypes.HANDLE,
        ctypes.POINTER(MemoryCounters),
        wintypes.DWORD,
    ]
    get_memory.restype = wintypes.BOOL
    if not get_memory(int(process._handle), ctypes.byref(counters), counters.cb):
        raise ctypes.WinError()
    output = first + remaining
    observation = {
        "wall_ms": elapsed / 1e6,
        "first_output_ms": first_ns / 1e6 if first_ns is not None else None,
        "peak_rss_bytes": counters.peak_rss,
        "exit": process.returncode,
        "stdout_sha256": hashlib.sha256(output).hexdigest(),
        "stderr": error.decode("utf-8", errors="replace"),
    }
    if normalize_native_json:
        records = []
        for line in output.decode("utf-8").splitlines():
            record = json.loads(line)
            encoding = record.pop("input_encoding", None)
            assert encoding in (None, "utf-8", "undetermined-ascii"), encoding
            records.append(record)
        observation["normalized_stdout_sha256"] = hashlib.sha256(
            json.dumps(
                records, ensure_ascii=False, sort_keys=True, separators=(",", ":")
            ).encode()
        ).hexdigest()
    return observation


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--baseline-revision", required=True)
    parser.add_argument("--candidate-revision", required=True)
    parser.add_argument("--data-dir", type=Path, required=True)
    parser.add_argument(
        "--source",
        type=Path,
        default=Path("site/public/playground/korean-wikipedia-20231101-ko-1mib.txt"),
    )
    parser.add_argument("--sizes", type=int, nargs="+", default=[1, 16, 100, 256])
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument(
        "--workload",
        action="append",
        choices=["literal-missing", "smart-auto-count", "smart-raw-count"],
    )
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if platform.system() != "Windows":
        parser.error("최대 RSS 측정은 Windows API를 사용합니다.")
    if args.runs < 5:
        parser.error("측정은 5회 이상이어야 합니다.")
    binaries = {
        "baseline": args.baseline.resolve(),
        "candidate": args.candidate.resolve(),
    }
    source = args.source.read_bytes()
    # 저장소의 자연 문장 중 CP949에 손실 없이 표현할 수 있는 완전한 줄만 사용한다.
    lines = []
    for line in source.decode("utf-8").splitlines(keepends=True):
        try:
            line.encode("cp949")
        except UnicodeEncodeError:
            continue
        lines.append(line)
    paragraph = "".join(lines)
    assert paragraph and "검색" in paragraph
    rows = []
    report = {
        "platform": platform.platform(),
        "processor": platform.processor(),
        "python": platform.python_version(),
        "runs": args.runs,
        "warmups": 1,
        "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "source": str(args.source),
        "source_sha256": hashlib.sha256(source).hexdigest(),
        "revisions": {
            "baseline": args.baseline_revision,
            "candidate": args.candidate_revision,
        },
        "binary_sha256": {
            name: hashlib.sha256(path.read_bytes()).hexdigest()
            for name, path in binaries.items()
        },
        "resource_sha256": {
            path.name: hashlib.sha256(path.read_bytes()).hexdigest()
            for path in args.data_dir.glob("*")
            if path.is_file()
        },
        "rows": rows,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="kfind-encoding-bench-") as directory:
        probe_path = Path(directory) / "인코딩 확인.txt"
        probe_command = [
            str(binaries["baseline"]),
            "--embedded",
            "--raw",
            "--literal",
            "--count",
            "--no-pager",
            "--encoding",
            "auto",
            "뷁 똠",
            str(probe_path),
        ]
        probes = {}
        for codec in ["utf-8", "cp949"]:
            data = "뷁 똠 확인했다.\n".encode(codec)
            probe_path.write_bytes(data)
            probes[codec] = {
                "input_sha256": hashlib.sha256(data).hexdigest(),
                **measure(probe_command),
            }
        assert probes["utf-8"]["exit"] == 0 and not probes["utf-8"]["stderr"], probes
        baseline_cp949_auto = all(
            probes["cp949"][field] == probes["utf-8"][field]
            for field in ["exit", "stdout_sha256", "stderr"]
        )
        report["baseline_cp949_auto"] = {
            "supported": baseline_cp949_auto,
            "command": probe_command,
            "probes": probes,
        }
        probe_path.unlink()
        for size in args.sizes:
            target_bytes = size * 1024 * 1024
            text = (
                (paragraph * math.ceil(target_bytes / len(paragraph.encode())))
                .encode()[:target_bytes]
                .decode("utf-8", errors="ignore")
            )
            for codec, encoding in [
                ("utf-8", "auto"),
                ("utf-8", "utf-8"),
                ("cp949", "cp949"),
                ("cp949", "auto"),
                ("utf-16", "auto"),
            ]:
                data = text.encode(codec)
                path = Path(directory) / "원문.txt"
                path.write_bytes(data)
                for workload, flags, query in [
                    (
                        "literal-missing",
                        ["--raw", "--literal", "--count"],
                        "no-such-anchor-9f23",
                    ),
                    ("smart-auto-count", ["--count"], "걷다"),
                    ("smart-raw-count", ["--raw", "--count"], "v:걷다"),
                ]:
                    if args.workload and workload not in args.workload:
                        continue
                    commands = {
                        name: [
                            str(binary),
                            "--data-dir",
                            str(args.data_dir.resolve()),
                            "--threads",
                            "1",
                            "--no-pager",
                            "--encoding",
                            "euc-kr"
                            if name == "baseline" and encoding == "cp949"
                            else encoding,
                        ]
                        + flags
                        + [query, str(path)]
                        for name, binary in binaries.items()
                    }
                    observations = {name: [] for name in binaries}
                    comparable = (
                        not (codec == "cp949" and encoding == "auto")
                        or baseline_cp949_auto
                    )
                    for iteration in range(-1, args.runs):
                        order = (
                            list(binaries)
                            if iteration % 2 == 0
                            else list(reversed(binaries))
                        )
                        for name in order:
                            if name == "baseline" and not comparable:
                                continue
                            value = measure(commands[name])
                            if iteration >= 0:
                                observations[name].append(value)
                    # 실제 지원이 확인된 기준선 조건의 완료 결과만 비교한다.
                    if comparable and all(
                        value["exit"] in (0, 1) and not value["stderr"]
                        for values in observations.values()
                        for value in values
                    ):
                        identities = {
                            (v["exit"], v["stdout_sha256"], v["stderr"])
                            for values in observations.values()
                            for v in values
                        }
                        assert len(identities) == 1, (
                            codec,
                            encoding,
                            workload,
                            observations,
                        )
                    rows.append(
                        {
                            "mib": size,
                            "codec": codec,
                            "encoding": encoding,
                            "workload": workload,
                            "input_bytes": len(data),
                            "decoded_utf8_bytes": len(text.encode()),
                            "input_sha256": hashlib.sha256(data).hexdigest(),
                            "commands": commands,
                            "observations": observations,
                            "status": {
                                name: "unsupported"
                                if not values
                                else "complete"
                                if all(
                                    value["exit"] in (0, 1) and not value["stderr"]
                                    for value in values
                                )
                                else "input-error"
                                for name, values in observations.items()
                            },
                        }
                    )
                    args.output.write_text(
                        json.dumps(report, ensure_ascii=False, indent=2) + "\n",
                        encoding="utf-8",
                    )
                    print(
                        size,
                        codec,
                        encoding,
                        workload,
                        {
                            k: round(statistics.median(v["wall_ms"] for v in values), 2)
                            if values
                            else "unsupported"
                            for k, values in observations.items()
                        },
                        flush=True,
                    )


if __name__ == "__main__":
    main()
