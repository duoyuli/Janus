"""Python on a Windows test machine, for the stand-ins in `backend/testdata`: they are written for macOS
and Janus starts them with an environment of its own, so nothing can be said to them there.
`tests.py` puts this and `fcntl.py` in the machine's Python (`--prepare-python`), which loads it at every start.

- What it reads and writes is UTF-8 with `\\n`, not the system's code page with `\\r\\n`.
- A file stays free for others while it is open, to move and to remove too, and what is appended goes to its
  end whoever else writes to it: `open` itself keeps others out, and moves to the end before it writes.
- `select` also waits on standard input: on Windows it takes sockets alone.
"""

import builtins
import ctypes
import msvcrt
import os
import select
import sys
import time

for stream in (sys.stdin, sys.stdout, sys.stderr):
    if stream is not None:
        stream.reconfigure(encoding="utf-8", newline="\n")

_open, _select = builtins.open, select.select


_create = ctypes.WinDLL("kernel32", use_last_error=True).CreateFileW
_create.restype = ctypes.c_void_p
_create.argtypes = [ctypes.c_wchar_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_void_p, ctypes.c_uint32,
                    ctypes.c_uint32, ctypes.c_void_p]
READ, WRITE, APPEND = 0x80000000, 0x40000000, 0x00100084  # the last: append, read attributes, synchronize
SHARE_ALL, NORMAL, INVALID = 7, 0x80, ctypes.c_void_p(-1).value
CREATE_NEW, CREATE_ALWAYS, OPEN_EXISTING, OPEN_ALWAYS, TRUNCATE = 1, 2, 3, 4, 5


def open_shared(path, flags):
    """`os.open`, for `open` to call (its `opener`)."""
    write = APPEND if flags & os.O_APPEND else WRITE
    access = {os.O_RDONLY: READ, os.O_WRONLY: write, os.O_RDWR: READ | write}[flags & (os.O_WRONLY | os.O_RDWR)]
    if flags & os.O_CREAT:
        how = CREATE_NEW if flags & os.O_EXCL else CREATE_ALWAYS if flags & os.O_TRUNC else OPEN_ALWAYS
    else:
        how = TRUNCATE if flags & os.O_TRUNC else OPEN_EXISTING
    handle = _create(os.fsdecode(path), access, SHARE_ALL, None, how, NORMAL, None)
    if handle == INVALID:
        code = ctypes.get_last_error()
        raise OSError(None, ctypes.FormatError(code), os.fsdecode(path), code)
    return msvcrt.open_osfhandle(handle, flags)


def open_utf8(file, mode="r", buffering=-1, encoding=None, errors=None, newline=None, closefd=True, opener=None):
    if "b" not in mode:
        encoding = encoding or "utf-8"
        newline = "\n" if newline is None and any(m in mode for m in "wax") else newline
    return _open(file, mode, buffering, encoding, errors, newline, closefd, opener or open_shared)


def select_pipe(read, write, other, timeout=None):
    if list(read) != [0] or write or other:
        return _select(read, write, other, timeout)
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
