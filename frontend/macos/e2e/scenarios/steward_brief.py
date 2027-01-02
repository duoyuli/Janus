"""The daily brief at its time: written when something is new since the last one, and left out, without the
model, when nothing is. With the stand-in sidecar (backend/testdata/fake_pi.py), on servers of their own."""

import os
import time

from lib import wait
from scenarios import scenario
from scenarios.hub_asks import desk_team
from scenarios.steward import ask, call, same_view, shot
from stand_in_steward import stand_in_sidecar


@scenario("steward-brief", own=True, budget=60)
def steward_brief(ctx, c):
    """到了写简报的时间而没有新情况时，不叫模型，也没有简报，简报页的「每日简报」写着今天几点看过了、没有新情况；重新启动后不再看，当天有了新情况也不补写；点「现在写一份」照写，那句话就没了。另一台上有一个对话刚答完，到点照写，模型收到了是哪个对话"""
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
