"""What Janus tells agents follows the app's language: the app tells the service, and each run keeps
the language it was created in."""

import os
import re

from app import drawn
from lib import read_file, subtask, wait
from scenarios import scenario

HAN = re.compile(r"[\u4e00-\u9fff]")


@scenario("language", own=True)
def language(ctx, c):
    """注入的语言跟随应用：英文界面的应用连上服务后，服务端记下英文；之后的任务里，负责人说明、协作者约定、看板工具的说明都是英文；默认数字员工显示英文名，换回中文显示中文名，在英文里只改职责不算改名；应用里换语言，盖在下面的新对话页、时区和设置当场换成新语言，不留旧的"""
    with ctx.private("language", settings={"janus.language": "en"}) as ctx:
        if ctx.app:
            wait(lambda: ctx.api("GET", "/api/language")["language"] == "en", "应用把界面语言告诉服务端", 60)
            c(True, "英文界面的应用连上服务后，服务端记下 en")
        else:
            ctx.api("PUT", "/api/language", {"language": "en"})
        readme = read_file(os.path.join(ctx.home, "README.md"))
        c("Can it be deleted?" in readme and not HAN.search(readme), "Janus home 的 README.md 跟着换成英文")

        t = ctx.team("language", members=("m1",), script={"T1": ["ok"]})
        m1 = t.member("m1")
        run = t.run("Write the notes")
        lead = run.lead()
        brief = next(e["data"]["prompt"] for e in run.events()
                     if e["type"] == "session.prompt" and e.get("to") == "lead" and e["data"].get("channel") == "collaboration")
        c(brief.startswith("You are the lead of the Janus team") and "Collaboration tools" not in brief and "janus.orchestrate" not in brief,
          "负责人说明是英文，不列工具：工具由看板服务器的 instructions 列出")
        status, body = lead.post({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
        tools = {x["name"]: x["description"] for x in body["result"]["tools"]}
        c(status == 200 and tools and not any(HAN.search(d) for d in tools.values()),
          f"看板工具的说明是英文：{sorted(tools)}")
        status, body = lead.post({"jsonrpc": "2.0", "id": 2, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}})
        say = body["result"].get("instructions") or ""
        c(status == 200 and "- orchestrate: " in say and "- recall, remember: " in say and not HAN.search(say),
          f"看板服务器的 instructions 用英文一行一个列出负责人的工具，用法在工具说明里：{say[:80]}")

        run.orchestrate(subtask("T1", m1))
        run.wait_event("subtask.succeeded", subtask="T1")
        rules = next(e["data"]["prompt"] for e in run.events()
                     if e["type"] == "session.prompt" and e.get("subtask") == "T1" and e["data"].get("channel") == "collaboration")
        c(rules.startswith("You are a collaborator on the Janus team") and "janus.board_post" not in rules,
          "协作者约定是英文，不列工具")
        first = run.has("attempt.started", subtask="T1")[0]["data"]["prompt"]
        c("Your subtask T1:" in first and "Acceptance criteria:" in first, "协作者的任务提示是英文")

        # The default digital employees go by their English names; only another name is the person's.
        def named(lang):
            return {e["id"]: e["name"] for e in ctx.api("GET", f"/api/setup?lang={lang}")["employees"]}
        defaults = {"zhang-yiming": ("张一鸣", "Yiming"), "li-yanhong": ("李彦宏", "Robin"), "ma-huateng": ("马化腾", "Pony"),
                    "qiu-bojun": ("求伯君", "Bojun"), "lei-jun": ("雷军", "Junzi"), "friend": ("老友", "Old Friend"),
                    "recruiter": ("招聘顾问", "Recruiter")}
        def goes(zh, en):
            return all((zh[i], en[i]) == pair for i, pair in defaults.items())
        c(goes(named("zh"), named("en")), f"默认数字员工在两种语言里各有名字（{named('en')}）")
        seen = next(e for e in ctx.api("GET", "/api/setup?lang=en")["employees"] if e["id"] == "zhang-yiming")
        ctx.api("POST", "/api/setup/employees?lang=en", dict(seen, duty="Leads the team"))
        c(goes(named("zh"), named("en")), "在英文里只改职责，中文里仍是中文名")
        ctx.api("POST", "/api/setup/employees?lang=en", dict(seen, name="Boss"))
        c((named("zh")["zhang-yiming"], named("en")["zhang-yiming"]) == ("Boss", "Boss"), "起了名字以后，两种语言都是这个名字")
        if ctx.app:
            ctx.app.do("open settings:employees", "shot settings-employees-en")
            # Changed in the guide, which covers the page: nothing opens that page again.
            app, project = ctx.app, t.project["id"]
            place = lambda s: s["start"]["place"] or ""
            zone = lambda s: (s["timeZone"] or {}).get("system", "")
            st = app.until(lambda s: place(s) and not HAN.search(place(s)) and zone(s), "英文的新对话页", f"open start:{project}", show=place)
            app.do("guide", "guide-language zh-Hans")
            st = app.until(lambda s: HAN.search(place(s)) and HAN.search(zone(s)), "换成中文，下面的新对话页和时区跟着换", show=lambda s: (place(s), zone(s)))
            c(True, f"换成中文，引导下面的新对话页和时区当场跟着换（{place(st)}；{zone(st)}）")
            app.do("guide-language en")
            st = app.until(lambda s: not HAN.search(place(s)) and not HAN.search(zone(s)), "换回英文，也跟着换", show=lambda s: (place(s), zone(s)))
            c(True, f"换回英文，也跟着换（{place(st)}；{zone(st)}）")
            app.do("guide-close", "open settings:general", "shot settings-general-en")
            c(drawn(app.picture("settings-general-en")), "英文的通用页画出来了（settings-general-en.png）")
