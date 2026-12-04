import argparse
import errno
import fcntl
import hashlib
import json
import os
import pty
import re
import select
import struct
import subprocess
import tempfile
import termios
import time
from pathlib import Path


def session():
    os.setsid()
    fcntl.ioctl(0, termios.TIOCSCTTY, 0)


def measure(binary, resources, source):
    master, slave = pty.openpty()
    try:
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 25, 100, 0, 0))
        with tempfile.TemporaryFile() as errors:
            start = time.monotonic_ns()
            with subprocess.Popen(
                ["/usr/bin/time", "-l", binary, "--data-dir", resources,
                 "--raw", "--color", "always", "--", "n:사용자", source],
                stdin=slave, stdout=slave, stderr=errors,
                preexec_fn=session, env={**os.environ, "TERM": "xterm-256color"},
            ) as run:
                os.close(slave)
                slave = None
                screen = bytearray()
                first = None
                try:
                    while run.poll() is None:
                        readable, _, _ = select.select([master], [], [], 30)
                        if not readable:
                            raise RuntimeError("pager did not render or exit")
                        try:
                            screen.extend(os.read(master, 4096))
                        except OSError as error:
                            if error.errno == errno.EIO:
                                break
                            raise
                        if first is None and "사용자가".encode() in screen:
                            first = time.monotonic_ns()
                            os.write(master, b"q")
                    assert run.wait(timeout=5) == 0
                finally:
                    if run.poll() is None:
                        run.terminate()
                assert b"\x1b[?1049h" in screen
                assert first is not None
                errors.seek(0)
                rss = int(re.search(rb"(\d+)\s+maximum resident set size", errors.read())[1])
                return {"ms": (first - start) / 1_000_000, "rss": rss}
    finally:
        os.close(master)
        if slave is not None:
            os.close(slave)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("resources", type=Path)
    args = parser.parse_args()
    observations = []
    with tempfile.TemporaryDirectory(prefix="kfind-pager-columns-") as directory:
        source = Path(directory) / "input.txt"
        for size in [4, 16]:
            bytes_per_half = size * 1024**2 // 2
            pad = b"a" * (bytes_per_half - 1) + b" "
            data = pad + "사용자가 저장했다.".encode() + b" " + pad + b"\n"
            source.write_bytes(data)
            observations.append({
                "bytes": len(data),
                "sha256": hashlib.sha256(data).hexdigest(),
                "samples": {"baseline": [], "candidate": []},
            })
            del data, pad
            samples = observations[-1]["samples"]
            builds = [("baseline", args.baseline), ("candidate", args.candidate)]
            for round_index in range(6):
                for label, binary in builds if round_index % 2 == 0 else reversed(builds):
                    observed = measure(binary.resolve(), args.resources.resolve(), source)
                    if round_index:
                        samples[label].append(observed)
    print(json.dumps(observations, indent=2))


if __name__ == "__main__":
    main()
