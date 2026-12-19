"""How many chats stay open, and a chat's controls whether or not its session is open
(docs/domains/20261120-chats.md#chat_session, issue #12)."""

from app import drawn
from lib import wait
from scenarios import scenario


@scenario("chat-pool", own=True)
def chat_pool(ctx, c):
    """对话池：同时开着的对话超过上限时，最久没用的对话关掉 Agent 进程；在应用里点开它就重新打开会话，不用先发消息，输入框下的模型、模式等控件和服务端一致；关着的对话控件按上次的值显示、不能改；打开着的对话被关掉、离开服务端的内存后，页面跟着读作已关闭、可以继续；侧栏对话行尾没有表示会话开着的绿点"""
    # A server of its own that keeps one chat open at a time.
    with ctx.private("chat-pool", JANUS_MAX_OPEN_CHATS="1") as ctx:
        t = ctx.team("chat-pool", members=("m1",))
        employee = t.member("m1")

        def run(r):
            return ctx.api("GET", ctx.at(r))

        def parked(r):
            return [e["data"]["reason"] for e in run(r)["events"] if e["type"] == "session.parked"]

        def lead(r):
            return ctx.api("GET", f"{ctx.at(r)}/view?session=member:lead")["sessions"]["member:lead"]

        first = ctx.chat(employee, "一")
        second = ctx.chat(employee, "二")
        wait(lambda: run(first)["run"]["status"] == "interrupted", "超过上限时第一个对话关掉 Agent 进程", 30)
        c(parked(first) == ["chats"] and parked(second) == [], f"只关掉最久没用的那一个（{parked(first)} / {parked(second)}）")
        closed = lead(first)
        c(closed["controlsState"] == "opening" and [x["label"] for x in closed["controls"]],
          f"关着的对话仍给出控件和上次的值，暂时不能改（{closed['controlsState']}：{[x['label'] for x in closed['controls']]}）")

        if not ctx.app:
            return
        said = len([e for e in run(first)["events"] if e["type"] == "user.message"])

        def conv(s):
            return ((s.get("run") or {}).get("conversations") or {}).get("member:lead") or {}

        # Opened in the app: its session opens with nothing sent, and the other one closes for it.
        st = ctx.ui(c, first, lambda r, s: r["status"] == "running" and conv(s).get("controlsState") == "ready",
                    "点开关着的对话，会话重新打开，控件可以切换", timeout=90)
        served = lead(first)
        c(conv(st)["controls"] == [x["label"] for x in served["controls"]] and served["controlsState"] == "ready",
          f"应用：输入框下的控件和服务端一致：{conv(st)['controls']}")
        c(len([e for e in run(first)["events"] if e["type"] == "user.message"]) == said, "点开对话没有替你发任何消息")
        wait(lambda: parked(second) == ["chats"], "点开的对话占了位置，另一个对话关掉", 30)
        ctx.app.do(f"open {ctx.owner(first)}:{first}", "shot chat-pool-open")
        c(drawn(ctx.app.picture("chat-pool-open")), "应用：重新打开的对话画出来了（chat-pool-open.png）")

        # The other one, closed now, shows its controls greyed until it opens again.
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == second and conv(s).get("controls") and conv(s).get("controlsState") in ("opening", "ready"),
                           "点开另一个对话也看得到控件", f"open {ctx.owner(second)}:{second}", timeout=90)
        c(conv(st)["controls"] == [x["label"] for x in lead(second)["controls"]], f"应用：另一个对话的控件和服务端一致：{conv(st)['controls']}")
        wait(lambda: run(second)["run"]["status"] == "running", "另一个对话也重新打开", 60)

        # The one on screen closes for a new chat: until its agent has exited it is still in the
        # server's memory, and it leaves with no event of its own. The app follows the global
        # stream's notice then: the page no longer treats it as live, and it can be continued.
        before = len(parked(second))
        t.fake.touch("exit-hold")
        third = ctx.open_chat(employee, opened=False).id
        wait(lambda: len(parked(second)) == before + 1 and run(second)["run"]["status"] == "interrupted", "新对话占了位置，打开着的对话关掉", 30)
        c(run(second)["live"], "Agent 进程还没退出，对话仍在服务端的内存里")
        t.fake.remove("exit-hold")
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("id") == second and not s["run"]["live"] and s["run"]["allowed"].get("resumeRun"),
                           "对话离开服务端的内存后，打开着的页面不再当它在运行、可以继续", timeout=60)
        c(not run(second)["live"] and st["run"]["status"] == "interrupted", f"应用：关掉的对话读作已关闭（{st['run']['status']}）")
        for r in (first, second, third):
            ctx.api("DELETE", ctx.at(r))
