"""Janus by the clock of the taskbar: the window put away, the notifications, and the ways the app ends."""

import contextlib
import os
import subprocess
import time

import host_windows
from app import drawn
from lib import subtask, wait
from scenarios import leave, left_to_person, names, runs, scenario


def lines(state):
    return [i["text"] for i in state["tray"]["menu"]]


def taskbar(dark):
    """The taskbar's look, with Janus's icon on it rather than behind 「^」, as the person sets both in Windows' settings."""
    import ctypes  # Both as only Windows has them.
    import winreg
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") as key:
        winreg.SetValueEx(key, "SystemUsesLightTheme", 0, winreg.REG_DWORD, 0 if dark else 1)
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Control Panel\NotifyIconSettings") as icons:
        for name in (winreg.EnumKey(icons, i) for i in range(winreg.QueryInfoKey(icons)[0])):
            with winreg.OpenKey(icons, name, 0, winreg.KEY_READ | winreg.KEY_WRITE) as icon:
                if winreg.QueryValueEx(icon, "ExecutablePath")[0].lower().endswith("janus.exe"):
                    winreg.SetValueEx(icon, "IsPromoted", 0, winreg.REG_DWORD, 1)
    everyone, setting_changed = 0xFFFF, 0x1A
    ctypes.windll.user32.SendNotifyMessageW(everyone, setting_changed, 0, ctypes.c_wchar_p("ImmersiveColorSet"))
    time.sleep(3)


def takes_icons():
    """Whether this Windows' taskbar takes an icon, asked without Janus: GitHub's Windows on Arm refuses every one."""
    import ctypes
    from ctypes import wintypes as w

    class Icon(ctypes.Structure):
        _fields_ = [("size", w.DWORD), ("window", w.HWND), ("id", w.UINT), ("flags", w.UINT), ("message", w.UINT), ("icon", w.HICON), ("tip", w.WCHAR * 128), ("state", w.DWORD), ("mask", w.DWORD),
                    ("info", w.WCHAR * 256), ("version", w.UINT), ("title", w.WCHAR * 64), ("info_flags", w.DWORD), ("item", ctypes.c_byte * 16), ("balloon", w.HICON)]
    user, shell = ctypes.WinDLL("user32"), ctypes.WinDLL("shell32")
    user.CreateWindowExW.restype = w.HWND
    user.CreateWindowExW.argtypes = [w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD, *[ctypes.c_int] * 4, w.HWND, w.HMENU, w.HINSTANCE, w.LPVOID]
    user.DestroyWindow.argtypes = [w.HWND]
    window = user.CreateWindowExW(0, "Static", "e2e", 0, 0, 0, 10, 10, None, None, None, None)
    tip, add, delete = 0x4, 0, 2
    icon = Icon(size=ctypes.sizeof(Icon), window=window, id=1, flags=tip, tip="e2e")
    try:
        return bool(shell.Shell_NotifyIconW(add, ctypes.byref(icon)))
    finally:
        shell.Shell_NotifyIconW(delete, ctypes.byref(icon))
        user.DestroyWindow(window)


