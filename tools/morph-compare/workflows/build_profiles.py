from __future__ import annotations

import argparse
import gzip
import os
import shutil
import subprocess
from pathlib import Path
from time import perf_counter_ns

from run import ROOT, atomic_json, command_output, environment, file_identity

PROFILES = {
    "core": [],
    "robust": ["robust"],
    "contextual": ["contextual-evidence"],
    "all": ["robust", "contextual-evidence"],
}


def artifact(path):
    data = path.read_bytes()
    brotli = subprocess.run(
        ["brotli", "-q", "5", "-c"], input=data, capture_output=True, check=True
    )
    return {
        **file_identity(str(path)),
        "gzip_bytes": len(gzip.compress(data, compresslevel=9, mtime=0)),
        "brotli_bytes": len(brotli.stdout),
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    parser.add_argument("--target", action="append", choices=["native", "wasm"])
    parser.add_argument("--profile", action="append", choices=PROFILES)
    parser.add_argument("--resource", type=Path, action="append", default=[])
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    build_target = out / "cargo"
    env = environment(shutil.which("python3"))
    env["wasm_pack"] = (
        command_output(["wasm-pack", "--version"])
        if shutil.which("wasm-pack")
        else None
    )
    env["cargo"] = command_output(["cargo", "--version"])
    env["brotli"] = command_output(["brotli", "--version"])
    report = {
        "environment": env,
        "dependency_cache": "shared within matrix",
        "compression": {"gzip": 9, "brotli": 5},
        "rows": [],
        "resources": [artifact(path.resolve()) for path in args.resource],
    }
    for family in args.target or ("native", "wasm"):
        for profile in args.profile or PROFILES:
            features = PROFILES[profile]
            feature_flags = ["--features", ",".join(features)] if features else []
            common = ["--locked", "--no-default-features"]
            if family == "native":
                command = [
                    "cargo",
                    "build",
                    "-p",
                    "kfind-cli",
                    "--release",
                    *common,
                    *feature_flags,
                ]
                names = ["kfind"] + [
                    name
                    for feature, name in [
                        ("robust", "kfind-robust"),
                        ("contextual-evidence", "kfind-contextual-evidence"),
                    ]
                    if feature in features
                ]
                paths = [build_target / "release" / name for name in names]
            else:
                package = out / f"wasm-{profile}"
                command = [
                    "wasm-pack",
                    "build",
                    "crates/kfind-wasm",
                    "--target",
                    "nodejs",
                    "--out-dir",
                    str(package),
                    "--out-name",
                    "kfind",
                    "--release",
                    "--",
                    *common,
                    *feature_flags,
                ]
                paths = [package / "kfind_bg.wasm"]
            start = perf_counter_ns()
            process = subprocess.run(
                command,
                cwd=ROOT,
                capture_output=True,
                text=True,
                env={**os.environ, "CARGO_TARGET_DIR": str(build_target)},
            )
            elapsed = perf_counter_ns() - start
            row = {
                "target": family,
                "profile": profile,
                "features": features,
                "command": command,
                "build_ns": elapsed,
                "exit_code": process.returncode,
            }
            (out / f"{family}-{profile}.log").write_text(
                process.stdout + process.stderr, encoding="utf-8"
            )
            if process.returncode == 0:
                row["artifacts"] = [artifact(path) for path in paths]
                if family == "wasm":
                    row["package_bytes"] = sum(
                        file.stat().st_size
                        for file in package.iterdir()
                        if file.is_file()
                    )
            report["rows"].append(row)
            atomic_json(out / "report.json", report)
    return int(any(row["exit_code"] for row in report["rows"]))


if __name__ == "__main__":
    raise SystemExit(main())
