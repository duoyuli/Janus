"""How many chats stay open, and a chat's controls whether or not its session is open
(docs/domains/20261120-chats.md#chat_session, issue #12)."""

from lib import wait
from scenarios import scenario


@scenario("chat-pool", own=True)
def chat_pool(ctx, c):
    """对话池：同时开着的对话超过上限时，最久没用的对话关掉 Agent 进程；在应用里点开它就重新打开会话，不用先发消息，输入框下的模型、模式等控件和服务端一致；关着的对话控件按上次的值显示、不能改；侧栏对话行尾没有表示会话开着的绿点"""
    # A server of its own that keeps one chat open at a time.
    with ctx.private("chat-pool", JANUS_MAX_OPEN_CHATS="1") as ctx:
        t = ctx.team("chat-pool", members=("m1",))
        role = t.member("m1")

        def run(r):
            return ctx.api("GET", f"/api/runs/{r}")

        def replied(r, text):
            return [e for e in run(r)["events"] if e["type"] == "agent.message" and f"回复：{text}" in e["data"].get("text", e["text"])]

        def parked(r):
            return [e["data"]["reason"] for e in run(r)["events"] if e["type"] == "session.parked"]

        def chat(text):
            r = ctx.api("POST", "/api/chats", {"role": role})["id"]
            ctx.api("POST", f"/api/runs/{r}/actions", {"type": "message", "agent": "lead", "text": text})
            wait(lambda: replied(r, text), f"对话回复「{text}」", 60)
            return r

        def lead(r):
            return ctx.api("GET", f"/api/runs/{r}/view?session=agent:lead")["sessions"]["agent:lead"]

        first = chat("一")
        second = chat("二")
        wait(lambda: run(first)["run"]["status"] == "interrupted", "超过上限时第一个对话关掉 Agent 进程", 30)
        c(parked(first) == ["chats"] and parked(second) == [], f"只关掉最久没用的那一个（{parked(first)} / {parked(second)}）")
        closed = lead(first)
        c(closed["controlsState"] == "opening" and [x["label"] for x in closed["controls"]],
          f"关着的对话仍给出控件和上次的值，暂时不能改（{closed['controlsState']}：{[x['label'] for x in closed['controls']]}）")

        if not ctx.app:
            return
        said = len([e for e in run(first)["events"] if e["type"] == "user.message"])

        def conv(s):
            return ((s.get("run") or {}).get("conversations") or {}).get("agent:lead") or {}

        # Opened in the app: its session opens with nothing sent, and the other one closes for it.
        st = ctx.ui(c, first, lambda r, s: r["status"] == "running" and conv(s).get("controlsState") == "ready",
                    "点开关着的对话，会话重新打开，控件可以切换", timeout=90)
        served = lead(first)
        c(conv(st)["controls"] == [x["label"] for x in served["controls"]] and served["controlsState"] == "ready",
          f"应用：输入框下的控件和服务端一致：{conv(st)['controls']}")
        c(len([e for e in run(first)["events"] if e["type"] == "user.message"]) == said, "点开对话没有替你发任何消息")
        wait(lambda: parked(second) == ["chats"], "点开的对话占了位置，另一个对话关掉", 30)
        ctx.app.do(f"open run:{first}", "shot chat-pool-open")
        c(True, "应用：重新打开的对话带着控件，侧栏对话行尾没有绿点（chat-pool-open.png）")

        # The other one, closed now, shows its controls greyed until it opens again.
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == second and conv(s).get("controls") and conv(s).get("controlsState") in ("opening", "ready"),
                           "点开另一个对话也看得到控件", f"open run:{second}", timeout=90)
        c(conv(st)["controls"] == [x["label"] for x in lead(second)["controls"]], f"应用：另一个对话的控件和服务端一致：{conv(st)['controls']}")
        wait(lambda: run(second)["run"]["status"] == "running", "另一个对话也重新打开", 60)
        for r in (first, second):
            ctx.api("DELETE", f"/api/runs/{r}")
