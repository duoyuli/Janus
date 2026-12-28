"""What the end-to-end tests need of the operating system, macOS or Windows: each function is written for both,
and nothing outside this file asks which one it runs on, but the app's own part (`frontend/macos/e2e/app.py`).
Only the standard library.

On Windows the scripts run on a Python made ready first (`windows/tests.py --only-prepare-python`), in UTF-8
mode (`python -X utf8`): they are written for files in UTF-8 with `\\n`.
"""

import contextlib
import io
import os
import platform
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import zipfile
from datetime import datetime, timedelta, timezone

WINDOWS = sys.platform == "win32"
# What Janus is built for, as the agents' own programs on npm name their package for it: on Windows x64 alone, also
# on an Arm machine, which runs it translated.
_ARM = not WINDOWS and platform.machine().lower() in ("arm64", "aarch64")
NPM_PLATFORM = ("windows-" if WINDOWS else "darwin-") + ("arm64" if _ARM else "x64")
# The program Codex operates the computer with, in the agent's folder for it, and the folder of the `codex` that comes
# with its runtime, in the runtime's.
COMPUTER_USE = ("Codex Computer Use/codex-computer-use.exe" if WINDOWS else
                "Codex Computer Use.app/Contents/SharedSupport/SkyComputerUseClient.app/Contents/MacOS/SkyComputerUseClient")
CODEX_BIN = "node_modules/@openai/codex-{}-{}/vendor/{}-{}/bin".format(
    "win32" if WINDOWS else "darwin", "arm64" if _ARM else "x64", "aarch64" if _ARM else "x86_64",
    "pc-windows-msvc" if WINDOWS else "apple-darwin")


# How many times as long as on a Mac the same work takes: Windows is run on GitHub's machines of four cores, where
# starting a program and writing a file cost more too.
SLOWER = 2 if WINDOWS else 1
# File names as odd as the system allows, each a trap for what reads Git's or a shell's lines.
ODD_NAMES = ("引'号.md", "换%行;$(x).md") if WINDOWS else ("引\"号.md", "换\n行.md")
# A command of several lines in the shell a person's commands run in, which prints the second.
LONG_COMMAND = "@'\n脚本的第二行\n'@" if WINDOWS else "cat <<'EOF'\n脚本的第二行\nEOF"


def here(text):
    """`text`, Chinese and written as a Mac has it, as the service says it on this system (`here!` in the backend)."""
    return re.sub(r" ?\bMac\b ?", "电脑", text) if WINDOWS else text


def say_error(text):
    """A command in that shell that prints `text` as an error."""
    return f"[Console]::Error.WriteLine('{text}')" if WINDOWS else f"echo {text} >&2"


def go_on(note):
    """A command in that shell that writes its process id to the file `note` and goes on for ten minutes."""
    if WINDOWS:
        return f"Set-Content -Encoding ascii -LiteralPath '{note}' -Value $PID; Start-Sleep 600"
    return f"echo $$ > '{note}'; sleep 600; true"


def one_after_another(*commands):
    """`commands` in that shell, each run only when the one before went well."""
    if not WINDOWS:
        return " && ".join(commands)
    *before, last = commands
    return "".join(f"{c}; if ($?) {{ " for c in before) + last + " }" * len(before)


def in_every_shell(line, env):
    """What `line` prints, in the environment `env`, in each shell a person or their agent may have here, by the shell's name."""
    if WINDOWS:
        git = os.path.join(os.path.dirname(os.path.dirname(shutil.which("git"))), "bin", "bash.exe")
        runs = {**{shell: [shell, "-NoProfile", "-Command", line] for shell in ("powershell", "pwsh")},
                "cmd": f'cmd /d /s /c "{line}"', "Git Bash": [git, "-c", line]}
    else:
        runs = {shell: [shell, "-c", line] for shell in ("sh", "zsh")}
    return {shell: subprocess.run(run, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=60, env=env).stdout
            for shell, run in runs.items()}


def program(name):
    """The file name of the program `name`."""
    return name + ".exe" if WINDOWS else name


