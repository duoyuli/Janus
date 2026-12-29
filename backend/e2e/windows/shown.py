"""Which windows open on Windows while something runs, and whose they are."""
# @project-doc docs/operations/20261227-windows.md#real_agents

import ctypes
import os
import subprocess
import threading
import time
from ctypes import wintypes

# Windows opens its widgets by itself. By name alone, not all that is Windows' own: so is the console a command would show.
NOT_OURS = ("WindowsDashboard",)


def program(pid):
    """Where the program of a process is, or nothing when Windows does not say."""
    kernel = ctypes.windll.kernel32
    kernel.OpenProcess.restype = wintypes.HANDLE
    process = wintypes.HANDLE(kernel.OpenProcess(0x1000, False, pid))  # PROCESS_QUERY_LIMITED_INFORMATION
    if not process:
        return ""
    path, size = ctypes.create_unicode_buffer(1000), wintypes.DWORD(1000)
    kernel.QueryFullProcessImageNameW(process, 0, path, ctypes.byref(size))
    kernel.CloseHandle(process)
    return path.value


def windows():
    """The windows anyone could see now but Windows' widgets, by handle: the class and title of each, whose it is (the process
    and its program), and the class of the window it belongs to."""
    found = {}
    user = ctypes.windll.user32
    user.GetWindow.restype = wintypes.HWND

    def text(ask, hwnd):
        said = ctypes.create_unicode_buffer(200)
        ask(wintypes.HWND(hwnd), said, 200)
        return said.value

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(hwnd, _):
        if user.IsWindowVisible(hwnd):
            name = text(user.GetClassNameW, hwnd)
            if name not in NOT_OURS:
                pid = wintypes.DWORD()
                user.GetWindowThreadProcessId(wintypes.HWND(hwnd), ctypes.byref(pid))
                owner = user.GetWindow(wintypes.HWND(hwnd), 4)  # GW_OWNER
                found[hwnd] = {"class": name, "title": text(user.GetWindowTextW, hwnd), "pid": pid.value,
                               "program": program(pid.value), "of": text(user.GetClassNameW, owner) if owner else ""}
        return True

    user.EnumWindows(each, 0)
    return found


def of_taskbar(window):
    """Whether it is what Windows' taskbar shows over itself, such as the name of what the pointer rests on, which the steps before may
    leave there. Both the process and the window it belongs to say so: a folder someone opens is Explorer's too."""
    return window["of"] == "Shell_TrayWnd" and window["program"].lower() == os.environ["SystemRoot"].lower() + "\\explorer.exe"


class Watch:
    """Which windows open while it runs. What a program of its own would open is seen first, so that seeing
    none means none."""

    def __init__(self):
        self.before, self.seen, self.over = set(windows()), {}, threading.Event()
        threading.Thread(target=self.look, daemon=True).start()
        control = subprocess.Popen(["cmd", "/c", "ping -n 3 127.0.0.1 >nul"], creationflags=subprocess.CREATE_NEW_CONSOLE)
        control.wait()
        self.works = bool(self.opened())
        # Its window stays a moment longer than the program, and would count as one of Janus's.
        until = time.monotonic() + 10
        while windows().keys() - self.before and time.monotonic() < until:
            time.sleep(0.05)
        time.sleep(0.5)
        self.seen.clear()

    def look(self):
        while not self.over.wait(0.05):
            for hwnd, window in windows().items():
                if hwnd not in self.before and hwnd not in self.seen:
                    self.seen[hwnd] = {"at": time.strftime("%H:%M:%S"), **window}

    def opened(self):
        """Those that count: all but the taskbar's own."""
        return [w for w in list(self.seen.values()) if not of_taskbar(w)]
