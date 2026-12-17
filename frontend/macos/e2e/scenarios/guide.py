"""The guide for a new Janus (docs/architecture/20261217-macos_onboarding.md#guide): one page that opens by
itself on a Janus not set up yet, gives the line to hand to an agent on this Mac, switches the
language right there, and Settings › 关于 opens it again."""

from app import drawn
from scenarios import scenario


@scenario("guide", own=True)
def guide(ctx, c):
    """新手引导：新装的 Janus 第一次打开就弹出引导，只有一页：找一个本机的 Agent，把服务端写好的那句话（带这个 Janus 的完整路径）发给它；引导里能直接切换中英文，那句话跟着换；关上后记下看过，设置 › 关于的「重新看一遍」再打开"""
    if ctx.no_app:
        c(True, "没有应用，跳过")
        return
    with ctx.private("guide", settings={"janus.guideSeen": None}) as ctx:
        served = ctx.api("GET", "/api/setup?lang=zh")
        c(not any(s["done"] for s in served["getStarted"]), f"新装的 Janus 一步都还没做：{[(s['id'], s['done']) for s in served['getStarted']]}")
        line = served["byAgent"]["prompt"]
        c(line.startswith("帮我配置 Janus。先运行 `") and line.endswith(" guide` 看说明，照说明做。") and served["byAgent"]["command"] in line,
          f"服务端写好交给 Agent 的那句话，带这个 Janus 的完整路径：{line}")

        # The guide can show before its line arrives from the server: wait for both.
        st = ctx.app.until(lambda s: s["guide"]["shown"] and s["sheets"] >= 1 and s["guide"]["prompt"] == line, "引导自己弹出来，写着服务端那句话")
        ctx.app.do("shot guide")
        c(not st["guide"]["seen"] and st["sheets"] >= 1 and st["guide"]["prompt"] == line and drawn(ctx.app.picture("guide")),
          "第一次打开就弹出引导，只有一页，写的就是服务端那句话，截在 guide.png")

        st = ctx.app.do("guide-language en")
        st = ctx.app.until(lambda s: s["guide"]["language"] == "en" and s["guide"]["prompt"] == ctx.api("GET", "/api/setup?lang=en")["byAgent"]["prompt"],
                           "在引导里换成英文")
        c(st["guide"]["shown"] and st["guide"]["prompt"].startswith("Help me set up Janus. First run `"),
          f"在引导里切到 English：界面和那句话都换成英文，引导还开着（{st['guide']['prompt']}）")
        ctx.app.do("shot guide-en")
        c(drawn(ctx.app.picture("guide-en")), "英文的引导画出来了，截在 guide-en.png")
        st = ctx.app.do("guide-language zh-Hans")
        st = ctx.app.until(lambda s: s["guide"]["language"] == "zh" and s["guide"]["prompt"] == line, "换回中文")
        c(st["guide"]["shown"], "切回中文，那句话也换回来")

        st = ctx.app.do("guide-close")
        c(not st["guide"]["shown"] and st["guide"]["seen"], "关上引导后记下看过，不再自己弹出")

        st = ctx.app.do("open settings:about", "guide")
        c(not st["settings"] and st["guide"]["shown"], "设置 › 关于的「重新看一遍」关上设置，打开引导")
        ctx.app.do("guide-close")