def lock_file(name):
    """Where this account's lock `name` for the whole machine is: a fixed place, as the temporary directory
    may differ between the sessions that ask for it."""
    return os.path.join(tempfile.gettempdir(), name + ".lock") if WINDOWS else os.path.join("/tmp", f"{name}-{os.getuid()}.lock")


def lock(file, wait):
    """Hold `file`'s lock until it is closed; without `wait`, whether it was free."""
    if WINDOWS:
        import msvcrt
        # Far past the end: what a lock covers nobody else can read, and the file says who holds it.
        at = os.lseek(file.fileno(), 0, os.SEEK_CUR)
        os.lseek(file.fileno(), 1 << 30, os.SEEK_SET)
        try:
            while True:
                try:
                    msvcrt.locking(file.fileno(), msvcrt.LK_LOCK if wait else msvcrt.LK_NBLCK, 1)
                    return True
                except OSError:
                    if not wait:
                        return False
        finally:
            os.lseek(file.fileno(), at, os.SEEK_SET)
    import fcntl
    try:
        fcntl.flock(file, fcntl.LOCK_EX | (0 if wait else fcntl.LOCK_NB))
        return True
    except BlockingIOError:
        return False


def lower_priority():
    """Run this process and what it starts after the person's own programs."""
    if WINDOWS:
        import ctypes
        BELOW_NORMAL = 0x4000
        ctypes.windll.kernel32.SetPriorityClass(ctypes.c_void_p(ctypes.windll.kernel32.GetCurrentProcess()), BELOW_NORMAL)
    else:
        os.setpriority(os.PRIO_PROCESS, 0, max(10, os.getpriority(os.PRIO_PROCESS, 0)))


def ask_to_end(proc):
    """Ask the service to end, as its app does. Windows has nothing to ask it with: it is ended at once."""
    if WINDOWS:
        proc.kill()
    else:
        proc.send_signal(signal.SIGTERM)


def alive(pid):
    """Whether process `pid` still runs."""
    if WINDOWS:
        return pid in processes()
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False


def outlive_a_killed_service(running):
    """Which of the processes `running` under the service may go on once it is killed. Windows ends them all with
    it. On macOS an agent ends as its input closes, but what the agent started need not."""
    if WINDOWS:
        return {}
    now = processes()
    return {p: name for p, name in running.items() if p in now and now[p][0] in running}


def processes():
    """Every process there is: its parent's id and its program, by its own id."""
    if not WINDOWS:
        out = subprocess.run(["ps", "-axo", "pid=,ppid=,stat=,comm="], capture_output=True, text=True, check=True).stdout
        rows = [line.split(None, 3) for line in out.splitlines()]
        # One that ended and that its parent has not asked after yet is none.
        return {int(r[0]): (int(r[1]), r[3] if len(r) > 3 else "") for r in rows if not r[2].startswith("Z")}
    import ctypes
    from ctypes import wintypes

    class Entry(ctypes.Structure):
        _fields_ = [("size", wintypes.DWORD), ("usage", wintypes.DWORD), ("pid", wintypes.DWORD), ("heap", ctypes.c_size_t),
                    ("module", wintypes.DWORD), ("threads", wintypes.DWORD), ("parent", wintypes.DWORD), ("priority", wintypes.LONG),
                    ("flags", wintypes.DWORD), ("name", wintypes.WCHAR * 260)]

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
    kernel.Process32FirstW.argtypes = kernel.Process32NextW.argtypes = [wintypes.HANDLE, ctypes.POINTER(Entry)]
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    SNAPPROCESS = 2
    shot = kernel.CreateToolhelp32Snapshot(SNAPPROCESS, 0)
    if shot == wintypes.HANDLE(-1).value:
        raise ctypes.WinError(ctypes.get_last_error())
    found, entry = {}, Entry(size=ctypes.sizeof(Entry))
    more = kernel.Process32FirstW(shot, ctypes.byref(entry))
    while more:
        found[entry.pid] = (entry.parent, entry.name)
        more = kernel.Process32NextW(shot, ctypes.byref(entry))
    kernel.CloseHandle(shot)
    return found


