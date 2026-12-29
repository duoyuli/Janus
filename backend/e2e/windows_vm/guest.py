"""在 Windows 虚拟机的桌面会话里跑一步测试（janus_tests.py 用 pythonw 打开它，所以没有窗口）。

    pythonw guest.py <名字>     # 读 C:\\janus-run\\steps\\<名字>.json，写同名的 .log，最后写 .done
"""

import ctypes
import json
import os
import subprocess
import sys
import time

STEPS = r"C:\janus-run\steps"


def let_in_front():
    """让测试打开的窗口能到最前面。Windows 不让后台启动的程序抢前台，任务栏上闪一下就算了，模拟的按键到不了它那里。

    只在这次登录里有效；写进注册表不起作用。先敲一下 Alt，Windows 才肯改。
    """
    alt, up, set_foreground_lock_timeout = 0x12, 2, 0x2001
    user = ctypes.WinDLL("user32")
    user.keybd_event(alt, 0, 0, 0)
    user.keybd_event(alt, 0, up, 0)
    time.sleep(0.1)
    return bool(user.SystemParametersInfoW(set_foreground_lock_timeout, 0, ctypes.c_void_p(0), 0))


def type_without_an_editor():
    """把中文的输入法换成美式键盘：拼音开着时，模拟的按键会先被它收走。界面语言不变，还原虚拟机后就没有了。"""
    done = subprocess.run(["powershell", "-NoProfile", "-Command", """$ErrorActionPreference = 'Stop'; [Console]::OutputEncoding = [Text.Encoding]::UTF8
        $list = Get-WinUserLanguageList
        foreach ($language in $list) { if ($language.LanguageTag -like 'zh*') { $language.InputMethodTips.Clear(); $language.InputMethodTips.Add('0804:00000409') } }
        Set-WinUserLanguageList $list -Force -WarningAction SilentlyContinue
        $now = foreach ($language in Get-WinUserLanguageList) { foreach ($tip in $language.InputMethodTips) { "$($language.LanguageTag) $tip" } }
        $now -join ', '"""], capture_output=True, stdin=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW)
    now = done.stdout.decode(errors="replace").strip()
    # 输入法的编号带大括号，键盘的不带。
    return "{" not in now and done.returncode == 0, now or f"读不到换成了什么 {done.stderr.decode(errors='replace').strip()}"


def main(name):
    at = os.path.join(STEPS, name)
    with open(at + ".json", encoding="utf-8") as f:
        step = json.load(f)
    began, code = time.monotonic(), 0
    env = {**os.environ, **step["env"]}
    with open(at + ".log", "wb", buffering=0) as log:
        if step["window"] and not let_in_front():
            log.write("没能让窗口到最前面，要按键的场景可能过不了\n".encode())
        if step["window"]:
            fine, said = type_without_an_editor()
            log.write(f"键盘：{said}\n".encode())
            if not fine:
                log.write("中文输入法还在，要打字的场景过不了，没有往下跑\n".encode())
                code, step["commands"] = 1, []
        try:
            for command in step["commands"]:
                left = step["limit"] - (time.monotonic() - began)
                log.write(f"\n> {' '.join(command['argv'])}\n".encode())
                # 有一个看不见的控制台，它启动的程序就不会各开一个窗口。
                child = subprocess.Popen(command["argv"], cwd=command["cwd"], env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=log,
                                         creationflags=subprocess.CREATE_NO_WINDOW)
                try:
                    code = child.wait(max(left, 1))
                except subprocess.TimeoutExpired:
                    subprocess.run(["taskkill", "/T", "/F", "/PID", str(child.pid)], capture_output=True, creationflags=subprocess.CREATE_NO_WINDOW)
                    log.write(f"\n超过 {step['limit']} 秒没有结束，已停掉\n".encode())
                    code = 124
                if code:
                    break
        except OSError as e:
            log.write(f"\n没能启动：{e}\n".encode())
            code = 127
    with open(at + ".new", "w", encoding="utf-8") as f:
        json.dump({"code": code, "seconds": time.monotonic() - began}, f)
    os.replace(at + ".new", at + ".done")


if __name__ == "__main__":
    main(sys.argv[1])
