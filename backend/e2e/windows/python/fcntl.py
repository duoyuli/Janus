"""The one call of `fcntl` the stand-ins make, for Windows (see `sitecustomize.py`): wait for a file's lock
and hold it until the file is closed."""

import msvcrt
import time

LOCK_EX = 2


def flock(file, _how):
    while True:
        try:
            file.seek(0)
            return msvcrt.locking(file.fileno(), msvcrt.LK_NBLCK, 1)
        except OSError:
            time.sleep(0.01)
