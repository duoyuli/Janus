"""For who sees little, or uses no mouse: a contrast theme, everything twice as large, and the keyboard alone. The system's own
settings are changed for it, and put back as they were."""

import contextlib
import ctypes
import os
import time
import winreg

from app import drawn
from lib import git_repo
from scenarios import names, scenario
from talking import lead, replies

ACCESSIBILITY = r"Software\Microsoft\Accessibility"
SPI_GETHIGHCONTRAST, SPI_SETHIGHCONTRAST, TOLD, HCF_HIGHCONTRASTON = 0x42, 0x43, 0x2, 0x1


class HighContrast(ctypes.Structure):
    _fields_ = [("size", ctypes.c_uint), ("flags", ctypes.c_uint), ("scheme", ctypes.c_wchar_p)]


def contrast(what, of):
    if not ctypes.windll.user32.SystemParametersInfoW(what, of.size, ctypes.byref(of), TOLD if what == SPI_SETHIGHCONTRAST else 0):
        raise ctypes.WinError()


@contextlib.contextmanager
def contrast_theme(scheme):
    """Windows in the contrast theme `scheme`."""
    was = HighContrast(ctypes.sizeof(HighContrast))
    contrast(SPI_GETHIGHCONTRAST, was)
    contrast(SPI_SETHIGHCONTRAST, HighContrast(was.size, was.flags | HCF_HIGHCONTRASTON, scheme))
    try:
        yield
    finally:
        contrast(SPI_SETHIGHCONTRAST, was)


@contextlib.contextmanager
def text_size(percent):
    """Windows' text size (设置 › 辅助功能 › 文本大小), which an app reads as it starts."""
    with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, ACCESSIBILITY, access=winreg.KEY_READ | winreg.KEY_WRITE) as key:
        try:
            was = winreg.QueryValueEx(key, "TextScaleFactor")[0]
        except FileNotFoundError:
            was = None
        winreg.SetValueEx(key, "TextScaleFactor", 0, winreg.REG_DWORD, percent)
        try:
            yield
        finally:
            if was is None:
                winreg.DeleteValue(key, "TextScaleFactor")
            else:
                winreg.SetValueEx(key, "TextScaleFactor", 0, winreg.REG_DWORD, was)


def main_path(ctx):
    """The pages of the main path, each with how it is opened."""
    ctx.hire()
    ctx.checked()
    project = ctx.project("ledger", "账本")
    chat = ctx.open_chat(ctx.employee)
    chat.act("message", text="表格\n\n| 项目 | 金额 |\n|---|---|\n| 午饭 | `32` |\n\n```python\nprint('午饭')\n```", member="lead")
    return {"start": f"open start:{project['id']}", "chat": f"open solo:{chat.id}", "project": f"open project:{project['id']}", "inbox": "open inbox",
            "agents": "open settings:agents", "employees": "open settings:employees", "general": "open settings:general"}


@scenario("contrast")
def in_contrast(ctx, c):
    """对比度主题：应用开着时打开和关上，颜色当场跟着变；主路径上每一页都画出来，选中的行看得出来；来回开关很多次，应用不退出"""
    ctx.serve()
    pages = main_path(ctx)
    app = ctx.open()
    app.ready()
    usual = app.do("appearance system")["colors"]
    with contrast_theme("High Contrast Black"):
        st = app.until(lambda s: s["colors"] != usual, "打开对比度主题，颜色跟着变", show=lambda s: s["colors"])
        on = st["colors"]
        c(on["ink"] != on["ground"] and len({on["ground"], on["picked"], on["accent"]}) == 3, f"字、底色、选中的行和主按钮各不相同（{on}）")
        for name, opens in pages.items():
            app.do(opens, f"shot contrast-{name}")
            c(drawn(app.picture(f"contrast-{name}")), f"{name}（contrast-{name}.png）")
        app.do("key ctrl-shift-n", "shot contrast-sheet", "key escape")
        c(drawn(app.picture("contrast-sheet")), "弹窗（contrast-sheet.png）")
    st = app.until(lambda s: s["colors"] == usual, "关上以后颜色回来", show=lambda s: s["colors"])

    # Windows telling the app of other colors has ended it, one time in five.
    for _ in range(15):
        with contrast_theme("High Contrast Black"):
            time.sleep(0.4)
        time.sleep(0.4)
    st = app.until(lambda s: s["colors"] == usual, "开关 15 次后颜色还是对的", show=lambda s: s["colors"])
    c(not st["unknown"], "没有不认的命令，执行中没有出错")


