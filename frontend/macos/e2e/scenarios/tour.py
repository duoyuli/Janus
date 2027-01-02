"""The demonstration: the recording played on the
app's own pages, three chapters with one click of the person's each, and the person's own Janus
left as it was."""

import time

from app import drawn
from scenarios import scenario

# Each step, what it points at and whether it waits for the person's click.
STEPS = [
    ("welcome", None, False), ("sidebar", "sidebar", False), ("followUp", "followUp", False), ("send", "followUpSend", True),
    ("plan", "subtasks", False), ("work", "session", False), ("ask", "question", True),
    ("inbox", "inboxEntry", False), ("open", "inboxEntry", True), ("delivery", "delivery", False), ("end", None, False),
]


def walk(ctx, c, name, sends):
    """Every step of the demonstration under way, its pictures named after `name`; `sends`: the words of the
    step that hands the follow-up on."""
    for i, (step, target, click) in enumerate(STEPS):
        try:
            st = ctx.app.until(lambda s: s["tour"]["step"] == step and (target is None or s["tour"]["spot"]), f"第 {i + 1} 步 {step} 指着的东西在屏幕上")
        except Exception:
            print("   tour state:", ctx.app.do(f"shot {name}-{i:02d}-{step}-missing")["tour"])
            raise
        c(st["tour"]["at"] == i and st["tour"]["target"] == target and (target is None or st["tour"]["spot"]) and not st["tour"]["problems"],
          f"{step}：指着 {target or '（无，卡片居中）'}，它在屏幕上，回放没有报错")
        if step == "send":
            c(all(w in st["tour"]["text"] for w in sends), f"卡片说要点的按钮，和平时默认交给项目主控：{st['tour']['text']}")
        # The layers redraw a moment after the page moves (they follow the screen five times a second).
        time.sleep(0.5)
        print("   tour state:", ctx.app.do(f"shot {name}-{i:02d}-{step}")["tour"])
        if step in ("followUp", "ask", "delivery", "end"):
            c(drawn(ctx.app.picture(f"{name}-{i:02d}-{step}")), f"{step} 这一步画出来了，截在 {name}-{i:02d}-{step}.png")
        if step == "end":
            break
        if click:
            # The step waits for the person: 「下一步」 is not offered, the click moves it on.
            ctx.app.do("tour-click")
        else:
            ctx.app.do("tour-next")
        ctx.app.until(lambda s: s["tour"]["at"] == i + 1, f"{step} 之后到下一步")


@scenario("tour", app=True, own=True, budget=90)
def tour(ctx, c):
    """观看演示：在应用自己的页面上回放录好的一次任务，三章、每章亲手点一下（把跟进交出去、回答提问、打开交付），每一步指着的东西都在屏幕上；回放不连服务、不改用户自己的数据（任务、项目、跟进、收件箱），结尾「开始配置」回到引导；英文界面放英文的录像，同样走完"""
    with ctx.private("tour") as ctx:
        # What is the person's own: their runs, projects, the steward's follow-ups and the inbox.
        mine = lambda: (ctx.api("GET", "/api/records?limit=500")["records"], ctx.api("GET", "/api/setup")["projects"],
                        ctx.api("GET", "/api/steward?lang=zh")["followUps"], ctx.api("GET", "/api/inbox?lang=zh"))
        before = mine()
        st = ctx.app.do("open inbox")
        c(not st["tour"]["on"], "演示没有自己开始")

        st = ctx.app.until(lambda s: s["tour"]["on"] and s["tour"]["step"] == "welcome", "打开演示", "tour")
        c(st["tour"]["steps"] == len(STEPS), f"演示一共 {len(STEPS)} 步：开头、三章各三步和结尾（{st['tour']['steps']}）")

        walk(ctx, c, "tour", ("「交给…」", "项目主控"))

        st = ctx.app.do("tour-end setup")
        c(not st["tour"]["on"] and st["guide"]["shown"], "结尾点「开始配置」：演示关上，打开配置的引导")
        ctx.app.do("guide-close")
        c(mine() == before, "演示里派出、回答、打开交付都没有发到服务：用户自己的任务、项目、管家的跟进和收件箱都没变")

        st = ctx.app.until(lambda s: s["tour"]["on"], "再打开一次演示", "tour")
        st = ctx.app.do("tour-end")
        c(not st["tour"]["on"] and not st["guide"]["shown"], "中途退出演示：回到原来的页面，不弹引导")

    with ctx.private("tour-en", settings={"janus.language": "en"}) as ctx:
        ctx.app.until(lambda s: s["tour"]["on"] and s["tour"]["step"] == "welcome", "英文界面里打开演示", "tour")
        walk(ctx, c, "tour-en", ("“Pass On…”", "project hub"))
