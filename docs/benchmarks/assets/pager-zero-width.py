import argparse
import errno
import fcntl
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

parser = argparse.ArgumentParser()
parser.add_argument("binary", type=lambda value: str(Path(value).resolve()))
parser.add_argument("resources", type=lambda value: str(Path(value).resolve()))
parser.add_argument("mib", nargs="+", type=int)
args = parser.parse_args()

with tempfile.TemporaryDirectory(prefix="kfind-pager-visible-width-") as folder:
    path = Path(folder) / "source.txt"
    for mib in args.mib:
        with path.open("wb") as source:
            source.write("앞쪽 권한 e".encode())
            part = "\u0301".encode() * (64 * 1024 // 2)
            for _ in range(mib * 16):
                source.write(part)
            source.write(" 뒤쪽 권한\n".encode())
        pid, terminal = pty.fork()
        if pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", 25, 75, 0, 0))
            cmd = ["/usr/bin/time", "-l", args.binary, "--data-dir", args.resources, "--raw",
                   "--color", "always", "--", "n:권한", str(path)]
            os.execve(cmd[0], cmd, {**os.environ, "TERM": "xterm-256color", "LC_ALL": "C"})
        status = None
        try:
            start = time.monotonic()
            total = 0
            tail = b""
            used_pager = False
            while True:
                if time.monotonic() - start > 30:
                    raise TimeoutError("pager did not close")
                ready, _, _ = select.select([terminal], [], [], 1)
                if not ready:
                    continue
                try:
                    part = os.read(terminal, 32768)
                except OSError as error:
                    if error.errno == errno.EIO:
                        break
                    raise
                if not part:
                    break
                total += len(part)
                tail = (tail + part)[-16384:]
                used_pager |= b"\x1b[?1049h" in tail
            _, status = os.waitpid(pid, 0)
            assert os.waitstatus_to_exitcode(status) == 0
            assert used_pager
            rss = int(re.search(rb"(\d+)\s+maximum resident set size", tail)[1])
            assert "뒤쪽".encode() in tail
            print(json.dumps({"combining_mib": mib, "rss": rss, "output_bytes": total}), flush=True)
        finally:
            os.close(terminal)
            if status is None:
                os.kill(pid, signal.SIGKILL)
                os.waitpid(pid, 0)
