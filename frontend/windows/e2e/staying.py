"""Janus by the clock of the taskbar: the window put away, the notifications, and the ways the app ends."""

import time

from app import drawn
from lib import subtask, wait
from scenarios import leave, names, runs, scenario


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


@scenario("tray")
def tray(ctx, c):
    """关掉窗口后留在任务栏：第一次先说明，服务继续；有事等着时发通知、图标说几件；点通知打开那条；正看着的不发；菜单能开设置、能退出，有活在做先问"""
    app = ctx.open()
    st = app.ready()
    service = ctx.holder()
    c(st["owned"] and st["tray"]["shown"] and st["tray"]["hint"] == "Janus" and "收件箱：没有待处理" in lines(st), f"图标在任务栏里，菜单和 Mac 的一样（{lines(st)}）")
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
    run.wait_event("approval.requested", subtask="T1")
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
    st = app.do("tray 设置…")
    c(st["settings"] and st["tray"]["windowShown"], "菜单里的「设置…」打开窗口和设置")
    st = app.do("tray 新建")
    c(st["screen"] == "start" and not st["settings"], "菜单里的「新建」打开新建页")

    t.fake.remove("lead-go")
    busy = t.run("再清一遍")
    busy.lead()
    app.do("close-window")
    app.until(lambda s: not s["tray"]["windowShown"], "收起")
    app.do("answer no", "tray 退出 Janus")
    st = app.until(lambda s: s["asked"], "问要不要退出")
    c(st["asked"]["title"] == "退出 Janus？" and st["tray"]["windowShown"] and runs(service), "有活在做时退出先问，窗口回来让人看见；答「取消」就不退")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")
    app.hand("answer yes", "tray 退出 Janus")
    code = wait(lambda: [app.proc.poll()] if app.proc.poll() is not None else None, "应用退出", 30)[0]
    c(code == 0 and wait(lambda: not runs(service), "服务停下", 15), f"答应后退出（{code}），它启动的服务也停下")
