"""A question of dispatched work on its way to the person: the chat that dispatched it has it first."""

import json
import os

from app import drawn
from lib import git_repo, wait
from scenarios import leave, scenario, tab_to
from talking import lead

NOTE = "补充说明，或写别的回答"


def handed_out(ctx, c):
    """The liaison's chat, and the task it handed to the team."""
    ctx.serve()
    t = ctx.team("passing", lead="claude", members=("desk", "worker"), clean=True)
    desk = t.member("desk")
    saved = next(e for e in ctx.api("GET", "/api/setup")["employees"] if e["id"] == desk)
    ctx.api("POST", "/api/setup/employees", dict(saved, canDispatch=True))
    # The scripted agent answers a chat as one in a folder under `chats`.
    folder = git_repo(os.path.join(ctx.path("chats"), "账本"))
    project = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": folder, "who": {"preset": t.preset["id"]}, "readCommits": False})["id"]
    chat = ctx.run(ctx.api("POST", "/api/start", {"who": {"employee": desk}, "project": project, "text": "把对账理一理"})["id"])
    wait(lambda: chat.has("member.message"), "接口人回复", 60)
    text, err = t.fake.board(chat.id, "lead").call("dispatch", {"to": t.preset["id"], "title": "对账", "goal": "把对账拆开做"})
    c(not err, f"接口人把活派给团队（{text[:60]}）")
    run = ctx.run(json.loads(text)["id"])
    run.fake = t.fake
    return chat, run


@scenario("dispatch-asks", beside=True)
def dispatch_asks(ctx, c):
    """接口人派给团队的任务，负责人的提问先问接口人：它在处理时收件箱里没有；它没答，收件箱里出现一条，点开是接口人的对话，卡片写着为什么轮到用户；在那里答，任务收到，两处都收"""
    chat, run = handed_out(ctx, c)
    app = ctx.open()
    app.ready()
    app.do("appearance light", "open inbox")

    question = "[hold] 旧账要不要一起对？"
    text, err = run.lead().call("ask_user", {"question": question, "why": "只有你能定", "options": ["一起对", "只对新的"]})
    c(not err, f"负责人提问（{text[:40]}）")
    key = run.wait_event("question.escalated")["data"]["key"]
    wait(lambda: [e for e in chat.has("user.message") if question in e["data"].get("text", "")], "问题送进接口人的对话", 30)
    c("一起对" not in app.do()["clickable"] and not ctx.api("GET", "/api/inbox?lang=zh")["pending"], "接口人在处理时，收件箱里没有它")

    run.fake.touch("chat-go")
    run.wait_event("question.returned", data__key=key)
    st = app.until(lambda s: "一起对" in s["clickable"], "接口人没答，收件箱里出现一条", "open inbox", "shot dispatch-asks-inbox", show=lambda s: s["clickable"])
    c(st["clickable"].count("一起对") == 1 and drawn(app.picture("dispatch-asks-inbox")), "同一个问题只有一条（dispatch-asks-inbox.png）")
    waiting = lambda s: [r for r in lead(s).get("requests", []) if r["of"]]  # noqa: E731
    st = app.until(waiting, "接口人的对话里有这张卡片", f"open solo:{chat.id}", show=lambda s: lead(s).get("requests"))
    st = app.do("shot dispatch-asks-card")
    c(any("留给你回答" in x for x in st["texts"]) and drawn(app.picture("dispatch-asks-card")), "卡片写着为什么轮到用户（dispatch-asks-card.png）")
    app.until(lambda s: not waiting(s), "在接口人的对话里答，卡片收了", "click 一起对", show=lambda s: lead(s).get("requests"))
    c("一起对" in str(run.wait_event("question.answered", data__key=key)["data"]), "任务收到回答")
    st = app.until(lambda s: "一起对" not in s["clickable"], "收件箱里也收了", "open inbox", show=lambda s: s["clickable"])
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，也没出错（{st['unknown']}，{st['problems']}）")
    leave(app)
    run.fake.finish_lead("停在这里")


@scenario("dispatch-asks-settled")
def dispatch_asks_settled(ctx, c):
    """派出去的任务有两个提问留给用户，都在接口人的输入框上方，一次一个：正写着的那个在别处答掉了，换成下一个，写了的字移到输入框，接着打的字不进下一个"""
    chat, run = handed_out(ctx, c)
    asked = []
    for question in ("旧账要不要一起对？", "对到哪个月？"):
        _, err = run.lead().call("ask_user", {"question": question, "why": "只有你能定", "options": ["甲", "乙"]})
        c(not err, f"负责人提问：{question}")
        asked.append(run.wait_event("question.escalated", data__question=question)["data"]["key"])
        run.wait_event("question.returned", data__key=asked[-1])
    app = ctx.open()
    app.ready()

    def waits(s):
        return [r["key"] for r in lead(s).get("requests", [])]

    def notes(s):
        return [f["text"] for f in s["fields"] if f["name"] == NOTE]

    app.until(lambda s: waits(s) == [f"{run.id}/{key}" for key in asked] and notes(s) == [""], "两个提问在输入框上方，先问的在前", "appearance light", f"open solo:{chat.id}", show=waits)
    app.do("draft member:lead 还有一件", "focus member:lead")
    tab_to(app, NOTE, "shift-tab")
    st = app.do("letters abc", "shot dispatch-asks-writing")
    c(notes(st) == ["abc"], f"正写着第一个的回答（{notes(st)}）")
    run.act("answer", key=asked[0], answer="甲")
    st = app.until(lambda s: waits(s) == [f"{run.id}/{asked[1]}"] and notes(s) == [""], "别处答掉的提问消失，换成下一个，空着", show=waits)
    c(lead(st)["draft"] == "还有一件\nabc", f"写的字移到输入框，接在原来那句后面（{lead(st)['draft']!r}）")
    st = app.do("letters-anywhere xyz", "shot dispatch-asks-kept")
    c(notes(st) == [""], f"接着打的字没有进下一个（{notes(st)}）")
    c(all(drawn(app.picture(p)) for p in ("dispatch-asks-writing", "dispatch-asks-kept")) and not st["unknown"] and not st["problems"], f"没有不认的命令，也没出错（{st['unknown']} {st['problems']}，dispatch-asks-writing.png、dispatch-asks-kept.png）")
    leave(app)
    run.fake.finish_lead("停在这里")