@scenario("enlarged", beside=True)
def enlarged(ctx, c):
    """放大到 200%：1080p 的屏幕放大一倍后只剩 960×540，主路径上的每一页没有被切掉的字和按钮；把 Windows 的文本大小调到 200%，字真的变大，也没有被切掉的"""
    ctx.serve()
    pages = main_path(ctx)

    def look(app, size, name):
        app.do(f"size {size}")
        for page, opens in pages.items():
            st = app.do(opens, f"shot {name}-{page}")
            c(not st["beyond"] and drawn(app.picture(f"{name}-{page}")), f"{page} 没有被切掉的字和按钮（{name}-{page}.png）" + (f"（切掉了 {st['beyond'][:8]}）" if st["beyond"] else ""))
    app = ctx.open()
    app.ready()
    look(app, "960x540", "zoomed")
    usual = app.do("open settings:general")["lineHeight"]
    app.quit()
    with text_size(200):
        app = ctx.open()
        app.ready()
        look(app, "1280x800", "text")
        large = app.do("open settings:general")["lineHeight"]
    c(large > usual * 1.5, f"字真的变大了（一行从 {usual:.0f} 到 {large:.0f}）")


@scenario("keyboard")
def keyboard(ctx, c):
    """只用键盘走完主路径：新建项目、选人、写下要做的事、开始、接着说、答一次审批、看设置，再回来；每一步键盘都在看得见的控件上"""
    ctx.serve()
    ctx.hire()
    ctx.checked()
    app = ctx.open()
    app.ready()
    folder = git_repo(os.path.join(ctx.path("chats"), "账本"))
    app.do(f"pick-folder {folder}")

    def reach(name, key="tab"):
        """Tab until the control `name` has the keyboard."""
        seen = []
        for _ in range(60):
            on = app.do()["focused"]
            if on and on.startswith(name):
                c(True, f"Tab 走到「{name}」（{len(seen)} 下）")
                return on
            seen.append(on)
            app.do(f"key {key}")
        c(False, f"Tab 走到「{name}」（经过 {seen}）")
        raise AssertionError(name)

    app.do("key ctrl-shift-n")
    app.until(lambda s: s["sheet"] == "new-project", "Ctrl+Shift+N 打开新建项目")
    reach("选择…")
    app.do("key enter")
    app.until(lambda s: "创建" in s["clickable"], "选了文件夹")
    # The one Agent there is stands in the field already.
    reach("默认交给谁")
    app.do("key enter")
    app.until(lambda s: s["focused"] == "Claude Code", "选 Agent 时键盘在第一个上", show=lambda s: s["focused"])
    app.do("key enter")
    app.until(lambda s: s["sheet"] == "new-project" and "Claude Code" in s["texts"] and s["focused"] == "默认交给谁", "选了 Claude Code，键盘回到这一项", show=lambda s: s["focused"])
    reach("创建")
    app.do("key enter")
    st = app.until(lambda s: names(s) == ["账本"] and s["sheet"] is None, "项目建好了")
    app.until(lambda s: s["screen"].startswith("start:"), "接着就在它里面开始")

    reach("谁来做：")
    app.do("key enter")
    app.until(lambda s: s["focused"] == "找人", "选人时键盘在「找人」里", show=lambda s: s["focused"])
    app.do("letters 小周", "key down", "key enter")
    app.until(lambda s: s["start"]["who"] == {"employee": ctx.employee}, "交给小周")
    for _ in range(40):
        if app.do()["typing"]:
            break
        app.do("key tab")
    app.do("letters 记一笔午饭")
    app.until(lambda s: s["start"]["text"] == "记一笔午饭", "写下要做的事")
    reach("开始")
    app.do("key enter")
    st = app.until(lambda s: replies(s) == ["回复：记一笔午饭"], "对话打开了，看到回复")
    c(st["typing"], f"打开对话后键盘就在输入框里（{st['focused']}）")
    c("小周" in st["whole"] and "lead" not in st["whole"], "第一次打开，读屏就把对话区域读成对方的名字")
    app.do("letters [ask-diff] 写个长文件", "key enter")
    app.until(lambda s: lead(s).get("requests"), "等你审批")
    c(app.do()["typing"], "审批出现时键盘还在输入框里")
    app.do("key ctrl-enter")
    app.until(lambda s: not lead(s)["requests"], "空着时 Ctrl+Enter 批准")

    reach("设置", "shift-tab")
    app.do("key enter")
    app.until(lambda s: s["settings"], "Enter 打开设置")
    reach("用量")
    app.do("key enter")
    app.until(lambda s: s["settingsTab"] == "usage", "换到「用量」")
    app.do("key alt-left")
    st = app.until(lambda s: not s["settings"] and s["screen"].startswith("solo:"), "Alt+← 回到对话")
    c(not st["unknown"], "没有不认的命令，执行中没有出错")
