import argparse
import errno
import fcntl
import hashlib
import json
import os
import pty
import re
import select
import signal
import struct
import tempfile
import termios
import time
from pathlib import Path


def make_source(path, size):
    first = "앞쪽 권한 ".encode()
    last = " 뒤쪽 권한\n".encode()
    chunk = b"padding " * 8192
    digest = hashlib.sha256()
    with path.open("wb") as writer:
        writer.write(first)
        digest.update(first)
        remaining = size - len(first) - len(last)
        while remaining:
            part = chunk[:remaining]
            writer.write(part)
            digest.update(part)
            remaining -= len(part)
        writer.write(last)
        digest.update(last)
    return digest.hexdigest()


def measure(binary, resources, path):
    start = time.monotonic()
    pid, terminal = pty.fork()
    if pid == 0:
        fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", 2, 75, 0, 0))
        command = ["/usr/bin/time", "-l", binary, "--data-dir", resources,
                   "--raw", "--column", "--color", "always", "--", "n:권한", str(path)]
        os.execve(command[0], command, {**os.environ, "TERM": "xterm-256color", "LC_ALL": "C"})
    transcript = bytearray()
    first = second = None
    status = None
    try:
        while True:
            ready, _, _ = select.select([terminal], [], [], 2)
            if time.monotonic() - start > 120:
                raise TimeoutError(bytes(transcript)[-1500:])
            if not ready:
                continue
            try:
                part = os.read(terminal, 8192)
            except OSError as error:
                if error.errno == errno.EIO:
                    break
                raise
            if not part:
                break
            transcript.extend(part)
            if len(transcript) > 131072:
                del transcript[:-65536]
            if first is None and b"1/2" in transcript and "앞쪽".encode() in transcript:
                first = time.monotonic() - start
                os.write(terminal, b"j")
            if first is not None and second is None and b"2/2" in transcript and "뒤쪽".encode() in transcript:
                second = time.monotonic() - start
                os.write(terminal, b"q")
        _, status = os.waitpid(pid, 0)
        assert os.waitstatus_to_exitcode(status) == 0, bytes(transcript)[-1500:]
        assert first is not None and second is not None, bytes(transcript)[-1500:]
        rss = int(re.search(rb"(\d+)\s+maximum resident set size", transcript)[1])
        return {"first_ms": first * 1000, "second_ms": second * 1000, "rss": rss}
    finally:
        os.close(terminal)
        if status is None:
            os.kill(pid, signal.SIGKILL)
            os.waitpid(pid, 0)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=lambda value: str(Path(value).resolve()))
    parser.add_argument("resources", type=lambda value: str(Path(value).resolve()))
    parser.add_argument("mib", type=int, nargs="+", choices=[1, 4, 16, 64, 256])
    args = parser.parse_args()
    results = []
    with tempfile.TemporaryDirectory(prefix="kfind-pager-line-") as directory:
        path = Path(directory) / "source.txt"
        for mib in args.mib:
            size = mib * 1024 * 1024
            checksum = make_source(path, size)
            results.append({"mib": mib, "sha256": checksum, **measure(args.binary, args.resources, path)})
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
