"""The steward handing the person's work off to a chat (docs/domains/20261206-steward_teams.md#chats):
drafted with who it is with and where it works, sent from the app as the chat's sheet sends it, and
what each turn said written back into the conversation until the person speaks in the chat, with the
stand-in sidecar and agent."""

import os
import time

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.steward import ask, call, stand_in_sidecar


@scenario("steward_chats", own=True, budget=60)
def steward_chats(ctx, c):
    """管家把事转交给对话：没写团队的 dispatch 起草成一个对话，草稿写着和谁、在哪里做；在应用里从草稿的表单派出后，管家开的对话以目标和用户原话开头，侧栏标着管家的名字；对话每答完一轮，Janus 把它最后说的写进管家的对话，卡片能打开对话；转交页的「最近转交的」列出它；用户在对话里自己说了话就算接手，之后不再写回；草稿只能在用户开过对话的文件夹里做，别的文件夹被拒；在应用里不派的草稿不开对话；应用显示的每一块都和服务端的视图一致"""
    with ctx.private("steward-chats") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-chats-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    t = ctx.team("steward-chats", members=("m1",))
    m1 = t.member("m1")
    chats = lambda: [r for r in ctx.api("GET", "/api/solos?kind=chat")["runs"] if r.get("origin") == "steward"]
    drafts = lambda a: a["teams"]["drafts"]

    # A draft for a chat: who it is with, a folder of its own; nothing starts yet.
    ask(ctx, "调研一下 Safari 白屏", call("dispatch", {"goal": "调研 Safari 白屏的成因", "employee": m1}))
    st = app.until(lambda s: s.get("steward") is not None and drafts(s["steward"]) and drafts(s["steward"]) == drafts(server()),
                   "应用的对话上方列出对话的草稿", "open steward", "steward-page conversation")
    d = drafts(st["steward"])[0]
    c(d["target"] == "chat" and d["to"].startswith("和 ") and d["to"].endswith("的对话") and d["chat"]["employee"] == m1
      and d["chat"]["project"] == "" and d["sheetTitle"] == "开始对话" and chats() == [],
      f"没写团队时起草成一个对话：和谁（{d['to']}）、在新的空目录里做，还没开始")
    st = app.do("steward-goal-draft " + d["id"], "shot steward-chats-draft")
    c(st["stewardGoalDraft"] == d["id"] and drawn(app.picture("steward-chats-draft")),
      "应用：对话草稿的表单画出来了，能改在哪里做和和谁（steward-chats-draft.png）")

    # Sent from the sheet: a chat the steward started, opening with the goal and the person's words.
    app.do(f"steward-dispatch-chat {d['id']} |employee:{m1}", "steward-goal-draft")
    chat = wait(lambda: next((r["id"] for r in chats()), None), "从表单派出后开了一个管家的对话", 30)
    first = next(e for e in ctx.api("GET", ctx.at(chat))["events"] if e["type"] == "user.message")
    said = first["data"].get("text", first["text"])
    c(said.startswith("调研 Safari 白屏的成因") and "用户的原话" in said and "调研一下 Safari 白屏" in said and drafts(server()) == [],
      "对话的第一条是管家写的目标和 Janus 抄入的用户原话，草稿没了")
    wait(lambda: ctx.replied(chat, "调研 Safari 白屏的成因"), "对话的 Agent 回复", 60)
    mine = lambda s: next((x for x in s.get("chats", []) if x["id"] == chat), None)
    st = app.until(lambda s: (mine(s) or {}).get("origin") == "steward", "侧栏的对话标着来自管家", "reload")
    c(True, "应用：侧栏里管家开的对话行尾写着管家的名字")

    # Each turn's last words come back into the steward's conversation, with the chat to open.
    notes = lambda a: [(m["text"], m["parts"]) for m in a["messages"] if m["kind"] == "team"]
    st = app.until(lambda s: s.get("steward") is not None and notes(s["steward"]) and notes(s["steward"]) == notes(server()),
                   "应用的对话里有对话的回复", "open steward", "steward-page conversation")
    text, parts = notes(st["steward"])[0]
    c(parts["src"] == "回复" and parts["solo"] == chat and parts["open"] == "打开对话" and "回复：" in text and "全文在 Mac 上的对话里" in text,
      f"对话答完一轮，Janus 把它最后说的写成一条消息，能打开对话（{parts['head']}）")
    app.do("open steward", "steward-page conversation", "shot steward-chats-reply")
    c(drawn(app.picture("steward-chats-reply")), "应用：对话回复的卡片画出来了（steward-chats-reply.png）")
    pick = lambda a: a["teams"]["dispatched"]
    st = app.until(lambda s: s.get("steward") is not None and pick(s["steward"]) and pick(s["steward"]) == pick(server()),
                   "转交页列出开的对话", "open steward", "steward-page teams")
    listed = pick(st["steward"])[0]
    c(listed["solo"] == chat and listed["run"] is None and listed["to"] == d["to"], f"「最近转交的」列出这个对话（{listed['state']}）")
    app.do("open steward", "steward-page teams", "shot steward-chats-page")
    c(drawn(app.picture("steward-chats-page")), "应用：转交页画出来了（steward-chats-page.png）")

    # The person speaks in the chat: theirs from now on, nothing more comes back.
    ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "message", "member": "lead", "text": "我自己接着问"})
    wait(lambda: ctx.replied(chat, "我自己接着问"), "用户自己说的这一轮有回复", 60)
    time.sleep(2)
    c(len(notes(server())) == 1, "用户在对话里自己说了话，就算接手，这一轮不再写回管家的对话")

    # A folder the person chatted in may be named, another is refused; a draft declined in the app
    # opens no chat. (The stand-in agent answers as a chat in a folder under `chats/`.)
    folder = ctx.path("steward-chats", "chats", "notes")
    ctx.api("POST", "/api/chats", {"employee": m1, "project": folder})
    ask(ctx, "整理笔记里的待办", call("dispatch", {"goal": "整理待办", "employee": m1, "project": ctx.path("steward-chats", "elsewhere")}),
        call("dispatch", {"goal": "整理笔记里的待办", "employee": m1, "project": "notes"}))
    said = server()["messages"][-1]["text"]
    st = app.until(lambda s: s.get("steward") is not None and drafts(s["steward"]) and drafts(s["steward"]) == drafts(server()),
                   "应用的对话上方列出在项目里做的草稿", "open steward", "steward-page conversation")
    d = drafts(st["steward"])
    c("不能让对话在这个文件夹里做" in said and len(d) == 1 and os.path.realpath(d[0]["chat"]["project"]) == os.path.realpath(folder),
      f"管家只能让对话在用户开过对话的文件夹里做（写名字也行），别的文件夹被拒：草稿在 {d[0]['chat']['project']}")
    app.do(f"steward-decline-draft {d[0]['id']}")
    st = app.until(lambda s: s.get("steward") is not None and drafts(s["steward"]) == [] == drafts(server()), "应用里不派这份草稿", "open steward")
    c([r["id"] for r in chats()] == [chat], "在应用里不派：草稿在应用和服务端都没了，没有开新的对话")
