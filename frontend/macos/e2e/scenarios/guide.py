"""The guide for a new Janus (docs/architecture/20261031-frontend.md#guide): it opens by itself on a
Janus not set up yet, walks through the first steps the server counts, comes back from where a
step is done, and Settings › 通用 opens it again."""

from app import drawn
from scenarios import scenario


@scenario("guide", own=True)
def guide(ctx, c):
    """新手引导：新装的 Janus 第一次打开就弹出引导，每步的状态和服务端一致，点「去接入 Agent」去设置、关上设置回到这一步，「新建工作区」同样能回来；跳过后记下看过，设置 › 通用的「重新看一遍」从头再来"""
    if ctx.no_app:
        c(True, "没有应用，跳过")
        return
    with ctx.private("guide", settings={"janus.guideSeen": None}) as ctx:
        served = ctx.api("GET", "/api/setup?lang=zh")["onboarding"]
        c([s["id"] for s in served] == ["agent", "team", "workspace"] and not any(s["done"] for s in served),
          f"服务端给出三步，新装的 Janus 一步都还没做：{[(s['id'], s['done']) for s in served]}")

        st = ctx.app.until(lambda s: s["guide"]["page"] is not None, "引导自己弹出来")
        ctx.app.do("shot guide-welcome")
        c(st["guide"]["page"] == "welcome" and not st["guide"]["seen"] and st["sheets"] >= 1 and drawn(ctx.app.picture("guide-welcome")),
          f"第一次打开就弹出引导的第一页，截在 guide-welcome.png（{st['guide']['page']}）")
        c([(s["id"], s["text"], s["done"]) for s in st["guide"]["steps"]] == [(s["id"], s["text"], s["done"]) for s in served],
          "引导列的三步和完成状态就是服务端写的")

        st = ctx.app.do("guide-next", "shot guide-agent")
        c(st["guide"]["page"] == "agent" and drawn(ctx.app.picture("guide-agent")), "下一步是接入 Agent，截在 guide-agent.png")
        st = ctx.app.do("guide-go")
        st = ctx.app.until(lambda s: s["settings"], "点「去接入 Agent」打开设置")
        c(st["guide"]["page"] is None and st["guide"]["away"] == "agent" and st["settingsTab"] == "agents",
          f"引导关上，设置停在数字员工页（{st['settingsTab']}）")
        ctx.app.do("guide-return")
        st = ctx.app.until(lambda s: s["guide"]["page"] == "agent", "关上设置回到引导")
        c(not st["settings"] and st["guide"]["away"] is None, "关上设置后引导回到接入 Agent 这一步")

        st = ctx.app.do("guide workspace", "guide-go")
        st = ctx.app.until(lambda s: s["editingWorkspace"] is not None, "点「新建工作区」打开表单")
        c(st["guide"]["page"] is None and st["guide"]["away"] == "workspace", "引导关上，新建工作区的表单打开")
        ctx.app.do("guide-return")
        st = ctx.app.until(lambda s: s["guide"]["page"] == "workspace", "关上表单回到引导")
        c(st["editingWorkspace"] is None, "关上新建工作区的表单后引导回到这一步")

        st = ctx.app.do("guide-next", "shot guide-use")
        c(st["guide"]["page"] == "use" and drawn(ctx.app.picture("guide-use")), "最后一页讲怎么用，截在 guide-use.png")
        st = ctx.app.do("guide-skip")
        c(st["guide"]["page"] is None and st["guide"]["seen"], "关上引导后记下看过，不再自己弹出")

        st = ctx.app.do("open settings:general", "guide")
        c(not st["settings"] and st["guide"]["page"] == "welcome", "设置 › 通用的「重新看一遍」关上设置，从第一页再来")
        ctx.app.do("guide-skip")
