"""「开始使用 Janus」: the few steps from a new Janus to the first result, as the server counts them."""

import time

from app import drawn
from lib import Fake, subtask, wait
from scenarios import scenario

STEPS = ["agent", "project", "task", "result"]


@scenario("get-started", app=True, own=True, budget=60)
def get_started(ctx, c):
    """「开始使用 Janus」清单：新装时在首页，四步都没做，点一步就到做它的地方；接入 Agent、打开项目、交代第一件事都自动打勾，不刷新页面；有了项目就移到侧栏底部；临时对话不算；交付后还没打勾，看过才算，清单随即消失，删掉项目也不回来；服务重启后照旧；关掉后不再出现并说明从哪找回，帮助里能再打开；中英文、浅色深色都画得出来"""
    with ctx.private("get-started") as ctx:
        served = lambda: ctx.api("GET", "/api/sidebar?lang=zh")["getStarted"]  # noqa: E731
        done = lambda s: [x["id"] for x in s["getStarted"]["steps"] if x["done"]] if s["getStarted"] else None  # noqa: E731
        following = lambda s: next(x["id"] for x in s["getStarted"]["steps"] if x["next"])  # noqa: E731

        st = ctx.app.until(lambda s: s["getStarted"] and s["getStarted"]["place"] == "page", "新装的 Janus 在首页列出几步", "open start")
        c([x["id"] for x in st["getStarted"]["steps"]] == STEPS and done(st) == [] and following(st) == "agent" and st["getStarted"]["count"] == "0 / 4",
          f"四步都没做，先接入 Agent（{st['getStarted']['count']}）")
        c([x["goes"] for x in st["getStarted"]["steps"]] == [True, True, False, False], "没有项目时，后两步还点不动")
        c([(x["title"], x["note"]) for x in st["getStarted"]["steps"]] == [(x["title"], x["note"] or "") for x in served()["steps"]], "应用里的字和服务端给的一样")
        ctx.app.do("size 1200x800", "appearance light", "shot get-started-page", "appearance dark", "shot get-started-page-dark", "appearance light")
        c(drawn(ctx.app.picture("get-started-page")) and drawn(ctx.app.picture("get-started-page-dark")), "首页上的清单（get-started-page.png、get-started-page-dark.png）")
        ctx.app.do("guide-language en")
        st = ctx.app.until(lambda s: s["getStarted"] and s["getStarted"]["title"] == "Get Started with Janus", "清单换成英文", "shot get-started-page-en")
        c(st["getStarted"]["steps"][0]["title"] == "Connect an Agent", "每一步也是英文（get-started-page-en.png）")
        ctx.app.do("guide-language zh-Hans")
        ctx.app.until(lambda s: s["getStarted"] and s["getStarted"]["title"] == "开始使用 Janus", "换回中文")

        st = ctx.app.do("click 接入一个 Agent")
        c(st["settings"], "点「接入一个 Agent」打开设置")
        st = ctx.app.do("close-sheet", "click 打开一个项目")
        c(st["sheets"] >= 1, "点「打开一个项目」打开新建项目")
        ctx.app.do("close-sheet")

        # Another client connects the Agent and opens a project: the steps are ticked all the same.
        t = ctx.team("get-started")
        ctx.api("POST", f"/api/agents/{t.lead_agent['id']}/check")
        st = ctx.app.until(lambda s: done(s) == ["agent", "project"] and s["getStarted"]["place"] == "sidebar", "Agent 检查通过、有了项目，自动打上勾，移到侧栏", timeout=90)
        c(following(st) == "task", "接着是交代第一件事")
        ctx.app.do("open inbox", "shot get-started-sidebar", "appearance dark", "shot get-started-sidebar-dark", "appearance light")
        c(drawn(ctx.app.picture("get-started-sidebar")) and drawn(ctx.app.picture("get-started-sidebar-dark")), "侧栏底部的清单（get-started-sidebar.png、get-started-sidebar-dark.png）")
        ctx.api("POST", "/api/start", {"project": "", "who": {"employee": t.member("m1")}, "text": "随口问一句"})
        c(next(x["id"] for x in served()["steps"] if x["next"]) == "task", "临时对话不算交代了第一件事")
        st = ctx.app.do("click 交代第一件事")
        c(st["screen"] == f"start:{t.project['id']}", f"点「交代第一件事」打开这个项目的开始页（{st['screen']}）")

        ctx.app.do("open inbox")
        run = t.run("第一件事")
        run.orchestrate(subtask("T1", t.member("m1")))
        ctx.app.until(lambda s: following(s) == "result" and "正在做" in s["getStarted"]["steps"][3]["note"], "交代了就打勾，写着正在做")
        run.wait_event("subtask.succeeded", subtask="T1")
        run.finish("做好了")
        run.wait_status("delivered")
        st = ctx.app.until(lambda s: s["getStarted"] and "已经交付" in s["getStarted"]["steps"][3]["note"], "交付后写着可以看结果")
        c(done(st) == STEPS[:3], "交付了还没看，最后一步没打勾")

        # The service goes away and comes back: nothing done is asked for again.
        ctx.server.stop()
        ctx.server.start()
        st = ctx.app.until(lambda s: s["getStarted"] and done(s) == STEPS[:3], "服务重启后，做到哪了照旧", timeout=60)
        st = ctx.app.until(lambda s: s["getStarted"] is None, "点「看第一个结果」，看过后清单消失", "click 看第一个结果", timeout=60)
        c(st["screen"] == f"run:{run.id}" and served() is None, "打开的是那件任务；服务端也不再给清单")

        ctx.api("DELETE", f"/api/setup/projects/{t.project['id']}")
        st = ctx.app.until(lambda s: s["sidebar"]["projects"] == [], "删掉项目", "open start")
        c(served() is None and st["getStarted"] is None, "删掉项目，清单不回来")

        # Brought back from Help it shows how far things are, until it is closed.
        st = ctx.app.until(lambda s: s["getStarted"] and done(s) == ["agent"], "从帮助里找回来，照实写做到哪了", "sidebar closed", "get-started open")
        c(st["sidebar"]["open"], "找回来时侧栏跟着打开")
        st = ctx.app.until(lambda s: s["getStarted"] is None, "点「关闭清单」就没了", "click 关闭清单")
        c("帮助 › 开始使用清单" in (st["toast"] or ""), f"说明从哪再打开（{st['toast']}）")
        ctx.server.stop()
        ctx.server.start()
        wait(lambda: ctx.api("GET", "/api/meta"), "服务回来", 30)
        c(served() is None, "关掉后，服务重启也不出现")