@scenario("tray")
def tray(ctx, c):
    """关掉窗口后留在任务栏：第一次先说明，服务继续；有事等着时发通知、图标说几件；点通知打开那条；正看着的不发；菜单只有收件箱、打开窗口、检查更新和退出，有活在做时退出先问"""
    app = ctx.open()
    st = app.ready()
    service = ctx.holder()
    c(st["owned"] and st["tray"]["shown"] and st["tray"]["hint"] == "Janus" and lines(st) == ["收件箱：没有待处理", "打开 Janus", "检查更新…", "退出 Janus"], f"图标在任务栏里，菜单只有这几项（{lines(st)}）")
    t = ctx.team("asks", lead="claude", members=("m1",), script={"T1": ["permission"]})
    app.until(lambda s: names(s) == ["asks"], "项目出现")

    st = app.do("appearance light", "answer no", "close-window")
    c((st["asked"] or {}).get("title") == "Janus 会在后台继续运行" and st["tray"]["windowShown"], "第一次关窗口先说明还在运行，答「取消」就不关")
    app.do("answer yes", "close-window")
    st = app.until(lambda s: not s["tray"]["windowShown"], "窗口收起")
    c(runs(service) and st["connected"] and not st["inFront"], "窗口收起，应用和服务继续运行")

    run = t.run("把旧的构建清掉")
    run.lead()
    run.orchestrate(subtask("T1", t.member("m1")))
    left_to_person(run, "T1")
    st = app.until(lambda s: s["notices"], "发出通知")
    alerts = ctx.api("GET", "/api/inbox?lang=zh")["alerts"]
    c(st["notices"] == [{"title": a["title"], "text": a["body"]} for a in alerts], f"窗口收起时有事等着就发通知，文字是服务端写的（{st['notices']}）")
    c(st["tray"]["hint"] == "Janus，1 件待处理" and lines(st)[0] == "收件箱：1 件待处理", f"图标和菜单说有几件（{lines(st)[:3]}）")
    taskbar(dark=False)
    app.do("shot-tray tray-light")
    taskbar(dark=True)
    app.do("shot-tray tray-dark")
    c(drawn(app.picture("tray-light")) and drawn(app.picture("tray-dark")), "任务栏上带圆点的图标和它的右键菜单，浅色和深色（tray-light.png、tray-dark.png）")
    app.do(f"notice {alerts[0]['title']}")
    st = app.until(lambda s: s["inFront"] and s["screen"] == f"run:{run.id}", "点通知", show=lambda s: (s["screen"], s["inFront"], s["tray"]))
    c(st["tray"]["windowShown"] and not st["notices"], "点通知，窗口回到最前，打开那个任务，通知收回")
    app.do("front")
    app.do(f"inbox-act {st['pending'][0]['key']}:0")
    run.wait_event("subtask.succeeded", subtask="T1")
    run.finish("清理好了")
    st = app.until(lambda s: s["run"]["status"] == "delivered", "交付", show=lambda s: s["run"]["status"])
    c(not st["notices"], "正看着的任务交付，不发通知")

    app.do("answer no", "close-window")
    st = app.until(lambda s: not s["tray"]["windowShown"], "再关一次")
    c(st["asked"] is None, "说明过就不再问")
    app.do("tray")
    st = app.until(lambda s: s["inFront"], "点图标")
    c(st["tray"]["windowShown"] and st["screen"] == f"run:{run.id}", "点图标，窗口回来，还在原来的页面")
    app.do("close-window")
    app.until(lambda s: not s["tray"]["windowShown"], "又收起")
    st = app.do("tray 检查更新…")
    c(st["settings"] and st["settingsTab"] == "general" and st["tray"]["windowShown"], "菜单里的「检查更新…」打开窗口和通用页，更新在最上面")
    app.do("close-window")
    app.until(lambda s: not s["tray"]["windowShown"], "从设置里收起")
    st = app.do("tray 收件箱：没有待处理")
    c(st["screen"] == "inbox" and not st["settings"] and st["tray"]["windowShown"], "菜单里的「收件箱」打开窗口和收件箱")

    t.fake.remove("lead-go")
    busy = t.run("再清一遍")
    busy.lead()
    st = app.until(lambda s: len(lines(s)) == 5, "有活在做", show=lines)
    c(lines(st) == ["收件箱：没有待处理", "打开 Janus", "1 件事在干活", "检查更新…", "退出 Janus"], f"有活在做时多一行（{lines(st)}）")
    app.do("close-window")
    app.until(lambda s: not s["tray"]["windowShown"], "收起")
    app.do("answer no", "tray 退出 Janus")
    st = app.until(lambda s: s["asked"], "问要不要退出")
    c(st["asked"]["title"] == "退出 Janus？" and st["tray"]["windowShown"] and runs(service), "有活在做时退出先问，窗口回来让人看见；答「取消」就不退")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")
    app.hand("answer yes", "tray 退出 Janus")
    code = wait(lambda: [app.proc.poll()] if app.proc.poll() is not None else None, "应用退出", 30)[0]
    c(code == 0 and wait(lambda: not runs(service), "服务停下", 15), f"答应后退出（{code}），它启动的服务也停下")


