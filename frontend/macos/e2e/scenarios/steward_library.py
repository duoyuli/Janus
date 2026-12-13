"""The steward uses the library (docs/domains/20261202-steward.md#library): its conversation finds and
reads a skill and calls a tool of a library MCP server, each call logged under the reply; Settings ›
管家 turns it off. With the stand-in sidecar (backend/testdata/fake_pi.py) and MCP server
(backend/testdata/fake_mcp.py), on a server of its own."""

import json
import os

from app import drawn
from lib import ROOT, wait
from scenarios import scenario
from scenarios.steward import ask, call, same_view, stand_in_sidecar

FAKE_MCP = os.path.join(ROOT, "backend", "testdata", "fake_mcp.py")
LIBRARY_TOOLS = ["find_tools", "call_tool", "run_code", "find_skills", "read_skill"]


@scenario("steward_library", own=True, budget=45)
def steward_library(ctx, c):
    """管家用资源库：「设置 › 管家」的资源库一栏默认打开，写明工具一调用就执行、不能撤销；对话里管家按词找到 Skill、读它的 SKILL.md，找到资源库 MCP 服务器的工具并调用，回答带着工具的结果，下面列出「资源库 · 用了 probe · echo」，不能撤销，操作记录里也有这一行；在设置里关掉后，下一轮不再给这些工具，管家照样调用时被拒绝，服务器没有再启动；应用显示的每一块都和服务端的视图一致"""
    with ctx.private("steward-library") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    starts = os.path.join(ctx.path("steward-library"), "starts.log")
    count = lambda: sum(1 for l in open(starts).read().splitlines() if l.strip() == "start") if os.path.exists(starts) else 0
    tools_given = lambda: [t["name"] for t in json.load(open(os.path.join(ctx.home, "tmp", "steward", "start.json")))["tools"]]

    ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-library-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    config = {"mcpServers": {"probe": {"command": ctx.python, "args": ["-B", FAKE_MCP], "env": {"FAKE_MCP_LOG": starts}}}}
    ctx.api("POST", "/api/library/mcp/import", {"text": json.dumps(config)})
    ctx.api("POST", "/api/library/skills", {"name": "release-notes", "description": "写发布说明时使用",
                                              "content": "按模板写：先列新功能，再列修复。"})
    # The library readies a new server once on its own (`warm_mcp`): the steward's starts are counted after it.
    wait(lambda: any(i["name"] == "probe" and (i.get("warm") or {}).get("state") == "ready" for i in ctx.api("GET", "/api/library")["resources"]),
         "资源库准备好了 probe", 60)
    warmed = count()

    # Settings › 管家: on by default, saying what it lets the steward do.
    library = server()["setup"]["library"]
    c(library["on"] and "一调用就执行" in library["note"] and "不能撤销" in library["note"],
      f"「设置 › 管家」的资源库一栏默认打开，写明工具一调用就执行、不能撤销（{library['label']}）")
    same_view(ctx, "应用的资源库一栏和服务端一致", lambda a: a["setup"]["library"])
    app.do("open settings:steward-library", "shot steward-library-settings")
    c(drawn(app.picture("steward-library-settings")), "应用：设置 › 管家的资源库一栏画出来了（steward-library-settings.png）")

    # The conversation finds a skill and reads it, then finds a tool and runs it.
    ask(ctx,
        call("find_skills", {"words": "发布"}),
        call("read_skill", {"name": "release-notes"}),
        call("find_tools", {"query": "echo"}),
        call("call_tool", {"name": "probe__echo", "arguments": {"text": "替你记下了"}}))
    given = tools_given()
    c(all(n in given for n in LIBRARY_TOOLS), f"回答时管家拿到了资源库的工具（{[n for n in given if n in LIBRARY_TOOLS]}）")
    view = server()
    reply = view["messages"][-1]
    c(reply["kind"] == "reply" and "release-notes" in reply["text"] and "先列新功能" in reply["text"]
      and "probe__echo" in reply["text"] and "替你记下了" in reply["text"],
      "管家找到并读了 Skill，找到并调用了 probe 的 echo，回答带着结果")
    kept = [(k["label"], k["text"], k["canUndo"]) for k in reply["kept"]]
    c(kept == [("资源库", "用了 probe · echo", False)], f"回答下面列出用了哪个工具，不能撤销：{kept}")
    lines = [r["line"] for d in view["activity"] for r in d["rows"]]
    c("用了 probe · echo" in lines, "操作记录里有这一行")
    c(count() == warmed + 1, f"管家用时才启动自己的服务器，一次（准备 {warmed} 次之后 {count()}）")
    st = same_view(ctx, "应用的对话和操作记录和服务端一致", lambda a: (a["messages"], a["activity"]))
    c(st["steward"]["messages"][-1]["kept"][0]["text"] == "用了 probe · echo", "应用的回答下面也是这一行")
    app.do("open steward", "steward-page conversation", "shot steward-library-reply")
    c(drawn(app.picture("steward-library-reply")), "应用：带着资源库那一行的回答画出来了（steward-library-reply.png）")

    # Off in Settings › 管家: the next turn has none of the tools, and a call is refused.
    app.do("steward-library off")
    wait(lambda: not server()["setup"]["library"]["on"], "设置里关掉了资源库", 30)
    same_view(ctx, "应用里资源库一栏关掉了", lambda a: a["setup"]["library"])
    ask(ctx, call("call_tool", {"name": "probe__echo", "arguments": {"text": "关掉以后"}}))
    given = tools_given()
    reply = server()["messages"][-1]
    c(not any(n in given for n in LIBRARY_TOOLS), f"关掉后不再给资源库的工具（{given}）")
    c("关掉了资源库" in reply["text"] and "关掉以后" not in reply["text"] and reply["kept"] == [],
      f"关掉后管家照样调用时被拒绝，没有记下什么：{reply['text']}")
    c(count() == warmed + 1, f"关掉后服务器没有再启动（{count()}）")