@scenario("get-started-stopped", app=True, own=True)
def stopped(ctx, c):
    """项目里的第一个对话说到一半被用户停掉，不算看到了第一个结果：清单还在，写明上一件没做完，点它打开那个对话；接着问一句，答完了才算，清单消失"""
    with ctx.private("get-started-stopped") as ctx:
        t = ctx.team("stopped")
        ctx.api("POST", f"/api/agents/{t.lead_agent['id']}/check")
        # The stand-in talks as in a chat only in a folder under chats/.
        folder = ctx.path("get-started-stopped", "chats", "账本")
        project = ctx.api("POST", "/api/setup/projects", {"path": folder, "who": {"agent": t.member_agent["id"]}})["id"]
        result = lambda s: s["getStarted"] and s["getStarted"]["steps"][3]  # noqa: E731
        chat = ctx.api("POST", "/api/start", {"project": project, "who": {"employee": t.member("m1")}, "text": "[stream] 说说这个项目"})["id"]
        kinds = lambda: [e["type"] for e in ctx.api("GET", ctx.at(chat))["events"]]  # noqa: E731
        ctx.app.until(lambda s: result(s) and "正在做" in result(s)["note"], "对话在说，写着正在做", "open start", timeout=60)
        wait(lambda: any(e["type"] == "session.prompt" and e["data"].get("channel") == "followup" for e in ctx.api("GET", ctx.at(chat))["events"]), "这一轮开始", 60)
        time.sleep(1.5)  # It speaks for six seconds; what it had said is looked for after the stop.
        ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "interrupt", "member": "lead"})
        wait(lambda: "session.interrupted" in kinds() and "member.message" in kinds(), "停下来，说过的话留着", 60)
        st = ctx.app.until(lambda s: result(s) and "没做完" in result(s)["note"], "停掉的一轮不算结果，写着没做完", "open start", "shot get-started-stopped", timeout=60)
        c(not result(st)["done"] and st["getStarted"]["count"] == "3 / 4", f"最后一步没打勾（{result(st)['note']}）")
        st = ctx.app.do("click 看第一个结果")
        c(st["screen"] == f"solo:{chat}", f"点它打开那个对话（{st['screen']}）")
        ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "message", "member": "lead", "text": "接着说"})
        wait(lambda: ctx.replied(chat, "接着说"), "接着问的一句答完", 60)
        ctx.app.until(lambda s: s["getStarted"] is None, "答完一轮，清单消失", timeout=60)


@scenario("get-started-refused", app=True, own=True)
def refused(ctx, c):
    """接入的 Agent 还没检查时照实写，不说没通过；失败时清单写明没通过检查，不打勾；关不掉时（服务停着）说明原因，清单还在"""
    with ctx.private("get-started-refused") as ctx:
        fake = Fake(ctx.path("get-started-refused", "fake"))
        fake.touch("new-fail")
        ctx.api("POST", "/api/setup/agents", {"id": "broken", "kind": "claude", "name": "坏的", "auth": "apikey", "envText": f"FAKE_DIR={fake.dir}\nexport ANTHROPIC_AUTH_TOKEN=e2e-token"})
        st = ctx.app.until(lambda s: s["getStarted"] and "坏的" in s["getStarted"]["steps"][0]["note"], "接入了还没检查的写明白", "open start")
        c(st["getStarted"]["steps"][0]["note"] == "「坏的」还没检查过，点开检查一下。", st["getStarted"]["steps"][0]["note"])
        ctx.api("POST", "/api/agents/broken/check")
        st = ctx.app.until(lambda s: s["getStarted"] and "还没通过检查" in s["getStarted"]["steps"][0]["note"], "没通过检查的写明白", "open start", timeout=90)
        c(not st["getStarted"]["steps"][0]["done"] and "坏的" in st["getStarted"]["steps"][0]["note"], st["getStarted"]["steps"][0]["note"])
        ctx.server.stop()
        st = ctx.app.until(lambda s: s["problems"], "服务停着时关不掉，说明原因", "click 关闭清单")
        c(st["getStarted"] is not None, "没关成，清单还在")
        ctx.server.start()