@contextlib.contextmanager
def explorer_stopped():
    """The taskbar answers nothing meanwhile, as when Windows has just started and is busy."""
    import ctypes
    listed = subprocess.run(["tasklist", "/FI", "IMAGENAME eq explorer.exe", "/NH", "/FO", "CSV"], capture_output=True, text=True, errors="replace").stdout
    kernel, nt = ctypes.WinDLL("kernel32"), ctypes.WinDLL("ntdll")
    kernel.OpenProcess.restype = ctypes.c_void_p
    suspend_resume = 0x0800
    held = [ctypes.c_void_p(kernel.OpenProcess(suspend_resume, False, int(line.split('","')[1]))) for line in listed.splitlines() if line.startswith('"explorer.exe"')]
    try:
        for one in held:
            nt.NtSuspendProcess(one)
        yield len(held)
    finally:
        for one in held:
            nt.NtResumeProcess(one)
            kernel.CloseHandle(one)


@scenario("tray-busy")
def tray_busy(ctx, c):
    """打开 Janus 时任务栏正忙、没有回应：应用照常能用；忙完后图标算在，关窗口是收起，不是退出；这时退出，服务停下，窗口的位置记住"""
    with explorer_stopped() as held:
        app = ctx.open()
        st = app.ready()
        slowest, end = 0, time.time() + 12  # Long enough for the taskbar to be asked again.
        while time.time() < end:
            began = time.time()
            st = app.do()
            slowest = max(slowest, time.time() - began)
        c(held and not st["tray"]["shown"], "任务栏没有回应时，图标还不算在")
        c(slowest < 1.5, f"这时应用照常回应（最慢 {slowest:.1f} 秒）")
    st = app.until(lambda s: s["tray"]["shown"], "任务栏忙完，图标在", show=lambda s: s["tray"])
    service = ctx.holder()
    app.do("answer yes", "close-window")
    app.until(lambda s: not s["tray"]["windowShown"], "窗口收起")
    c(runs(service) and app.proc.poll() is None, "关窗口是收起，应用和服务继续运行")
    st = app.do("tray")
    c(st["tray"]["windowShown"], "点图标，窗口回来")

    with explorer_stopped():
        began = time.time()
        code = leave(app, "size 900x600")
        c(code == 0 and wait(lambda: not runs(service), "服务停下", 15), f"任务栏没有回应时也能退出（{code}，{time.time() - began:.1f} 秒），服务停下")
    kept, place = host_windows.kept_settings(ctx.home, app.suite)["janus.window"], st["place"]
    c(0 <= kept["width"] - 900 * place["scale"] < 40 * place["scale"], f"窗口的大小也记住了（{kept}）")


def working(ctx, app):
    """A task at work, its one subtask held open: the task, and the stand-in agents' directory."""
    app.ready()
    t = ctx.team("ledger", lead="claude", members=("m1",), script={"T1": ["hold:t1-go"]})
    run = t.run("做一个账本")
    run.lead()
    run.orchestrate(subtask("T1", t.member("m1")))
    app.until(lambda s: run.id in s["working"], "任务在做", show=lambda s: s["working"])
    return run, t.fake


def ended(app, what):
    return wait(lambda: [app.proc.poll()] if app.proc.poll() is not None else None, what, 30)[0]


@scenario("quit-consolidating")
def quit_consolidating(ctx, c):
    """退出时只有项目记忆在整理：Janus 自己开始的、打开后补做的都不问，直接退出；自己点的先问，说的是整理，答应才退出"""
    app = ctx.open()
    app.ready()
    where = "/api/projects/ledger/memories?lang=zh"
    ctx.team("ledger", lead="claude", read_commits=True)

    def consolidating(other_than=()):
        def at_work():
            meta = ctx.api("GET", "/api/meta")
            return [solo for solo in meta["atWork"] if solo not in other_than] and meta
        meta = wait(at_work, "在整理项目记忆", 90)
        running = ctx.api("GET", where)["consolidation"]["running"]
        c(meta["atWork"] == [running], f"在做的只有这次整理（{meta['atWork']}）")
        return running

    def quits_unasked(what):
        service = ctx.holder()
        app.do("answer no")
        app.hand("tray 退出 Janus")
        code = ended(app, f"{what}，应用退出")
        c(code == 0 and wait(lambda: not runs(service), "服务停下", 15), f"{what}：不问，直接退出（{code}），服务停下")

    first = consolidating()
    quits_unasked("Janus 自己开始的整理")
    app = ctx.open()
    app.ready()
    again = consolidating([first])
    quits_unasked("打开后补做的整理")

    app = ctx.open()
    app.ready()
    service = ctx.holder()
    ctx.api("POST", "/api/projects/ledger/memories/consolidate")
    consolidating([first, again])
    app.do("answer no", "tray 退出 Janus")
    st = app.until(lambda s: s["asked"], "问要不要退出")
    c("项目记忆整理还没完成" in st["asked"]["text"] and "任务" not in st["asked"]["text"] and runs(service), f"自己点的整理先问，说的是整理；答「取消」就不退（{st['asked']}）")
    c(not st["unknown"] and not st["problems"], f"没有出错（{st['unknown']}{st['problems']}）")
    code = leave(app)
    c(code == 0 and wait(lambda: not runs(service), "服务停下", 15), f"答应后退出（{code}），服务停下")


