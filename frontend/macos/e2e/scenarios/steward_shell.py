"""The steward's shell (docs/domains/20261202-steward.md#shell): its conversation runs a command as the
person, logged under the reply without its output; Settings › 管家 turns it off. With the stand-in
sidecar (backend/testdata/fake_pi.py), on a server of its own."""

import json
import os

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.steward import ask, call, same_view, stand_in_sidecar

PROBE = "janus-shell-probe"


@scenario("steward_shell", own=True, budget=45)
def steward_shell(ctx, c):
    """管家的 Shell：「设置 › 管家」的 Shell 一栏默认打开，写明以你的账号运行、一调用就执行、不能撤销；对话里管家运行两条命令（一条是多行脚本），回答带着退出码和输出，下面合成一行「Shell · 运行了 2 条命令」，鼠标停上去列出每条怎么结束，不能撤销；操作记录里一条命令一行，只有命令的第一行、不带输出，鼠标停上去是整段命令；在设置里关掉后，下一轮不再给 shell，管家照样调用时被拒绝，命令没有运行；应用显示的每一块都和服务端的视图一致"""
    with ctx.private("steward-shell") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    tools_given = lambda: [t["name"] for t in json.load(open(os.path.join(ctx.home, "tmp", "steward", "start.json")))["tools"]]
    marker = os.path.join(ctx.path("steward-shell"), "ran.txt")

    ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-shell-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})

    # Settings › 管家: on by default, saying what it lets the steward do.
    shell = server()["setup"]["shell"]
    c(shell["on"] and "你的账号" in shell["note"] and "一调用就执行" in shell["note"] and "不能撤销" in shell["note"],
      f"「设置 › 管家」的 Shell 一栏默认打开，写明以你的账号运行、一调用就执行、不能撤销（{shell['label']}）")
    same_view(ctx, "应用的 Shell 一栏和服务端一致", lambda a: a["setup"]["shell"])
    app.do("open settings:steward-shell", "shot steward-shell-settings")
    c(drawn(app.picture("steward-shell-settings")), "应用：设置 › 管家的 Shell 一栏画出来了（steward-shell-settings.png）")

    # The conversation runs two commands, one of them a script; the reply has their output, the
    # activity only the commands, each on one line, and the reply one chip for both.
    command = f"echo {PROBE}; echo 去了标准错误 >&2"
    script = "cat <<'EOF'\n脚本的第二行\nEOF"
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
    c(len(ran) == 2 and ran[1].startswith(f"运行了 {command}（") and ran[0].startswith("运行了 cat <<'EOF' …（")
      and all("\n" not in l and "脚本的第二行" not in l for l in ran),
      f"操作记录里一条命令一行，只有命令的第一行、没有输出：{ran}")
    detail = reply["kept"][0]["detail"].split("\n")
    c(detail == ran[::-1], f"鼠标停在那一行上，列出这两条命令各自怎么结束：{detail}")
    whole = [r["detail"] for d in view["activity"] for r in d["rows"] if r["line"] == ran[0]]
    c(whole == [script], f"操作记录里那条脚本，鼠标停上去是整段命令：{whole}")
    st = same_view(ctx, "应用的对话和操作记录和服务端一致", lambda a: (a["messages"], a["activity"]))
    c(st["steward"]["messages"][-1]["kept"][0]["label"] == "Shell", "应用的回答下面也是这一行")
    app.do("open steward", "steward-page conversation", "shot steward-shell-reply")
    c(drawn(app.picture("steward-shell-reply")), "应用：带着 Shell 那一行的回答画出来了（steward-shell-reply.png）")

    # Off in Settings › 管家: the next turn has no shell, and a call is refused without running.
    app.do("steward-shell off")
    wait(lambda: not server()["setup"]["shell"]["on"], "设置里关掉了 Shell", 30)
    same_view(ctx, "应用里 Shell 一栏关掉了", lambda a: a["setup"]["shell"])
    ask(ctx, call("shell", {"command": f"touch '{marker}'"}))
    reply = server()["messages"][-1]
    c("shell" not in tools_given(), f"关掉后不再给 shell（{tools_given()}）")
    c("关掉了 shell" in reply["text"] and reply["kept"] == [] and not os.path.exists(marker),
      f"关掉后管家照样调用时被拒绝，命令没有运行，没有记下什么：{reply['text']}")
