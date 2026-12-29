"""Straight to a chat with 接口人 from a project, wherever something can be started there."""

import json

from app import drawn
from lib import git_repo, wait
from scenarios import scenario

LIAISON = {"employee": "liaison"}


def entry(ctx, lang="zh"):
    return ctx.api("GET", f"/api/setup?lang={lang}")["liaison"]


def put(ctx, **changes):
    """接口人 changed as its page in the settings saves it."""
    now = next(e for e in ctx.api("GET", "/api/setup")["employees"] if e["id"] == "liaison")
    ctx.api("POST", "/api/setup/employees", {**{k: v for k, v in now.items() if k != "seedUpdates"}, **changes})


def project(ctx, name, who):
    # The stand-in agent answers as in a chat in a folder whose path has `/chats/` in it.
    repo = git_repo(ctx.path(name, "chats", "ledger"), {"README.md": "ledger\n"})
    return ctx.api("POST", "/api/setup/projects", {"name": "ledger", "path": repo, "who": who, "readCommits": False})["id"]


@scenario("liaison-entry", own=True, budget=90)
def liaison_entry(ctx, c):
    """项目旁的「+」第一行是接口人：它现在的名字、头像和一句说明；点一下就在它的新对话里，项目和人都选好，光标在输入框，打字就能发并收到回复，发之前不建对话；接口人旁边没有「拉人一起做」，换成别人就有；项目页旁边的按钮一样；还没选 Agent 时说明缺什么；浅色、深色、窄窗口"""
    with ctx.private("liaison-entry") as ctx:
        t = ctx.team("liaison-entry", members=("m1",))
        agent = t.agent()
        pid = project(ctx, "liaison-entry", {"agent": agent})
        records = lambda: ctx.api("GET", f"/api/records?project={pid}")["records"]  # noqa: E731
        now = entry(ctx)
        c(now == {"employee": "liaison", "line": "说要什么，它派人做并核对", "talk": "和接口人聊"}, f"服务端给出入口：是谁、做什么、菜单里怎么写（{now}）")
        put(ctx, name="小林")
        c(entry(ctx)["talk"] == "和小林聊", "改了名，入口跟着改")
        text = "发票导出成 CSV"
        if not ctx.app:
            put(ctx, agent=agent)
            chat = ctx.api("POST", "/api/start", {"who": LIAISON, "project": pid, "text": text})["id"]
            wait(lambda: ctx.replied(chat, text), "接口人回复", 60)
            c(True, "和接口人的对话开始，收到回复")
            others = {who: ctx.api("POST", "/api/start/draft", {"who": {"employee": who}, "project": pid})["takesOthers"] for who in ("liaison", t.member("m1"))}
            c(others == {"liaison": False, t.member("m1"): True}, f"接口人不能拉人一起做，别人能（{others}）")
            return

        app, plus = ctx.app, "click 在 ledger 里新建"
        app.until(lambda s: (s["liaison"] or {}).get("talk") == "和小林聊" and pid in {g["id"] for g in s["sidebar"]["projects"]}, "应用读到入口", "reload", "size 1280x860", "open inbox")
        for look, size in (("light", "1280x860"), ("dark", "1280x860"), ("light", "820x700")):
            name = f"liaison-add-{look}-{size.split('x')[0]}"
            app.do(f"appearance {look}", f"size {size}", plus, f"shot-frame {name}", plus)
            c(drawn(app.picture(name)), f"应用：{look} {size} 的「在 ledger 里新建」画出来了（{name}.png）")
        app.do("appearance system", "size 1280x860")

        # Not on an Agent yet: the page the person knows says so, and nothing goes out.
        st = app.until(lambda s: s["screen"] == f"start:{pid}" and s["start"]["who"] == LIAISON and s["start"]["problems"], "没选 Agent 时也进它的新对话", plus, "click 和小林聊",
                       "shot liaison-no-agent", show=lambda s: (s["screen"], s["start"]))
        c(st["start"]["whoName"] == "小林" and st["start"]["hindrance"] and drawn(app.picture("liaison-no-agent")), f"应用：说明缺什么（{st['start']['problems']}，liaison-no-agent.png）")
        put(ctx, agent=agent)

        # From another page, and on the start page itself with someone else picked.
        for where in ("open inbox", f"open start:{pid}"):
            app.do(where, "reload")
            app.until(lambda s: s["screen"] == where.split()[1], "先在别处")
            st = app.until(lambda s: s["screen"] == f"start:{pid}" and s["start"]["who"] == LIAISON and s["start"]["project"] == pid and s["start"]["place"] and not s["start"]["problems"],
                           "点一下，项目和人都选好", plus, "click 和小林聊", show=lambda s: (s["screen"], s["start"]))
            st = app.do(f"letters {text}")
            c(st["start"]["text"] == text, f"应用：光标就在输入框，直接打字（从 {where} 来，{st['start']['text']!r}）")
            c(st["start"]["takesOthers"] is False, "应用：接口人旁边没有「拉人一起做」（liaison-ready.png）")
            app.do("shot liaison-ready", "start-text ")
        c(not records() and drawn(app.picture("liaison-ready")), "发之前没有建对话（liaison-ready.png）")
        app.until(lambda s: s["start"]["takesOthers"] is True, "换成别人，能拉人一起做", f'start-who {json.dumps({"employee": t.member("m1")})}', "shot liaison-other", show=lambda s: s["start"])
        c(drawn(app.picture("liaison-other")), "应用：换成别人，旁边有「拉人一起做」（liaison-other.png）")

        app.do(plus, "click 和小林聊", plus, "click 和小林聊", f"letters {text}", "press return")
        chat = wait(records, "发出后有了对话", 60)
        c(len(chat) == 1, f"连着点两次也只有一个对话（{len(chat)}）")
        wait(lambda: ctx.replied(chat[0]["id"], text), "接口人回复", 60)
        st = app.until(lambda s: s["screen"] == f"solo:{chat[0]['id']}" and s["run"]["loaded"], "打开的就是这个对话")
        members = ctx.api("GET", ctx.at(chat[0]["id"]))["run"]["snapshot"]["members"]
        c([m["employee"] for m in members] == ["liaison"], "对话是和接口人的，收到了回复")
        app.do("shot liaison-replied")

        # The project's page has the same way beside its box.
        for look, size in (("light", "1280x860"), ("dark", "820x700")):
            app.until(lambda s: s["screen"] == f"project:{pid}", "项目页", f"appearance {look}", f"size {size}", f"open project:{pid}", f"shot liaison-project-{look}")
            c(drawn(app.picture(f"liaison-project-{look}")), f"应用：项目页上也有（liaison-project-{look}.png）")
        app.until(lambda s: s["screen"] == f"start:{pid}" and s["start"]["who"] == LIAISON, "项目页上的按钮也进它的新对话", "appearance system", "click 和小林聊")
        c(app.do(f"letters {text}")["start"]["text"] == text, "应用：从项目页来，光标也在输入框")


@scenario("liaison-english", own=True, app=True)
def liaison_english(ctx, c):
    """英文界面、窄窗口里项目旁的「+」和项目页上的接口人入口都是英文，名字很长也放得下"""
    with ctx.private("liaison-english", settings={"janus.language": "en"}) as ctx:
        t = ctx.team("liaison-english", members=("m1",))
        pid = project(ctx, "liaison-english", {"agent": t.agent()})
        for name in ("Liaison", "Liaison for the Ledger and Everything Around It"):
            if name != "Liaison":
                put(ctx, name=name)
            now, shot = entry(ctx, "en"), "liaison-en" + ("" if name == "Liaison" else "-long")
            st = ctx.app.until(lambda s: (s["liaison"] or {}).get("talk") == f"Chat with {name}", "英文的入口", "reload", "size 820x700", f"open project:{pid}", f"shot {shot}-project",
                               "click New in ledger", f"shot-frame {shot}", "click New in ledger")
            c(st["liaison"] == now and all(w.isascii() for w in now.values()), f"应用：都是英文（{now}）")
            c(drawn(ctx.app.picture(shot)) and drawn(ctx.app.picture(f"{shot}-project")), f"应用：窄窗口画出来了（{shot}.png、{shot}-project.png）")