@scenario("only-one")
def only_one(ctx, c):
    """再次打开 Janus：不多开一个，已有的窗口从任务栏回来、提到最前；服务还是那一个"""
    app = ctx.open()
    app.ready()
    service = ctx.holder()
    app.do("answer yes", "close-window")
    app.until(lambda s: not s["tray"]["windowShown"], "窗口收起")
    again = subprocess.run([ctx.app_binary], env={**os.environ, "JANUS_HOME": ctx.home, "JANUS_ADDR": ctx.addr}, timeout=30)
    st = app.until(lambda s: s["inFront"], "窗口提到最前", show=lambda s: s["tray"])
    c(again.returncode == 0 and st["tray"]["windowShown"], f"第二个应用自己退出（{again.returncode}），已有的窗口回到最前")
    c(ctx.holder() == service and st["owned"], "服务还是原来那一个")
    leave(app)
    c(wait(lambda: not runs(service), "服务停下", 15), "退出后服务停下")
    app = ctx.open()
    c(app.ready()["owned"], "退出后能重新打开")


@scenario("app-killed")
def app_killed(ctx, c):
    """应用被强行结束：服务和正在做的任务继续；再次打开接着用原来的服务；这次退出把它停掉"""
    app = ctx.open()
    run, fake = working(ctx, app)
    service = ctx.holder()
    app.proc.kill()
    ended(app, "应用被结束")
    c(runs(service) and run.status() == "running", f"应用没了，服务和任务都还在（{run.status()}）")
    fake.touch("t1-go")
    run.wait_event("subtask.succeeded", subtask="T1")
    c(True, "没有应用时，子任务照样做完")
    app = ctx.open()
    st = app.ready()
    st = app.until(lambda s: run.id in s["working"], "任务还在列表里", show=lambda s: s["working"])
    c(ctx.holder() == service and st["owned"], "再次打开，用的是原来的服务，而且算自己启动的")
    code = leave(app)
    c(code == 0 and wait(lambda: not runs(service), "服务停下", 15), f"这次退出（{code}）把它停掉了，没有一直留在后台")


@scenario("session-end")
def session_end(ctx, c):
    """注销或关机：任务正在做也不拦、不问，服务停下；下次打开任务接着做，做完能交付"""
    app = ctx.open()
    run, fake = working(ctx, app)
    service = ctx.holder()
    app.do("answer no")
    app.hand("end-session")
    code = ended(app, "应用退出")
    c(code == 0 and wait(lambda: not runs(service), "服务停下", 15), f"Windows 结束会话时应用直接退出（{code}），服务停下")
    app = ctx.open()
    app.ready()
    app.until(lambda s: run.id in s["working"], "任务自动接着做", show=lambda s: s["working"])
    fake.touch("t1-go")
    run.wait_event("subtask.succeeded", subtask="T1", timeout=120)
    run.finish("账本做好了")
    c(ctx.api("GET", f"/api/runs/{run.id}/view?lang=zh")["run"]["status"] == "delivered", "接着做完，交付了，什么都没丢")
    st = app.do()
    c(not st["unknown"] and not st["problems"], f"没有出错（{st['unknown']}{st['problems']}）")
    leave(app)
