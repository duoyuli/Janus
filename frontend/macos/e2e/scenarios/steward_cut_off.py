"""Janus killed while the steward answers what was asked in the app: what is asked again at the next start, what is
not, and what the app shows of both. With the stand-in sidecar (backend/testdata/fake_pi.py), on a server of its own."""

import json
import os

from lib import wait
from scenarios import scenario
from scenarios.steward import ask, call, same_view, shot
from stand_in_steward import stand_in_sidecar


@scenario("steward-cut-off", own=True, budget=60)
def steward_cut_off(ctx, c):
    """在应用里问管家，它运行了一条命令、记了一条跟进，又在运行第二条命令时 Janus 被杀掉：重新启动后它接着答，界面写着正在想，那句话不在输入框里也没有多出一遍；对话里写明停之前做了什么，没跑完的命令写着没有记下结果，模型也收到这些和「不要再做一遍」；答完后再重启不重答；另一句连着两次把 Janus 弄停，第三次启动不再答，下面写明没有回答"""
    with ctx.private("steward-cut-off") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": "sk-e2e-not-a-key"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    view = lambda: ctx.api("GET", "/api/steward?lang=zh")
    go = os.path.join(ctx.path("cut-off"), "go")
    given = os.path.join(ctx.home, "tmp", "steward", "start.json")

    def killed():
        """Janus ends at once, as in a crash, and is started again."""
        ctx.server.proc.kill()
        ctx.server.proc.wait()
        if os.path.exists(given):
            os.remove(given)
        ctx.server.start()
        if ctx.app:
            ctx.app.ready()

    def write(*lines):
        """Written in the app's box and sent from there; without an app, as it sends it."""
        text = "\n".join(lines)
        ctx.api("POST", "/api/steward/messages", {"text": text})
        return text

    def told():
        """What the agent was given before the message, in Janus's own words."""
        try:
            with open(given) as f:
                return "\n".join(m["text"] for m in json.load(f)["history"] if m["role"] == "notice")
        except (OSError, ValueError):
            return ""

    of = lambda text: [m for m in view()["messages"] if m["text"] == text]
    text = write("把这几件办了", call("shell", {"command": "echo 办好一件"}), call("add_follow_up", {"text": "回复老王"}), f"wait {go}")
    wait(lambda: len([r for d in view()["activity"] for r in d["rows"]]) == 2, "它做了两件，还没答完", 30)
    killed()
    wait(lambda: view()["working"] == "正在想…" and "不要再做一遍" in told(), "重新启动后接着答", 30)
    c("运行了 echo 办好一件：退出码 0" in told() and "记了一条跟进：回复老王" in told(), f"接着答的模型知道停之前做了什么（{told()}）")
    c(len(of(text)) == 1 and of(text)[0]["delivery"] is None, "那句话还在对话里，只有一遍，没有写成没回答")
    cut = [m for m in view()["messages"] if m["text"].startswith("Janus 中途停了")]
    c(len(cut) == 1 and [k["label"] for k in cut[0]["kept"]] == ["Shell", "跟进"], f"对话里写明停之前做了什么（{cut}）")
    st = same_view(ctx, "应用：正在想，停之前做的事列在对话里", lambda a: (a["working"], a["messages"]), "open steward", "steward-tab", want=lambda p: p[0] == "正在想…")
    if ctx.app:
        c(st["stewardDraft"] == "", "应用：输入框是空的，不会让人再发一遍")
    shot(ctx, c, "steward-cut-off-goes-on", "应用：接着答时的对话画出来了（steward-cut-off-goes-on.png）")
    with open(go, "w"):
        pass
    wait(lambda: view()["messages"][-1]["kind"] == "reply" and view()["messages"][-1]["id"] != cut[0]["id"] and view()["working"] is None, "答完了", 30)
    said = len(view()["messages"])
    killed()
    c(view()["working"] is None and len(view()["messages"]) == said, "答完后再重启，不重答，也不重写停之前做了什么")

    os.remove(go)
    text = write("这句会让 Janus 停掉", call("shell", {"command": "sleep 60"}))
    running = lambda: len([m for d in view()["activity"] for m in d["rows"] if m["line"] == "运行 sleep 60：没有记下结果"])
    wait(lambda: running() == 1, "命令在运行前就记下了", 30)
    killed()
    wait(lambda: running() == 2, "接着答了一次", 30)
    c("运行 sleep 60：没有记下结果" in told(), f"没跑完的命令，模型知道没有记下结果（{told()[-200:]}）")
    killed()
    c(view()["working"] is None and of(text)[0]["delivery"] == {"ok": False, "text": "没回答：Janus 中途停了，这条不再回答"},
      f"连着两次停在这一句，第三次启动不再答，写明没有回答（{of(text)[0]['delivery']}）")
    same_view(ctx, "应用：这句下面写着没有回答", lambda a: a["messages"], want=lambda ms: any(m["delivery"] and "没回答" in m["delivery"]["text"] for m in ms))
    shot(ctx, c, "steward-cut-off-not-answered", "应用：没有回答的那句画出来了（steward-cut-off-not-answered.png）", "open steward", "steward-tab")
    c("收到" in ask(ctx, "还在吗")["text"], "再说一句照常回答")
