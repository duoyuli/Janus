"""What the app gets from others and must not end by: words that are no good Markdown, a clipboard another program holds."""

import contextlib
import ctypes
import time

from app import drawn
from lib import wait
from scenarios import scenario


def lead(s):
    return ((s.get("run") or {}).get("conversations") or {}).get("member:lead") or {}


@contextlib.contextmanager
def held_clipboard():
    """The clipboard in the hands of another program, as a clipboard manager or a remote desktop has it for a moment."""
    user = ctypes.WinDLL("user32")
    wait(lambda: user.OpenClipboard(None), "拿到剪贴板", 10)
    try:
        yield
    finally:
        user.CloseClipboard()


@scenario("malformed", beside=True)
def malformed(ctx, c):
    """Agent 写的 Markdown 不合规矩：格子多出来的表格照样是表格，嵌套太深的显示原文，后面的消息照常出现，应用不退出"""
    ctx.serve()
    ctx.hire()
    chat = ctx.open_chat(ctx.employee)
    app = ctx.open()
    app.ready()
    app.do(f"open solo:{chat.id}")
    table, deep = "| 命令 | 说明 |\n|---|---|\n| ps | grep x | 管道 |", "> " * 200 + "深"

    def said(text, *shown):
        """Send `text`; the state once its reply shows, with all of `shown`. Asked while it is the newest reply: the conversation shows that one whole, and an earlier long one only by its opening."""
        chat.act("message", text=text, member="lead")
        first = text.split("\n", 1)[0]
        return app.until(lambda s: {f"回复：{first}", *shown} <= set(s["texts"]), f"「{first}」有了回复，内容都在", timeout=20, show=lambda s: s["texts"][-8:])
    said(f"看这个\n\n{table}", "命令", "说明", "管道")
    said(f"再看这个\n\n{deep}\n\n还有**后面**", deep, "还有后面")
    app.do("shot malformed-deep")
    c(drawn(app.picture("malformed-deep")), "嵌套太深的一段显示原文，同一条里后面的照常排版（malformed-deep.png）")
    said("平常的一句")
    st = app.do("shot malformed")
    c({"命令", "说明", "管道"} <= set(st["texts"]), "多出一格的表格画出来了，多的那格也在")
    c(not st["problems"] and drawn(app.picture("malformed")), f"没有出错（malformed.png，{st['problems']}）")


@scenario("busy-clipboard")
def busy_clipboard(ctx, c):
    """剪贴板被别的程序占着：短暂占用时等一等照样粘贴，一直占着就说明，草稿和图片还在，应用不退出；复制不成时不说「已复制」"""
    ctx.serve()
    ctx.hire()
    chat = ctx.open_chat(ctx.employee)
    app = ctx.open()
    app.ready()
    app.do(f"open solo:{chat.id}", "shot to-paste")
    app.do("draft member:lead 看图", f"paste {app.picture('to-paste')}")
    app.until(lambda s: len(lead(s)["images"]) == 1, "贴了一张")

    def unread(s):
        return [t for t in s["toasts"] if t.startswith("没读到内容")]
    app.do("focus member:lead")
    with held_clipboard():
        app.hand("key ctrl-v")
        time.sleep(0.4)
    st = app.until(lambda s: len(lead(s)["images"]) == 2 or unread(s), "占用 0.4 秒以后贴上了")
    c(len(lead(st)["images"]) == 2 and lead(st)["draft"] == "看图" and not unread(st), f"占用 0.4 秒：{len(lead(st)['images'])} 张图，草稿还在，说明 {unread(st)}")
    app.do("focus member:lead")
    with held_clipboard():  # Until the app has given up, however late it got to the key.
        app.hand("key ctrl-v")
        app.until(unread, "一直占着就说明没读到", timeout=20)
    time.sleep(1)  # Nothing comes in late either, now that it could be read.
    st = app.do()
    c(len(lead(st)["images"]) == 2 and lead(st)["draft"] == "看图", f"一直占着：{len(lead(st)['images'])} 张图，草稿还在，说明 {unread(st)}")
    st = app.do("key ctrl-v")
    st = app.until(lambda s: len(lead(s)["images"]) == 3, "放开以后再贴就有")

    app.do("clipboard busy", "open feedback")
    app.do("fill 反馈问题 " + "长" * 3000)
    app.do("click 去 GitHub 提交")
    st = app.until(lambda s: any(t.startswith("没复制上") for t in s["toasts"]), "说明没复制上", timeout=10)
    c(not st["opened"] and len(st["feedback"]) == 3000 and "反馈问题" in [f["name"] for f in st["fields"]], "放不进剪贴板时不打开网页，写的还在，输入框没收起")
    app.do("clipboard free", "click 去 GitHub 提交")
    st = app.until(lambda s: s["opened"], "再试就打开了")
    c("长" * 50 in st["copied"] and st["feedback"] == "" and not st["unknown"], f"正文在剪贴板里（{st['unknown']}）")
