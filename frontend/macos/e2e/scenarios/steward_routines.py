"""What the person asks the steward once and it does from then on: a proposal they agree to, a
draft when something that fits comes in, all on the briefs page beside the daily brief: pausing,
changing, writing now and deleting it, and one that failed, with the stand-in sidecar."""

import os
import time

from lib import wait
from scenarios import scenario
from scenarios.steward import ask, call, press, same_view, shot
from stand_in_steward import stand_in_sidecar


@scenario("steward-routines", own=True, budget=90)
def steward_routines(ctx, c):
    """管家的简报页：在对话里交代一份要定期写的，管家复述什么时候写、看什么、写成什么，在左边排最前「等你同意」，同意才生效；收进符合的新内容后自己起草，草稿进对话，不符合的不写；写好的一份标着「新」，看过就没了；没写成的左边看得出来，右边写着原因和什么时候再写；正在写的时候换到别的一份，也看得到它在写；能暂停、恢复、修改、现在写一份和删除，暂停时收进符合的内容不写；宽的时候两列，窄的时候是一个选择框；太密的时间表、没选来源也没写关键词的都存不进去；应用显示的和服务端一致"""
    with ctx.private("steward-routines", **ctx.short_waits) as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    routines = lambda: server()["routines"]
    row = lambda n: next((r for r in routines()["list"] if r["n"] == n), None)
    line = lambda n: next(r for r in server()["briefRows"] if r["n"] == n)
    drafts = lambda: [m for m in server()["messages"] if m["kind"] == "routine"]
    written = lambda n, pick="": ctx.api("GET", f"/api/steward/routines/{n}/drafts?lang=zh{pick}")
    page = lambda a: (a["briefRows"], a["routines"])
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-routine-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    folder = ctx.path("steward-routines", "notes")

    def drop(name, text):
        with open(os.path.join(folder, name), "w") as f:
            f.write(text)

    def take_in():
        """What was dropped is collected and organized: a routine by items goes by what was read."""
        ctx.api("POST", "/api/steward/collect", timeout=60)
        ctx.api("POST", "/api/steward/organize")
        wait(lambda: not (server()["wiki"]["status"] or {}).get("busy"), "归纳完了", 60)

    def checked():
        """The service has looked twice more for what is due (its minute is 2 seconds here)."""
        time.sleep(5)

    drop("旧的.md", "登录页去年就这样")
    src = ctx.api("POST", "/api/steward/sources", {"kind": "folder", "path": folder})["id"]
    take_in()
    st = same_view(ctx, "只有每日简报时，应用和服务端一致", page, "open steward", "steward-tab briefs")
    c([r["kind"] for r in st["steward"]["briefRows"]] == ["daily"] and len(routines()["add"]["examples"]) >= 2, "没交代过时，左边只有每日简报，「再加一份」有例子")
    if app:
        st = app.do("steward-brief-add")
        c(st["stewardBriefPick"] == "add", "应用：「再加一份」告诉你在对话里说一句（steward-brief-add.png）")
        shot(ctx, c, "steward-brief-add", "应用：说明和例子画出来了（steward-brief-add.png）")

    # Asked in the conversation: proposed as understood, and nothing is done before the person agrees.
    ask(ctx, call("propose_routine", {"name": "登录问题", "words": ["登录"], "sources": [src], "look": "提到登录的新内容", "deliver": "一份回复草稿"}))
    p = routines()["proposals"]
    c(len(p) == 1 and p[0]["look"] == "提到登录的新内容" and p[0]["deliver"] == "一份回复草稿" and "登录" in p[0]["when"],
      f"管家复述什么时候写、看什么、写成什么，等你同意（{p}）")
    n = p[0]["n"]
    c(routines()["list"] == [] and server()["waiting"] >= 1, "同意之前没有生效，「等你确认」里算上了它")
    c((line(n)["kind"], line(n)["line"]) == ("proposal", "等你同意"), "左边写着「等你同意」")
    same_view(ctx, "应用里的提议和服务端一致", page, "open steward", f"steward-routine {n} open")
    shot(ctx, c, "steward-routine-proposal", "应用：提议写着三样，能同意或不要（steward-routine-proposal.png）")
    drop("没同意时.md", "登录失败：没同意时收进来的")
    take_in()
    checked()
    c(drafts() == [], "没同意时收进符合的内容，什么都没写")
    st = press(ctx, f"steward-routine {n} agree", "POST", f"/api/steward/routines/{n}/agree")
    c(row(n) and row(n)["state"] == "active" and routines()["proposals"] == [], "点「同意」后生效")
    if app:
        c(st["stewardBriefPick"] == n, "应用：同意后还在这一份")

    # What fits brings a draft; what does not brings nothing. New until the person looks at it.
    if app:
        app.do("steward-tab today")
    drop("午饭.md", "今天吃面")
    take_in()
    checked()
    c(drafts() == [] and written(n) == {"days": [], "draft": None}, "收进不符合的内容：不唤醒，也不写")
    drop("新问题.md", "登录后白屏，请看一下")
    take_in()
    got = wait(drafts, "收进符合的内容后有了草稿", 60)
    c(len(got) == 1 and got[0]["parts"] == {**got[0]["parts"], "routine": n, "title": "登录问题"} and "例行" not in got[0]["text"],
      f"草稿作为一条消息放进对话，写着是哪一份（{got[0]['parts']}）")
    c(server()["projects"]["drafts"] == [] and server()["projects"]["dispatched"] == [], "只有草稿，没有派活")
    had = written(n)
    c([d["id"] for d in had["days"]] == [got[0]["id"]] and had["draft"]["text"].startswith("草稿：") and "也放进了对话" in had["draft"]["meta"] and "因为收到" in had["draft"]["meta"],
      f"简报页有这一份的全文，写着因为什么写的（{had}）")
    c(line(n)["fresh"] is True, "没看过的标着「新」")
    press(ctx, f"steward-routine {n} open", "POST", f"/api/steward/briefs/{got[0]['id']}/seen")
    st = same_view(ctx, "看过后「新」没了，应用和服务端一致", page, want=lambda v: not next(r for r in v[0] if r["n"] == n)["fresh"])
    if app:
        c(st["stewardTab"] == "briefs" and st["stewardBriefPick"] == n and {**st["stewardRoutineDrafts"], "of": None} == {**had, "of": None}, "应用：打开的就是这一份")
    shot(ctx, c, "steward-routine-open", "应用：一份的最近几天和正文都在（steward-routine-open.png）")
    # The service goes away and comes back: the one open stays open with what it wrote.
    if app:
        kept = lambda s: s["stewardBriefPick"] == n and {**s["stewardRoutineDrafts"], "of": None} == {**had, "of": None}  # noqa: E731
        ctx.server.stop()
        st = app.until(lambda s: s["serviceLost"], "应用知道服务断开了", timeout=30)
        c(kept(st), f"应用：服务停着时，还开着这一份，写过的还在（{st['stewardRoutineDrafts']}）")
        ctx.server.start()
        st = app.until(lambda s: not s["serviceLost"] and kept(s), "服务回来后，还开着这一份", timeout=60)
        c(st["stewardTab"] == "briefs" and st["problems"] == [], f"应用：服务重启后还在简报页，没有报错（{st['problems']}）")
    # A narrow window: every tab shows, and the list is one choice; with the page to itself, two columns.
    for language, end in (("zh-Hans", ""), ("en", "-en")):
        name = f"steward-tabs-narrow{end}"
        shot(ctx, c, name, f"应用：窄窗口里六个页签都看得到（{name}.png）", f"guide-language {language}", "steward-tab today", "size 1100x720", "steward-tab activity")
        shot(ctx, c, f"steward-briefs-narrow{end}", f"应用：窄的简报页左列变成选择框（steward-briefs-narrow{end}.png）", "steward-tab briefs")
        if app and not end:
            shot(ctx, c, "steward-briefs-chooser", "应用：选择框点开是同一个列表（steward-briefs-chooser.png）", "click 看哪一份")
            c(app.do("click 每日简报")["stewardBriefPick"] == "daily", "应用：在选择框里换到每日简报")
            app.do(f"steward-routine {n} open")
        shot(ctx, c, f"steward-briefs-wide{end}", f"应用：铺满时简报页是两列（steward-briefs-wide{end}.png）", "size 1320x860", "steward-full")
        if app:
            app.do("steward-full")
    press(ctx, ["guide-language zh-Hans", "steward-tab briefs"], "GET", "/api/steward")

    # Paused, nothing is written; writing one now still works, and shows though an earlier one was picked.
    press(ctx, f"steward-routine {n} pause", "POST", f"/api/steward/routines/{n}/pause")
    drop("暂停时.md", "登录又坏了")
    take_in()
    checked()
    c(row(n)["state"] == "paused" and len(drafts()) == 1 and len(written(n)["days"]) == 1, "暂停后收进符合的内容也不写")
    c(line(n)["on"] is False and line(n)["line"].endswith("已暂停"), f"左边写着「已暂停」（{line(n)['line']}）")
    if app:
        app.do(f"steward-routine {n} open {got[0]['id']}")
    press(ctx, f"steward-routine {n} run", "POST", f"/api/steward/routines/{n}/run")
    wait(lambda: len(drafts()) == 2, "「现在写一份」写了第二份", 60)
    now = written(n)
    if app:
        app.until(lambda s: s["stewardRoutineDrafts"]["draft"]["id"] == now["draft"]["id"], "应用：之前点开过旧的一份，写完后显示新的", timeout=30)
        c(True, "应用：之前点开过旧的一份，写完后显示新的")
    c("你让它写的" in now["draft"]["meta"] and len(now["days"]) == 2, f"写着这一份是你让它写的（{now['draft']['meta']}）")
    c(written(n, f"&draft={got[0]['id']}")["draft"]["id"] == got[0]["id"], "点前一天看得到前一份")
    press(ctx, f"steward-routine {n} resume", "POST", f"/api/steward/routines/{n}/resume")

    # Changed by the person, it holds at once; what would ask the model too often, or for everything, is refused.
    kept = {k: row(n)[k] for k in ("name", "trigger", "look", "deliver")}
    weekly = {"kind": "schedule", "cron": "0 17 * * 5"}
    press(ctx, f'steward-routine-save {n} {{"name": "周报", "trigger": {{"kind": "schedule", "cron": "0 17 * * 5"}}}}',
          "PUT", f"/api/steward/routines/{n}", {**kept, "name": "周报", "trigger": weekly})
    r = row(n)
    c(r["name"] == "周报" and "周五" in r["when"] and (r["next"] or "").startswith("下次"), f"改成每周五后立即生效，写着下次什么时候（{r['when']}，{r['next']}）")
    for bad, why in (({"kind": "schedule", "cron": "* * * * *"}, "每分钟一次"), ({"kind": "items", "sources": [], "words": []}, "没选来源也没写关键词")):
        c(ctx.api_error("PUT", f"/api/steward/routines/{n}", {**kept, "trigger": bad})[0] == 400, f"{why}：存不进去")
    c(row(n)["trigger"] == weekly, "存不进去时，原来的不变")
    if app:
        st = app.do(f"steward-routine {n} edit", "shot steward-routine-form")
        c(st["sheet"] == f"routine:{n}", "应用：「修改…」打开表单（steward-routine-form.png）")
        app.do("close-sheet", "guide-language en", f"steward-routine {n} edit", "shot steward-routine-form-en", "close-sheet", "guide-language zh-Hans")

    # One that takes a while, then one that fails: the list tells both with another one open.
    go = os.path.join(ctx.path("steward-routines"), "go")
    change = lambda look: ctx.api("PUT", f"/api/steward/routines/{n}", {**kept, "name": "周报", "trigger": weekly, "look": look})  # noqa: E731
    change(f"这周的事\nwait {go}\n" + call("write_draft", {"text": "等到了才写完"}))
    press(ctx, f"steward-routine {n} run", "POST", f"/api/steward/routines/{n}/run")
    wait(lambda: line(n)["line"] == "正在写…", "左边写着「正在写…」", 30)
    c(line(n)["canWrite"] is False, "正在写时不能再点「现在写一份」")
    if app:
        shot(ctx, c, "steward-routine-writing", "应用：正在写的这一份（steward-routine-writing.png）", f"steward-routine {n} open")
        st = app.do("steward-brief latest")
        c(st["stewardBriefPick"] == "daily", "应用：写着的时候能换到每日简报")
        same_view(ctx, "应用：换开之后，左边还写着它在写", page, want=lambda v: next(r for r in v[0] if r["n"] == n)["note"]["busy"])
    open(go, "w").close()
    wait(lambda: len(drafts()) == 3, "写完了", 60)
    c(written(n)["draft"]["text"] == "等到了才写完" and line(n)["fresh"] is True, "写完后是最新的一份，没打开过就标着「新」")
    change("这周的事\nfail 连不上模型")
    press(ctx, f"steward-routine {n} run", "POST", f"/api/steward/routines/{n}/run")
    bad = wait(lambda: line(n)["failed"] and line(n), "左边看得出没写成", 60)
    c(bad["line"].startswith("上次没写成 · ") and bad["note"]["ok"] is False and bad["note"]["text"].startswith("上次没写成："),
      f"左边写着「上次没写成」，右边写着原因和怎么再写（{bad['line']}；{bad['note']['text']}）")
    c(len(written(n)["days"]) == 3, "没写成的不占一天，写过的还能看")
    same_view(ctx, "没写成时，应用和服务端一致", page, "open steward", f"steward-routine {n} open", want=lambda v: next(r for r in v[0] if r["n"] == n)["failed"])
    shot(ctx, c, "steward-routine-failed", "应用：没写成的原因在正文上面（steward-routine-failed.png）")

    # A proposal can be turned down, and one deleted.
    ask(ctx, call("propose_routine", {"name": "日报", "cron": "0 18 * * *", "look": "今天的事", "deliver": "日报"}))
    other = routines()["proposals"][0]["n"]
    c([r["n"] for r in server()["briefRows"]] == [None, other, n], "等你同意的排在写着的前面")
    press(ctx, f"steward-routine {other} decline", "POST", f"/api/steward/routines/{other}/decline")
    c(routines()["proposals"] == [] and row(other) is None, "点「不要」后提议没了，也没有生效")
    press(ctx, f"steward-routine {n} open", "GET", "/api/steward")
    st = press(ctx, f"steward-routine {n} delete", "POST", f"/api/steward/routines/{n}/delete")
    c(routines()["list"] == [] and len(server()["briefRows"]) == 1 and len(drafts()) == 3, "删除后不在简报页，写过的草稿还在对话里")
    if app:
        st = app.until(lambda s: s["stewardBriefPick"] == "daily", "应用：删掉开着的一份后，回到每日简报")
        c(st["problems"] == [], f"应用：没有报错（{st['problems']}）")
    c(ctx.api_error("POST", f"/api/steward/routines/{n}/run")[0] >= 400, "删掉的不能再写")
    c(ctx.api_error("GET", f"/api/steward/routines/{n}/drafts")[0] == 404, "删掉的看不到写过的")
