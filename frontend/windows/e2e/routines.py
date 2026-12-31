"""What the person asks the steward to write from then on, among its briefs on Windows, with a scripted steward."""

import os
import time

from app import drawn
from lib import wait
from scenarios import scenario
from stewarding import HINT, begin, call, set_up, tell


@scenario("steward-routines")
def steward_routines(ctx, c):
    """简报页里你另外让管家定期写的：「再加一份」把光标放进输入框；管家提议的排在左边最前，写着等你同意，点「同意」才生效；收进符合的新内容后草稿进对话，简报页标「新」，点名字到那一份，看过就不标；关掉开关就是暂停，暂停时也能现在写一份；改时间、改已有的那份的提议同意后转到那一份；提议点「不要」、一份删掉后回到每日简报，删除先问；两列和窄面板，浅色、深色、英文"""
    server = begin(ctx, JANUS_STEWARD_TICK_MS="2000")
    set_up(ctx)
    folder = ctx.path("笔记")
    source = ctx.api("POST", "/api/steward/sources", {"kind": "folder", "path": folder})["id"]
    app = ctx.open()
    opened_at = time.monotonic()
    app.ready()
    listed = lambda s: s["steward"]["briefRows"]
    row = lambda s, name: next((r for r in listed(s) if r["name"] == name), {})
    shown = lambda s: s["stewardBrief"]["name"]
    drafts = lambda s: [m for m in s["steward"]["messages"] if m["kind"] == "routine"]
    said = lambda s, text: any(text in t for t in s["texts"])

    def take_in(name, text):
        """A file dropped into the folder, collected and organized: one by items goes by what was read."""
        with open(os.path.join(folder, name), "w", encoding="utf-8") as f:
            f.write(text)
        ctx.api("POST", "/api/steward/collect", timeout=60)
        ctx.api("POST", "/api/steward/organize")
        wait(lambda: not (server.view()["wiki"]["status"] or {}).get("busy"), f"归纳完了 {name}", 60)

    # Two columns once the panel has the page, and how to have one more.
    app.until(lambda s: s["steward"] and "简报" in s["clickable"], "管家页", "open steward")
    app.do("appearance light", "click 简报", "front")
    app.do("steward-full")
    st = app.until(lambda s: "再加一份" in s["clickable"] and "看哪一份" not in s["clickable"], "铺满时左边列着每一份")
    c(shown(st) == "每日简报" and {"每日简报", "你另外让它写的"} <= set(st["texts"]) and "例行" not in st["clickable"], "先是每日简报，没有「例行」这一页")
    app.do("shot steward-briefs-empty")
    app.do("click 再加一份")
    st = app.until(lambda s: s["focused"] == HINT, "点「再加一份」，光标在对话的输入框里")
    add = st["steward"]["routines"]["add"]
    c(not st["stewardPanelFull"] and {add["title"], add["note"]} <= set(st["texts"]) and set(add["examples"]) <= set(st["clickable"]), f"对话旁边说明怎么说，给了例子（{add['examples']}）")
    app.do("shot steward-briefs-more")
    st = app.do(f"click {add['examples'][0]}")
    c(st["stewardDraft"] == add["examples"][0], "点例子放进输入框")
    app.do("steward-draft ")

    # Proposed as understood; nothing is written before the person agrees.
    asked = "登录问题的回复草稿"
    tell(app, call("propose_routine", {"name": asked, "words": ["登录"], "sources": [source], "look": "提到登录的新内容", "deliver": "一份回复草稿"}))
    app.until(lambda s: row(s, asked).get("kind") == "proposal" and not s["stewardWorking"] and f"同意「{asked}」" in s["clickable"], "管家提议了一份，对话里能同意")
    time.sleep(max(0, opened_at + 12 - time.monotonic()))
    app.do("click 看哪一份")
    app.until(lambda s: "再加一份" in s["clickable"], "窄面板里列表在顶上的选择框里")
    app.do("shot-screen steward-briefs-pick")
    app.do(f"click {asked}")
    st = app.until(lambda s: shown(s) == asked and "再加一份" not in s["clickable"], "选了提议的那一份，列表收起")
    c({"提到登录的新内容", "一份回复草稿"} <= set(st["texts"]) and said(st, "管家提议的，你同意才开始") and said(st, st["steward"]["routines"]["proposals"][0]["when"]), "写着什么时候写、看什么、写成什么")
    app.do("shot steward-brief-proposal-narrow", "steward-full")
    st = app.do("shot steward-brief-proposal")
    c(st["texts"].count(asked) == 2, "铺满后左边一行、右边标题都写着它的名字")
    app.do("steward-full")
    take_in("没同意.md", "登录失败：没同意时收进来的")
    time.sleep(5)
    c(not drafts({"steward": server.view()}), "没同意时收进符合的内容，什么都没写")
    app.do(f"click 同意「{asked}」")
    st = app.until(lambda s: row(s, asked).get("kind") == "routine" and "现在写一份" in s["clickable"], "点「同意」后生效，还在那一份")
    c(shown(st) == asked and row(st, asked)["note"]["text"] in st["texts"] and st["stewardBrief"]["drafts"]["draft"] is None, f"还没写过，写着什么时候写（{row(st, asked)['note']['text']}）")

    # What fits brings a draft into the conversation, new in the list until it is looked at.
    app.do("steward-tab today")
    take_in("午饭.md", "今天吃面")
    time.sleep(5)
    c(not drafts({"steward": server.view()}), "收进不符合的内容，什么都没写")
    take_in("新问题.md", "登录后白屏，请看一下")
    name = lambda m: f"{m['parts']['when']} · {asked}"
    st = app.until(lambda s: drafts(s) and name(drafts(s)[0]) in s["clickable"], "草稿进了对话，写着什么时候写的、是哪一份")
    first = drafts(st)[0]
    c(st["steward"]["projects"]["drafts"] == [] and st["steward"]["projects"]["dispatched"] == [], "只有草稿，没有派活")
    c(row(st, asked)["fresh"], "还没看过，标着新")
    app.do("steward-tab briefs", "steward-full")
    st = app.until(lambda s: shown(s) == asked and not row(s, asked)["fresh"] and first["text"] in s["texts"], "打开那一份，看过就不标新了", timeout=30)
    c(not next(r for r in server.view()["briefRows"] if r["name"] == asked)["fresh"], "服务端也记着看过了")
    app.do("click 每日简报", "steward-full")
    app.do(f"click {name(first)}")
    st = app.until(lambda s: shown(s) == asked and (s["stewardBrief"]["drafts"] or {}).get("draft", {}).get("id") == first["id"], "点草稿的名字，到那一份的这一次")
    c(st["stewardBrief"]["drafts"]["draft"]["meta"] in st["texts"], f"写着几点写的、因为什么（{st['stewardBrief']['drafts']['draft']['meta']}）")
    st = app.do("shot steward-brief-asked-narrow", "steward-full", "click 它怎么写")
    c({"看什么", "提到登录的新内容", "写成", "一份回复草稿"} <= set(st["texts"]), "「它怎么写」点开才有")
    app.do("shot steward-brief-asked", "appearance dark", "shot steward-brief-asked-dark", "appearance light")
    st = app.do("click 就这份问它")
    c(st["stewardDraft"] == f"关于{first_title(st)}：" and not st["stewardPanelFull"], "「就这份问它」只放进输入框")
    app.do("steward-draft ")

    # Off, nothing is written by itself; one can still be asked for.
    turn = f"click 按时写「{asked}」"
    app.do(turn)
    app.until(lambda s: not row(s, asked)["on"] and "已暂停" in row(s, asked)["line"], "关掉开关就是暂停")
    take_in("暂停时.md", "登录又坏了")
    time.sleep(5)
    c(len(drafts({"steward": server.view()})) == 1, "暂停后收进符合的内容也不写")
    st = app.do(f"click {name(first)}")
    c(st["stewardBrief"]["drafts"]["draft"]["id"] == first["id"], "从对话里点开了第一份")
    app.do("click 现在写一份")
    app.until(lambda s: len(drafts(s)) == 2 and len(s["stewardBrief"]["drafts"]["days"]) == 2 and s["stewardBrief"]["drafts"]["draft"]["id"] == s["stewardBrief"]["drafts"]["days"][0]["id"] != first["id"], "「现在写一份」写好就显示新的第二份，能换着看")
    app.do(turn)
    app.until(lambda s: row(s, asked)["on"], "再打开")

    # Changed in its form, to be written by the clock.
    more = lambda name: f"click {name}的更多操作"
    app.do(more(asked), "click 修改…")
    app.until(lambda s: (s["sheet"] or "").startswith("routine:") and f"修改「{asked}」" in s["texts"], "打开表单")
    app.do("shot steward-routine-form", "fill 名字 ")
    c("保存" not in app.do()["clickable"], "名字空着时不能保存")
    app.do("fill 名字 周报草稿", "click 按时间")
    app.until(lambda s: said(s, "接下来") and "保存" in s["clickable"], "写着接下来什么时候写")
    app.do("shot steward-routine-clock", "click 保存")
    st = app.until(lambda s: s["sheet"] is None and shown(s) == "周报草稿", "存下了，左边跟着改名")
    kept = server.view()["routines"]["list"][0]
    c(kept["trigger"]["kind"] == "schedule" and (kept["next"] or "").startswith("下次"), f"服务端按时间写，写着下次什么时候（{kept['when']}，{kept['next']}）")

    # A change of it, agreed to on its page, goes on with the one it changed.
    tell(app, call("propose_routine", {"change": kept["n"], "name": "周报", "cron": "0 17 * * 5", "look": "这周的改动", "deliver": "三五条"}))
    app.until(lambda s: s["steward"]["routines"]["proposals"] and not s["stewardWorking"], "提议改这一份")
    app.do("steward-full")
    app.do("click 周报")
    st = app.until(lambda s: s["stewardBrief"]["name"] == "周报" and "周报草稿" in s["clickable"] and "同意「周报」" in s["clickable"], "左边多了一条提议")
    c(said(st, st["steward"]["routines"]["proposals"][0]["changes"]), "写明改的是哪一份")
    app.do("click 同意「周报」")
    st = app.until(lambda s: not s["steward"]["routines"]["proposals"] and shown(s) == "周报" and s["steward"]["routines"]["list"][0]["name"] == "周报", "同意后转到改好的那一份")
    c(len(st["steward"]["routines"]["list"]) == 1 and st["stewardBrief"]["drafts"] and len(st["stewardBrief"]["drafts"]["days"]) == 2, "还是原来那一份，写过的都在")

    # One turned down, one deleted: the daily brief shows.
    app.do("steward-full")
    tell(app, call("propose_routine", {"name": "日报", "cron": "0 18 * * *", "look": "今天的事", "deliver": "日报"}))
    app.until(lambda s: row(s, "日报") and not s["stewardWorking"], "又提议了一份")
    app.do("steward-full", "click 日报")
    app.do("click 不要「日报」")
    app.until(lambda s: not row(s, "日报") and shown(s) == "每日简报", "点「不要」，提议没了，回到每日简报")
    st = app.do("click 周报", "answer no", more("周报"), "click 删除")
    c(st["asked"]["title"] == "删除「周报」？" and len(server.view()["routines"]["list"]) == 1, "删除之前先问")
    app.do("answer yes", more("周报"), "click 删除")
    st = app.until(lambda s: not s["steward"]["routines"]["list"] and shown(s) == "每日简报", "删掉了，回到每日简报")
    c(len(drafts(st)) == 2 and name(drafts(st)[0]) not in st["clickable"], "写过的草稿还在对话里，名字不能点了")
    shots = ("steward-briefs-empty", "steward-briefs-more", "steward-brief-proposal-narrow", "steward-brief-proposal", "steward-brief-asked-narrow", "steward-brief-asked", "steward-brief-asked-dark", "steward-routine-form", "steward-routine-clock")
    c(all(drawn(app.picture(p)) for p in shots), "每一处都画出来了（" + "、".join(f"{p}.png" for p in shots) + "）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")


def first_title(state):
    return state["stewardBrief"]["drafts"]["draft"]["title"]
