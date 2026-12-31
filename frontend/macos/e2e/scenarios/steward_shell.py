"""The steward's shell: its conversation runs a command as the
person, logged under the reply without its output; the person reads that it may before they consent. With the stand-in
sidecar (backend/testdata/fake_pi.py), on a server of its own."""

import json
import os
import threading

import system
from lib import ApiError, wait
from scenarios import scenario
from scenarios.steward import ask, call, same_view, shot
from stand_in_steward import stand_in_sidecar

PROBE = "janus-shell-probe"


@scenario("steward_shell", own=True, budget=45)
def steward_shell(ctx, c):
    """管家的 Shell：没有开关；同意之前，管家页的同意步骤和「设置 › 管家」的「读取并发给模型」都写明它能以你的账号运行命令、调用资源库的工具，直接执行、不先问、不能撤销；同意后对话里管家运行两条命令（一条是多行脚本），回答带着退出码和输出，下面合成一行「Shell · 运行了 2 条命令」，鼠标停上去列出每条怎么结束，不能撤销；操作记录里一条命令一行，只有命令的第一行、不带输出，鼠标停上去是整段命令；保存设置时带着去掉的开关被拒绝；命令还在跑时撤回同意，命令马上停掉；应用显示的每一块都和服务端的视图一致"""
    with ctx.private("steward-shell") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    tools_given = lambda: [t["name"] for t in json.load(open(os.path.join(ctx.home, "tmp", "steward", "start.json")))["tools"]]

    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-shell-0123456789"})

    # Before the consent, where it is given: what the steward may do without asking.
    acts = server()["setup"]["actsNote"]
    c("你的账号" in acts and "运行命令" in acts and "资源库" in acts and "不先问你" in acts and "不能撤销" in acts,
      f"同意之前写明管家能运行命令、调用资源库的工具，直接执行、不能撤销（{acts}）")
    same_view(ctx, "应用的这段说明和服务端一致", lambda a: a["setup"]["actsNote"])
    shot(ctx, c, "steward-shell-consent", "应用：管家页的同意步骤画出来了（steward-shell-consent.png）", "open steward")
    shot(ctx, c, "steward-shell-settings", "应用：设置 › 管家的「读取并发给模型」画出来了（steward-shell-settings.png）", "open settings:privacy")
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    for gone in ("shell", "library", "otherRuns"):
        code, _ = ctx.api_error("PUT", "/api/steward/settings", {gone: False})
        c(code in (400, 422), f"保存管家的设置时带 {gone} 被拒绝（{code}）")

    # The conversation runs two commands, one of them a script; the reply has their output, the
    # activity only the commands, each on one line, and the reply one chip for both.
    command = f"echo {PROBE}; {system.say_error('去了标准错误')}"
    script = system.LONG_COMMAND
    ask(ctx, call("shell", {"command": command}), call("shell", {"command": script}))
    c("shell" in tools_given(), "回答时管家拿到了 shell")
    view = server()
    reply = view["messages"][-1]
    c(reply["kind"] == "reply" and "退出码 0" in reply["text"] and PROBE in reply["text"] and "去了标准错误" in reply["text"],
      "管家运行了命令，回答带着退出码、标准输出和标准错误")
    kept = [(k["label"], k["text"], k["canUndo"]) for k in reply["kept"]]
    c(len(kept) == 1 and kept[0][0] == "Shell" and kept[0][1].startswith("运行了 2 条命令（") and not kept[0][2],
      f"两条命令在回答下面合成一行，不能撤销：{kept}")
    lines = [r["line"] for d in view["activity"] for r in d["rows"]]
    ran = [l for l in lines if l.startswith("运行了")]
    c(len(ran) == 2 and ran[1].startswith(f"运行了 {command}（") and ran[0].startswith(f"运行了 {script.splitlines()[0]} …（")
      and all("\n" not in l and "脚本的第二行" not in l for l in ran),
      f"操作记录里一条命令一行，只有命令的第一行、没有输出：{ran}")
    detail = reply["kept"][0]["detail"].split("\n")
    c(detail == ran[::-1], f"鼠标停在那一行上，列出这两条命令各自怎么结束：{detail}")
    whole = [r["detail"] for d in view["activity"] for r in d["rows"] if r["line"] == ran[0]]
    c(whole == [script], f"操作记录里那条脚本，鼠标停上去是整段命令：{whole}")
    st = same_view(ctx, "应用的对话和操作记录和服务端一致", lambda a: (a["messages"], a["activity"]))
    c(st["steward"]["messages"][-1]["kept"][0]["label"] == "Shell", "应用的回答下面也是这一行")
    shot(ctx, c, "steward-shell-reply", "应用：带着 Shell 那一行的回答画出来了（steward-shell-reply.png）", "open steward", "steward-tab")

    # Withdrawing the consent is the one way to stop it: what runs ends then, not at its own time.
    note = os.path.join(ctx.path("shell"), "pid")

    def asked():
        try:
            ask(ctx, call("shell", {"command": system.go_on(note), "timeout_secs": 600}))
        except (ApiError, OSError):
            pass  # The run it stops answers nobody.
    asking = threading.Thread(target=asked, daemon=True)
    asking.start()
    pid = wait(lambda: os.path.exists(note) and int(open(note).read() or 0), "管家的命令跑起来了")
    c(system.alive(pid), "一条要跑十分钟的命令正在运行")
    ctx.api("POST", "/api/steward/consent", {"agree": False})
    wait(lambda: not system.alive(pid), "撤回同意后，正在运行的命令停掉了", timeout=20)
    c(True, "撤回同意后，正在运行的命令停掉了")
    asking.join(timeout=20)
    c(not asking.is_alive(), "那句话的请求也结束了")
