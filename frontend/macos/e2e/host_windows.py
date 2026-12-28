"""What `app.py` needs of Windows (`host_mac.py` is the same for the Mac)."""

import json
import os
import subprocess

from lib import ROOT, run


def build(tests, skip_build, **kw):
    """The app built from this checkout, as a folder that carries what it needs: its binary. `tests` builds
    nothing more: `dotnet test` builds its own."""
    out = os.path.join(ROOT, "frontend", "windows", "bin", "app")
    if not skip_build:
        run(["dotnet", "publish", os.path.join(ROOT, "frontend", "windows", "src", "Janus"), "-c", "Release", "-o", out, "-v", "q"], **kw)
    return os.path.join(out, "Janus.exe")


def _settings(home, suite):
    # `JanusHome.Settings` in frontend/windows/src/Janus.Base/JanusHome.cs.
    return os.path.join(home, "data", "app", suite + ".json")


def write_settings(home, suite, settings):
    """The local settings an app of `suite` starts with."""
    path = _settings(home, suite)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(settings, f, ensure_ascii=False)


def kept_settings(home, suite):
    """The local settings an app of `suite` left."""
    with open(_settings(home, suite), encoding="utf-8") as f:
        return json.load(f)


def drop_settings(home, suite):
    if os.path.exists(_settings(home, suite)):
        os.remove(_settings(home, suite))


def end(proc):
    """End the app with what it started: there is no signal it could hear and stop its service by itself."""
    subprocess.run(["taskkill", "/T", "/F", "/PID", str(proc.pid)], capture_output=True)


def free_screen():
    """What the taskbar leaves of the screen: left, top, right, bottom."""
    import ctypes  # Only Windows has what is asked here.
    from ctypes import wintypes
    work_area, at = 0x30, wintypes.RECT()
    ctypes.windll.user32.SystemParametersInfoW(work_area, 0, ctypes.byref(at), 0)
    return at.left, at.top, at.right, at.bottom


def has_icon(pid, title):
    """Whether the window of `pid` called `title` gives Windows a picture for it, in both sizes."""
    import ctypes
    from ctypes import wintypes
    user, get_icon, found = ctypes.WinDLL("user32"), 0x7F, []
    user.SendMessageW.argtypes, user.SendMessageW.restype = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM], ctypes.c_ssize_t

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(window, _):
        owner, name = wintypes.DWORD(), ctypes.create_unicode_buffer(256)
        user.GetWindowThreadProcessId(window, ctypes.byref(owner))
        user.GetWindowTextW(window, name, 256)
        if owner.value == pid and name.value == title and user.IsWindowVisible(window):
            found.append(all(user.SendMessageW(window, get_icon, size, 0) for size in (0, 1)))
        return True
    user.EnumWindows(each, 0)
    return found == [True]
