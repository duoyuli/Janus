"""What the person asks the steward once and it does from then on: a proposal they agree to, a
draft when something that fits comes in, and pausing, changing, doing now and deleting it, with
the stand-in sidecar."""

import os
import time

from lib import wait
from scenarios import scenario
from scenarios.steward import ask, call, press, same_view, shot
from stand_in_steward import stand_in_sidecar


@scenario("steward-routines", own=True, budget=75)
def steward_routines(ctx, c):
    """管家的例行：在对话里交代一次，管家复述什么时候做、看什么、交什么，同意才生效；收进符合的新内容后自己起草，草稿进对话，不符合的不写；「例行」页看得到什么时候做、上次做出了什么和草稿全文，能暂停、恢复、修改、现在做一次和删除；暂停时收进符合的内容不做；太密的时间表、没选来源也没写关键词的都存不进去；应用显示的和服务端一致"""
    with ctx.private("steward-routines", **ctx.short_waits) as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    routines = lambda: server()["routines"]
    row = lambda n: next((r for r in routines()["list"] if r["n"] == n), None)
    drafts = lambda: [m for m in server()["messages"] if m["kind"] == "routine"]
    history = lambda n: ctx.api("GET", f"/api/steward/routines/{n}/runs?lang=zh")["runs"]
    ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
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
    c(routines()["list"] == [] and "还没有例行" in routines()["empty"], "没交代过时，「例行」页写着怎么交代")

    # Asked in the conversation: proposed as understood, and nothing is done before the person agrees.
    ask(ctx, call("propose_routine", {"name": "登录问题", "words": ["登录"], "sources": [src], "look": "提到登录的新内容", "deliver": "一份回复草稿"}))
    p = routines()["proposals"]
    c(len(p) == 1 and p[0]["look"] == "提到登录的新内容" and p[0]["deliver"] == "一份回复草稿" and "登录" in p[0]["when"],
      f"管家复述什么时候做、看什么、交什么，等你同意（{p}）")
    n = p[0]["n"]
    c(routines()["list"] == [] and server()["waiting"] >= 1, "同意之前没有生效，「等你确认」里算上了它")
    same_view(ctx, "应用里的提议和服务端一致", lambda a: a["routines"], "open steward", "steward-tab routines")
    shot(ctx, c, "steward-routine-proposal", "应用：提议写着三样，能同意或不要（steward-routine-proposal.png）")
    drop("没同意时.md", "登录失败：没同意时收进来的")
    take_in()
    checked()
    c(drafts() == [], "没同意时收进符合的内容，什么都没写")
    press(ctx, f"steward-routine {n} agree", "POST", f"/api/steward/routines/{n}/agree")
    c(row(n) and row(n)["state"] == "active" and routines()["proposals"] == [], "点「同意」后生效")

    # What fits brings a draft; what does not brings nothing.
    drop("午饭.md", "今天吃面")
    take_in()
    checked()
    c(drafts() == [] and history(n) == [], "收进不符合的内容：不唤醒，也不写")
    drop("新问题.md", "登录后白屏，请看一下")
    take_in()
    got = wait(drafts, "收进符合的内容后有了草稿", 60)
    c(len(got) == 1 and "例行草稿" in got[0]["text"] and got[0]["parts"]["routine"] == n, f"草稿作为一条消息放进对话（{got[0]['text'][:80]}）")
    c(server()["projects"]["drafts"] == [] and server()["projects"]["dispatched"] == [], "只有草稿，没有派活")
    runs = history(n)
    c(len(runs) == 1 and runs[0]["how"] == "自动" and runs[0]["draft"] == got[0]["text"], f"历史里有这一次和草稿全文（{runs}）")
    st = same_view(ctx, "应用的「例行」页和服务端一致", lambda a: a["routines"], "open steward", f"steward-routine {n} open")
    c("上次" in next(r for r in st["steward"]["routines"]["list"] if r["n"] == n)["last"]["text"], "页面写着上次什么时候做、做出了什么")
    shot(ctx, c, "steward-routine-open", "应用：展开一条例行，看什么、交什么和做过的都在（steward-routine-open.png）")
    # The service goes away and comes back: the routine stays open with its history.
    if ctx.app:
        kept = lambda s: [r["id"] for r in s["stewardRoutinesOpen"].get(str(n)) or []] == [r["id"] for r in runs]  # noqa: E731
        ctx.server.stop()
        st = ctx.app.until(lambda s: s["serviceLost"], "应用知道服务断开了", timeout=30)
        c(kept(st), f"应用：服务停着时，展开的例行没有收起，历史还在（{st['stewardRoutinesOpen']}）")
        ctx.server.start()
        st = ctx.app.until(lambda s: not s["serviceLost"] and kept(s), "服务回来后，展开的例行和历史还在", timeout=60)
        c(st["stewardTab"] == "routines" and st["problems"] == [], f"应用：服务重启后还在「例行」页，没有报错（{st['problems']}）")
    # A narrow window: every tab shows, on a second row where the words are longer.
    for language, end in (("zh-Hans", ""), ("en", "-en")):
        name = f"steward-tabs-narrow{end}"
        shot(ctx, c, name, f"应用：窄窗口里七个页签都看得到（{name}.png）", f"guide-language {language}", "steward-tab today", "size 1100x720", "steward-tab activity")
    press(ctx, ["guide-language zh-Hans", "size 1320x860", "steward-tab routines"], "GET", "/api/steward")

    # Paused, nothing is done; doing it now still works.
    press(ctx, f"steward-routine {n} pause", "POST", f"/api/steward/routines/{n}/pause")
    drop("暂停时.md", "登录又坏了")
    take_in()
    checked()
    c(row(n)["state"] == "paused" and len(drafts()) == 1 and len(history(n)) == 1, "暂停后收进符合的内容也不做")
    press(ctx, f"steward-routine {n} run", "POST", f"/api/steward/routines/{n}/run")
    wait(lambda: len(drafts()) == 2, "「现在做一次」写了第二份", 60)
    c(history(n)[0]["how"] == "你点的", "历史里写着这次是你点的")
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

    # A proposal can be turned down, and a routine deleted.
    ask(ctx, call("propose_routine", {"name": "日报", "cron": "0 18 * * *", "look": "今天的事", "deliver": "日报"}))
    other = routines()["proposals"][0]["n"]
    press(ctx, f"steward-routine {other} decline", "POST", f"/api/steward/routines/{other}/decline")
    c(routines()["proposals"] == [] and row(other) is None, "点「不要」后提议没了，也没有生效")
    press(ctx, f"steward-routine {n} delete", "POST", f"/api/steward/routines/{n}/delete")
    c(routines()["list"] == [] and len(drafts()) == 2, "删除后不在「例行」页，写过的草稿还在对话里")
    c(ctx.api_error("POST", f"/api/steward/routines/{n}/run")[0] >= 400, "删掉的不能再做")
