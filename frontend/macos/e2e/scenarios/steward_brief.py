"""The daily brief at its time: written when something is new since the last one, and left out, without the
model, when nothing is. With the stand-in sidecar (backend/testdata/fake_pi.py), on servers of their own."""

import os
import sqlite3
import threading
import time

from lib import wait
from scenarios import scenario
from scenarios.hub_asks import desk_team
from scenarios.steward import ask, call, same_view, shot
from stand_in_steward import stand_in_sidecar


@scenario("steward-brief", own=True, budget=60)
def steward_brief(ctx, c):
    """到了写简报的时间而没有新情况时，不叫模型，也没有简报，简报页的「每日简报」写着今天几点看过了、没有新情况；重新启动后不再看，当天有了新情况也不补写；点「现在写一份」照写，那句话就没了。另一台上有一个对话刚答完，到点照写，模型收到了是哪个对话；再写一份，写的时候又有一个对话答完，这份里没有它，第二天照写，模型只收到后一个对话"""
    with ctx.private("steward-brief", **ctx.short_waits) as quiet:
        nothing_new(quiet, c)
    with ctx.private("steward-brief-news", **ctx.short_waits) as busy:
        something_new(busy, c)


def set_up(ctx):
    stand_in_sidecar(ctx.home, ctx.python)
    settings = {"api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in", "key": "sk-e2e-not-a-key", "briefAt": "00:00"}
    ctx.api("PUT", "/api/steward/settings", {**settings, "briefOn": False})
    ctx.api("POST", "/api/steward/consent", {"agree": True})


def nothing_new(ctx, c):
    set_up(ctx)
    view = lambda l="zh": ctx.api("GET", f"/api/steward?lang={l}")
    note = lambda l="zh": view(l)["briefRows"][0]["note"]
    woken = lambda: os.path.exists(os.path.join(ctx.home, "tmp", "steward", "start.json"))
    ctx.api("PUT", "/api/steward/settings", {"briefOn": True})
    wait(lambda: (note() or {}).get("text", "").endswith("看过了，没有新情况"), "到点看过了", 30)
    c(note()["text"].startswith("今天 ") and note()["ok"] and not note()["busy"], f"简报页写着今天看过了（{note()['text']}）")
    c(note("en")["text"].endswith(": nothing new"), f"英文也写着（{note('en')['text']}）")
    c(not woken() and view()["briefs"] == [] and view()["messages"] == [], "没叫模型，没有简报，对话里也没有消息")
    same_view(ctx, "应用：「每日简报」写着看过了，没有新情况", lambda a: (a["briefRows"], a["briefs"]), "open steward", "steward-tab briefs")
    shot(ctx, c, "steward-brief-nothing", "应用：没有新情况的那天画出来了（steward-brief-nothing.png）")

    before = note()["text"]
    ctx.server.stop()
    ctx.server.start()
    if ctx.app:
        ctx.app.ready()
    ask(ctx, call("add_follow_up", {"text": "回复老王"}))
    time.sleep(5)  # The service has looked twice more for what is due (its minute is 2 seconds here).
    c(note()["text"] == before and view()["briefs"] == [], "重新启动、有了新情况，当天都不再写")
    ctx.api("POST", "/api/steward/brief", timeout=60)
    c(len(view()["briefs"]) == 1 and note() is None, "自己点「现在写一份」照写，那句话没了")


def something_new(ctx, c):
    set_up(ctx)
    view = lambda: ctx.api("GET", "/api/steward?lang=zh")
    t, _, project = desk_team(ctx, "steward-brief")
    chat = ctx.run(ctx.api("POST", "/api/start", {"who": {"agent": t.agent()}, "project": project, "text": "看看发布清单还差什么"})["id"])
    wait(lambda: [e for e in chat.has("member.status") if e["data"].get("note") == "turn_over"], "对话答完了", 60)
    ctx.api("PUT", "/api/steward/settings", {"briefOn": True})
    wait(lambda: len(view()["briefs"]) == 1, "有新情况，到点写了", 30)
    with open(os.path.join(ctx.home, "tmp", "steward", "start.json")) as f:
        given = f.read()
    c(chat.id in given and "看看发布清单还差什么" in given, "请它写的时候给了刚答完的那个对话")
    c(view()["briefRows"][0]["note"] is None, "有简报的那天不写没有新情况")
    meanwhile(ctx, c, t, project, chat)


def meanwhile(ctx, c, t, project, told):
    """What comes to something while a brief is written is in the next day's."""
    view = lambda: ctx.api("GET", "/api/steward?lang=zh")
    tmp = os.path.join(ctx.home, "tmp", "steward")
    first, go = view()["briefs"][0]["id"], os.path.join(ctx.path("meanwhile"), "go")
    # The agent is at a message when the brief is asked for: gathered then, it is written once that is done.
    ctx.api("POST", "/api/steward/messages", {"text": f"wait {go}"})
    wait(lambda: view()["working"], "它在答一句话", 30)
    asked = threading.Thread(target=lambda: ctx.api("POST", "/api/steward/brief", timeout=60), daemon=True)
    asked.start()
    wait(lambda: os.path.exists(os.path.join(tmp, "steered")), "请它写了", 30)
    late = ctx.run(ctx.api("POST", "/api/start", {"who": {"agent": t.agent()}, "project": project, "text": "写的时候才问的"})["id"])
    wait(lambda: [e for e in late.has("member.status") if e["data"].get("note") == "turn_over"], "写的时候又答完一个对话", 60)
    with open(go, "w"):
        pass
    asked.join(60)
    with open(os.path.join(tmp, "start.json")) as f:
        given = f.read()
    c(view()["briefs"][0]["id"] != first and told.id in given and late.id not in given, "再写的这份替换了前一份，材料里没有写的时候才答完的")

    ctx.server.stop()
    a_day_later(os.path.join(ctx.home, "data", "janus.db"))
    os.remove(os.path.join(tmp, "start.json"))
    ctx.server.start()
    wait(lambda: len(view()["briefs"]) == 2, "第二天照写", 30)
    with open(os.path.join(tmp, "start.json")) as f:
        given = f.read()
    c(late.id in given and told.id not in given, "第二天的材料里有它，没有上一份说过的那个")


def a_day_later(db):
    """All on record in `db` happened a day before it did."""
    day = 24 * 3600 * 1000
    with sqlite3.connect(db) as con:
        for table, at in (("steward_messages", "at"), ("steward_activity", "at"), ("events", "ts")):
            con.execute(f"UPDATE {table} SET {at} = {at} - {day}")
        con.execute(f"UPDATE steward_activity SET data = json_set(data, '$.slot', data ->> '$.slot' - {day}) WHERE kind = 'tried'")
    con.close()
