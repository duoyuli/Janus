"""Codex Agents operate this computer. The program is a
stand-in put in the Agent's folder, never started; that OpenAI's own is downloaded and checked is
tried by hand, for a test here takes nothing from the network."""

import json
import os

import system
from app import drawn
from lib import wait
from scenarios import scenario


def write(path):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w"):
        pass


@scenario("computer-use", own=True)
def computer_use(ctx, c):
    """操作电脑：Codex 的 Agent 默认就有，别的 Agent 没有这一行；没能下载时写明原因、可以重试，会话照常；准备好后自己变过来，之后的会话带上它；缺 macOS 权限时写明去哪里打开"""
    with ctx.private("computer-use") as ctx:
        t = ctx.team("computer-use", lead="codex", members=("m1",))
        codex = t.lead_agent["id"]

        def line(agent=codex):
            return next(a for a in ctx.api("GET", "/api/setup")["agents"] if a["id"] == agent).get("computerUse")

        ctx.api("POST", "/api/computer-use/prepare")
        got = wait(lambda: line() if line()["state"] == "failed" else None, "没能下载，服务写明没准备好", 30)
        c(got["retry"] and got["problem"]["title"] and got["note"].startswith("会话照常进行"),
          f"没准备好时有原因、可以重试，写明会话照常（{got['text']}）")
        c(line(t.member_agent["id"]) is None, "Claude Code 的 Agent 没有这一行")

        def given(chat_text):
            """Whether the session of a new chat with the lead was given the program."""
            before = len(t.fake.calls().splitlines())
            chat = ctx.open_chat(t.preset["lead"]["employee"], what="会话打开")
            chat.act("message", member="lead", text=chat_text)
            wait(lambda: any("回复：" + chat_text in e["text"] for e in chat.has("member.message")), "对话照常回复", 30)
            opened = [x for x in t.fake.calls().splitlines()[before:] if x.startswith("mcp ")]
            return any(s["name"] == "computer-use" for s in json.loads(opened[0][4:]))

        c(given("你好") is False, "还没准备好时，会话照常进行，只是没有操作电脑")

        def shown(what, ok, *does):
            """The app's line, whose Agent's details are open: it was not checked yet."""
            return ctx.app.until(lambda s: any(x["id"] == codex and ok(x) for x in s.get("computerUse", [])), what, *does, timeout=20)

        if ctx.app:
            st = shown("应用：Agent 的详情写着没准备好", lambda x: x["text"] == "没准备好" and x["retry"],
                       "reload", "open settings:agents")
            ctx.app.do("shot computer-use-failed")
            c([x["id"] for x in st["computerUse"]] == [codex], "应用：只有 Codex 的 Agent 有这一行")

        # The program arrives: a stand-in for it, and for the codex it needs, which the stand-in
        # runtime lacks.
        write(os.path.join(ctx.home, "data", "agents", codex, "config", "computer-use", system.COMPUTER_USE))
        write(os.path.join(ctx.home, "cache", "runtimes", "codex", "current", system.CODEX_BIN, system.program("codex")))
        if ctx.api("GET", "/api/meta")["system"]["os"] == "windows":
            # There Janus starts one version alone, known to the byte, and a stand-in is none. How it goes with the
            # program is in the orchestrator's own tests (backend/src/tests/flow/computer_use.rs).
            c(line()["state"] == "failed" and given("看看计算器") is False, "不是 Janus 核对过的那个程序：不算准备好，会话也拿不到")
            return
        if ctx.app:
            shown("应用：点「重试」，准备好后这一行自己变过来（没有 reload）", lambda x: x["text"] == "能看和操作这台 Mac 上的应用",
                  "click 重试")
            ctx.app.do("shot computer-use-ready")
            c(drawn(ctx.app.picture("computer-use-ready")), "应用：「操作电脑」一行画出来了（computer-use-ready.png）")
        c(line()["state"] == "ready" and "完全访问" in line()["note"], "准备好后写明「完全访问」下不会逐个问")
        c(given("[computer:denied] 看看计算器"), "准备好之后开的会话带上它")
        c(line()["state"] == "notPermitted" and "屏幕录制" in line()["note"], "缺 macOS 权限时写明到系统设置打开哪两项")
        if ctx.app:
            shown("应用：缺 macOS 权限自己显示出来", lambda x: x["text"] == "缺 macOS 权限")
            ctx.app.do("shot computer-use-permission")
