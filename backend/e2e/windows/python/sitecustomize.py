"""Python on a Windows test machine, for the stand-ins in `backend/testdata`: they are written for macOS
and Janus starts them with an environment of its own, so nothing can be said to them there.
`tests.py` puts this and `fcntl.py` in the machine's Python (`--prepare-python`), which loads it at every start.

- What it reads and writes is UTF-8 with `\\n`, not the system's code page with `\\r\\n`.
- `select` also waits on standard input: on Windows it takes sockets alone.
"""

import builtins
import select
import sys
import time

for stream in (sys.stdin, sys.stdout, sys.stderr):
    if stream is not None:
        stream.reconfigure(encoding="utf-8", newline="\n")

_open, _select = builtins.open, select.select


def open_utf8(file, mode="r", buffering=-1, encoding=None, errors=None, newline=None, *args, **kwargs):
    if "b" not in mode:
        encoding = encoding or "utf-8"
        newline = "\n" if newline is None and any(m in mode for m in "wax") else newline
    return _open(file, mode, buffering, encoding, errors, newline, *args, **kwargs)


def select_pipe(read, write, other, timeout=None):
    if list(read) != [0] or write or other:
        return _select(read, write, other, timeout)
    import ctypes
    import msvcrt
    pipe, waiting = ctypes.c_void_p(msvcrt.get_osfhandle(0)), ctypes.c_ulong()
    end = None if timeout is None else time.monotonic() + timeout
    while True:
        # A pipe closed at the other end reads as ready too: the read then finds the end.
        there = ctypes.windll.kernel32.PeekNamedPipe(pipe, None, 0, None, ctypes.byref(waiting), None)
        if waiting.value or not there:
            return [0], [], []
        if end is not None and time.monotonic() >= end:
            return [], [], []
        time.sleep(0.01)


builtins.open = open_utf8
select.select = select_pipe