def started_by(pid):
    """The processes that came of `pid`, however far down: their programs by their ids."""
    all_, found, new = processes(), {}, {pid}
    while new:
        new = {p for p, (parent, _) in all_.items() if parent in new and p not in found and p != pid}
        found.update({p: all_[p][1] for p in new})
    return found


def python_program(at, script, python):
    """Put a program at `at` that runs the Python `script` with what it is started with."""
    os.makedirs(os.path.dirname(at), exist_ok=True)
    if WINDOWS:
        # Windows starts only programs of its own: this is the launcher pip gives the commands of a package,
        # which runs the Python named in it on the archive at its end.
        import pip
        launcher = os.path.join(os.path.dirname(pip.__file__), "_vendor", "distlib", "t64.exe")
        archive = io.BytesIO()
        with zipfile.ZipFile(archive, "w") as z:
            z.writestr("__main__.py", f"import runpy\nrunpy.run_path({script!r}, run_name='__main__')\n")
        with open(launcher, "rb") as f, open(at, "wb") as out:
            out.write(f.read() + f'#!"{python}"\n'.encode() + archive.getvalue())
    else:
        with open(at, "w") as f:
            f.write(f"#!/bin/sh\nexec {shlex.quote(python)} {shlex.quote(script)} \"$@\"\n")
        os.chmod(at, 0o755)


def link_folder(target, at):
    """A link at `at` to the folder `target`, as Janus makes one: a junction on Windows, which needs no right
    of its own."""
    if WINDOWS:
        import _winapi
        _winapi.CreateJunction(os.path.normpath(os.path.join(os.path.dirname(at), target)), at)
    else:
        os.symlink(target, at)


def is_link(at):
    return os.path.islink(at) or WINDOWS and os.path.isjunction(at)


def leads_to(at, target):
    """Whether `at` is a link to `target`, not a copy of it. An account that may make no link to a file gets
    a second name of it on Windows."""
    if is_link(at):
        return same_path(at, target)
    return WINDOWS and os.path.isfile(at) and os.path.samefile(at, target)


@contextlib.contextmanager
def undeletable(folder):
    """While it is open, `folder` has a file that cannot be deleted."""
    os.makedirs(folder)
    file = os.open(os.path.join(folder, "x.log"), os.O_CREAT | os.O_WRONLY)
    try:
        # On Windows a file `os.open` holds is enough (`open` lets others delete it, `windows/python`).
        if not WINDOWS:
            os.chmod(folder, 0o500)
        yield
    finally:
        os.close(file)
        if not WINDOWS:
            os.chmod(folder, 0o700)


def remove_tree(path):
    """Delete a folder with what may only be read in it, as Git's objects are: Windows deletes no such file."""
    def allow(remove, at, _):
        os.chmod(at, 0o700)
        remove(at)
    shutil.rmtree(path, onerror=allow)


def local_time(at, zone):
    """The date and time in `zone` at `at`, seconds since 1970. Python has no time zones on Windows: they are
    asked of the system, by its own names."""
    if not WINDOWS:
        from zoneinfo import ZoneInfo
        return datetime.fromtimestamp(at, ZoneInfo(zone))
    name = {"America/New_York": "Eastern Standard Time", "Asia/Tokyo": "Tokyo Standard Time"}[zone]
    utc = datetime.fromtimestamp(at, timezone.utc)
    asked = f"[TimeZoneInfo]::FindSystemTimeZoneById('{name}').GetUtcOffset([DateTimeOffset]'{utc.isoformat()}').TotalMinutes"
    out = subprocess.run(["powershell", "-NoProfile", "-Command", asked], capture_output=True, text=True, check=True).stdout
    return utc.astimezone(timezone(timedelta(minutes=float(out))))


def same_path(a, b):
    """Whether two paths name the same place, however each is written."""
    return os.path.normcase(os.path.realpath(a)) == os.path.normcase(os.path.realpath(b))
