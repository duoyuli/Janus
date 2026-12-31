"""The steward's routines on Windows: what the person asks once and it does from then on, with a scripted steward."""

import os
import time

from app import drawn
from lib import wait
from scenarios import scenario
from stewarding import begin, call, set_up, tell


@scenario("steward-routines", menus=True)
def steward_routines(ctx, c):
    """管家的例行：交代一次，管家复述什么时候做、看什么、交什么，点「同意」才生效；收进符合的新内容后草稿进对话，点草稿的标题到那条例行；「例行」页能看历史和草稿全文、暂停、恢复、现在做一次、改成按时间、删除，删除先问；提议点「不要」就没了；浅色、深色和窄窗口"""
    server = begin(ctx, JANUS_STEWARD_TICK_MS="2000")
    set_up(ctx)
    folder = ctx.path("笔记")
    source = ctx.api("POST", "/api/steward/sources", {"kind": "folder", "path": folder})["id"]
    app = ctx.open()
    app.ready()
    routines = lambda s: s["steward"]["routines"]
    drafts = lambda s: [m for m in s["steward"]["messages"] if m["kind"] == "routine"]
    said = lambda s, text: any(text in t for t in s["texts"])

    def take_in(name, text):
        """A file dropped into the folder, collected and organized: a routine by items goes by what was read."""
        with open(os.path.join(folder, name), "w", encoding="utf-8") as f:
            f.write(text)
        ctx.api("POST", "/api/steward/collect", timeout=60)
        ctx.api("POST", "/api/steward/organize")
        wait(lambda: not (server.view()["wiki"]["status"] or {}).get("busy"), f"归纳完了 {name}", 60)

    st = app.until(lambda s: s["steward"] and "例行" in s["clickable"], "有「例行」这一页", "open steward")
    app.do("click 例行")
    st = app.until(lambda s: s["stewardTab"] == "routines" and routines(s)["empty"] in s["texts"], "还没有时写着怎么交代")
    app.do("appearance light", "shot steward-routines-none")

    # Proposed as understood; nothing is done before the person agrees.
    tell(app, call("propose_routine", {"name": "登录问题", "words": ["登录"], "sources": [source], "look": "提到登录的新内容", "deliver": "一份回复草稿"}))
    st = app.until(lambda s: routines(s)["proposals"] and not s["stewardWorking"] and said(s, "例行提议"), "管家提议了一条")
    p = routines(st)["proposals"][0]
    title = f"例行提议 {p['n']}：{p['name']}"
    c({"提到登录的新内容", "一份回复草稿"} <= set(st["texts"]) and said(st, p["when"]) and routines(st)["list"] == [], f"写着什么时候做、看什么、交什么，还没生效（{p['when']}）")
    app.do("shot steward-routine-proposal")
    take_in("没同意.md", "登录失败：没同意时收进来的")
    time.sleep(5)
    c(not drafts({"steward": server.view()}), "没同意时收进符合的内容，什么都没写")
    app.do(f"click 同意「{title}」")
    st = app.until(lambda s: routines(s)["list"] and not routines(s)["proposals"], "点「同意」后生效")
    name = routines(st)["list"][0]["name"]

    # What fits brings a draft into the conversation, which leads to its routine.
    take_in("午饭.md", "今天吃面")
    time.sleep(5)
    c(not drafts({"steward": server.view()}), "收进不符合的内容，什么都没写")
    take_in("新问题.md", "登录后白屏，请看一下")
    st = app.until(lambda s: drafts(s) and drafts(s)[0]["parts"]["title"] in s["clickable"], "草稿进了对话")
    draft = drafts(st)[0]
    c("例行草稿" in draft["text"] and st["steward"]["projects"]["drafts"] == [] and st["steward"]["projects"]["dispatched"] == [], "只有草稿，没有派活")
    app.do("steward-tab today", f"click {draft['parts']['title']}")
    st = app.until(lambda s: s["stewardTab"] == "routines" and f"收起「{name}」" in s["clickable"] and "做过的" in s["texts"], "点草稿的标题，到那条例行")
    app.do("shot steward-routine", "appearance dark", "shot steward-routine-dark", "appearance light")

    # Paused, nothing is done by itself; doing it now still is.
    more = f"click {name}的更多操作"
    app.do(more, "click 暂停")
    st = app.until(lambda s: routines(s)["list"][0]["state"] == "paused" and said(s, "已暂停"), "暂停了")
    take_in("暂停时.md", "登录又坏了")
    time.sleep(5)
    c(len(drafts({"steward": server.view()})) == 1, "暂停后收进符合的内容也不做")
    app.do(f"click 现在做一次「{name}」")
    app.until(lambda s: len(drafts(s)) == 2 and said(s, "你点的"), "「现在做一次」写了第二份，历史里写着是你点的")
    app.do(more, "click 恢复例行")
    app.until(lambda s: routines(s)["list"][0]["state"] == "active", "恢复了")

    # Changed in its form, to be done by the clock.
    app.do(more, "click 修改…")
    st = app.until(lambda s: (s["sheet"] or "").startswith("routine:") and "保存" in s["clickable"], "打开表单")
    app.do("shot steward-routine-form", "fill 名字 ")
    c("保存" not in app.do()["clickable"], "名字空着时不能保存")
    app.do("fill 名字 周报", "click 按时间")
    app.until(lambda s: said(s, "接下来") and "保存" in s["clickable"], "写着接下来什么时候做")
    app.do("shot steward-routine-clock", "click 保存")
    st = app.until(lambda s: s["sheet"] is None and routines(s)["list"][0]["name"] == "周报", "存下了")
    r = server.view()["routines"]["list"][0]
    c(r["trigger"]["kind"] == "schedule" and (r["next"] or "").startswith("下次"), f"服务端按时间做，写着下次什么时候（{r['when']}，{r['next']}）")

    # A proposal turned down, and the routine deleted.
    tell(app, call("propose_routine", {"name": "日报", "cron": "0 18 * * *", "look": "今天的事", "deliver": "日报"}))
    st = app.until(lambda s: routines(s)["proposals"] and not s["stewardWorking"], "又提议了一条")
    p = routines(st)["proposals"][0]
    app.do(f"click 不要「例行提议 {p['n']}：{p['name']}」")
    app.until(lambda s: not routines(s)["proposals"], "点「不要」，提议没了")
    more = "click 周报的更多操作"
    st = app.do("answer no", more, "click 删除")
    c(st["asked"]["title"] == "删除例行「周报」？" and len(server.view()["routines"]["list"]) == 1, "删除之前先问")
    app.do("size 1024x768", "steward-tab routines", "shot steward-routines-narrow", "size 1100x720")
    app.do("answer yes", more, "click 删除")
    st = app.until(lambda s: not routines(s)["list"], "删掉了")
    c(len(drafts(st)) == 2, "写过的草稿还在对话里")
    shots = ("steward-routines-none", "steward-routine-proposal", "steward-routine", "steward-routine-dark", "steward-routine-form", "steward-routine-clock", "steward-routines-narrow")
    c(all(drawn(app.picture(p)) for p in shots), "每一处都画出来了（" + "、".join(f"{p}.png" for p in shots) + "）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")
