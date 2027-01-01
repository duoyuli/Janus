"""A chat's turn as it is read: open while it runs, one line once it is over; what each call changed and wrote."""

import os
import time

from app import drawn, inked
from lib import wait
from scenarios import scenario
from scenarios.chats import _lead as lead


def settled(cv):
    """Follows, and is at its end: under the newest row a running turn has a line of its own."""
    return cv["following"] and cv["offset"] + cv["height"] >= cv["content"] - 32


def moves(before, after):
    """The rows drawn in both that are not where they were."""
    then, now = ({r["id"]: r["top"] for r in cv["rows"]} for cv in (before, after))
    return {i: (then[i], now[i]) for i in then.keys() & now.keys() if abs(then[i] - now[i]) > 1}


def stays(before, after):
    return {r["id"] for r in before["rows"]} & {r["id"] for r in after["rows"]} and not moves(before, after)


@scenario("chat-turns", own=True, app=True, budget=120)
def chat_turns(ctx, c):
    """对话里进行中的一轮展开，做完收成一行：改动带行号，命令和输出分开，只留最后 16 行，能看全部，失败写退出码；思考的小标题写在「正在工作」那一行；自己点过的以点过的为准，停下来没有回答的不收，上翻时不收、位置不动；几百条命令的一轮只给最新的一段，更早的一批批要，看着的地方不动"""
    # Of its own: it turns the app, and with it the service, to English and back.
    with ctx.private("chat-turns") as ctx:
        _run(ctx, c)


def _run(ctx, c):
    t = ctx.team("chat-turns", members=("m1",))
    h = ctx.open_chat(t.member("m1"))
    chat, app = h.id, ctx.app
    go = os.path.join(t.fake.dir, "patch-go")
    served = lambda: ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead&events=1")  # noqa: E731

    def head(s):
        return [r for r in lead(s)["rows"] if r["kind"] == "head"][-1]

    def call(s, what):
        return next((x for x in reversed(lead(s)["calls"]) if what in x.get("what", "")), None) or {}

    def runs(text):
        """Sends `text` and waits for the test its turn runs to have written its first lines."""
        h.act("message", member="lead", text=text)
        # A turn above this one may be open too: its test has a badge by now.
        wrote = lambda x: not x["badge"] and "case_40 " in (x["tail"] or "")  # noqa: E731
        return app.until(lambda s: head(s)["running"] and (x := call(s, "cargo test")) and wrote(x), "测试跑了一半",
                         f"open {ctx.owner(chat)}:{chat}", show=lambda s: (lead(s)["rows"][-4:], lead(s)["calls"][-3:]))

    def ends(text):
        open(go, "w").close()
        wait(lambda: ctx.replied(chat, text), "这一轮做完", 30)

    # While it runs: what it reads, says, changes and runs, in the order it happened.
    app.do("size 1000x900", "density summary")
    said = "[patch] 改账本"
    st = runs(said)
    at, kinds = head(st), [r["kind"] for r in lead(st)["rows"]]
    at_work = kinds[kinds.index("head") + 1:]
    c(at["open"] is True and at_work == ["activity", "text", "activity", "activity", "activity"],
      f"应用：进行中的一轮展开，读的两个文件合成一行，改动和命令各占一行，按先后排（{at['open']}，{at_work}）")
    c(at["heading"] == "核对账本的合计", f"应用：思考的小标题写进「正在工作」那一行（{at['heading']!r}）")
    test = call(st, "cargo test")
    c([x.split()[1] for x in test["tail"].splitlines()] == [f"ledger::case_{n}" for n in range(25, 41)] and "16" in test["cut"],
      f"应用：跑着的命令只留最后 16 行，写明只显示了最后几行（{test['tail'].splitlines()[:1]}…，{test['cut']!r}）")
    # A page opened while the command writes nothing more: what it wrote is there.
    app.do("open inbox")
    time.sleep(1)
    st = app.until(lambda s: "case_40 " in (call(s, "cargo test")["tail"] or ""), "离开再回来", f"open {ctx.owner(chat)}:{chat}", show=lambda s: lead(s)["calls"][-1:])
    c(call(st, "cargo test")["tail"] == test["tail"], "应用：命令没有新输出时，离开再回来，已有的输出还在")
    diffs = [d for ds in served()["diffs"].values() for d in ds]
    of = lambda name: [x for d in diffs if d["path"].endswith(name) for x in d["lines"]]  # noqa: E731
    changed = [(x["mark"], x["line"]) for x in of("ledger.rs") if x["mark"] in "+-" and x.get("line")]
    c(changed == [("-", 41), ("+", 41), ("-", 100), ("+", 100)], f"服务：改动的每一行带着它在文件里的行号（{changed}）")
    c(len(of("report.rs")) == 30 and "显示全部 30 行" in st["clickable"] and "显示全部 12 行" not in st["clickable"],
      "应用：30 行的新文件先显示开头，多的点开；改了几行的直接看全")
    for appearance in ("light", "dark"):
        app.do(f"appearance {appearance}", f"shot {chat}-turn-{appearance}")
    app.do("swipe 500")
    for appearance in ("light", "dark"):
        app.do(f"appearance {appearance}", f"shot {chat}-turn-code-{appearance}")
    # The keywords' color, which nothing else there has (`Theme.swift`, `codeKeyword`).
    keywords = [inked(app.picture(f"{chat}-turn-code-{x}"), color) for x, color in (("light", "#8a4fa3"), ("dark", "#c9a0e6"))]
    c(min(keywords) >= 20, f"应用：改动里的代码有颜色，深浅色各用自己的（关键字的像素数 {keywords}，{chat}-turn-code-*.png）")
    # All the way, as a person gets there: `scroll-end` stops a few points short, where what is opened is not followed.
    app.until(lambda s: settled(s["run"]["conversation"]), "回到最新一行", "swipe -2000")
    st = app.do("appearance system", "click 显示全部 30 行", f"shot {chat}-turn-whole-change")
    c("收起" in st["clickable"] and "显示全部 30 行" not in st["clickable"], "应用：点「显示全部 30 行」看到整个改动，再点收起")
    st = app.do("click 收起", "click 全部输出", f"shot {chat}-turn-whole-output")
    c("全部输出" not in st["clickable"] and "显示全部 30 行" in st["clickable"], "应用：点「全部输出」看到整段输出")
    app.do("guide-language en")
    st = app.until(lambda s: "Show All 30 Lines" in s["clickable"] and "Working" in s["run"]["conversation"]["going"], "英文", f"shot {chat}-turn-en")
    app.do("guide-language zh-Hans")
    c(all(drawn(app.picture(f"{chat}-turn-{x}")) for x in ("light", "dark", "whole-change", "whole-output", "en")),
      f"应用：进行中的一轮，深浅色、整个改动、整段输出和英文（{chat}-turn-*.png）")

    # Over: one line and the answer under it, and the files it changed. Opened, the failure says its exit code.
    ends(said)
    st = app.until(lambda s: not head(s)["running"] and head(s)["open"] is False and settled(s["run"]["conversation"]), "做完收成一行", show=lambda s: lead(s)["rows"])
    kinds = [r["kind"] for r in lead(st)["rows"]]
    below = [k for k in kinds[kinds.index("head") + 1:] if k != "item"]
    c(sorted(below) == ["edits", "reply"] and not lead(st)["calls"], f"应用：做完收成一行，回答和改动卡片留在外面（{below}）")
    c(drawn(app.do(f"shot {chat}-turn-over") and app.picture(f"{chat}-turn-over")), f"应用：做完的一轮（{chat}-turn-over.png）")
    app.do(f"fold row:{head(st)['id']} open")
    st = app.until(lambda s: call(s, "cargo test").get("badge"), "点开做完的一轮", f"shot {chat}-turn-failed")
    test = call(st, "cargo test")
    c("101" in test["badge"] and test["ran"] == "cargo test ledger" and test["tail"].splitlines()[-1].endswith("FAILED"),
      f"应用：失败的命令写退出码，输出的最后一行还在（{test['badge']}，{test['tail'].splitlines()[-1]}）")

    # What the person chose stays: folded while it ran, or opened, whatever its end would do.
    for chosen, word in ((False, "closed"), (True, "open")):
        said = f"[patch] 点过{word}"
        st = runs(said)
        app.do(*([f"fold row:{head(st)['id']} closed"] if not chosen else [f"fold row:{head(st)['id']} closed", f"fold row:{head(st)['id']} open"]))
        ends(said)
        st = app.until(lambda s: not head(s)["running"] and settled(s["run"]["conversation"]), "点过的一轮做完")
        c(head(st)["open"] is chosen, f"应用：进行中{'展开' if chosen else '收起'}过的一轮，做完以后还是那样（{head(st)['open']}）")

    # Stopped before it answered: nothing to fold it under.
    runs("[patch] 停下来")
    h.act("interrupt", member="lead")
    st = app.until(lambda s: not head(s)["running"], "停下这一轮", f"shot {chat}-turn-stopped")
    time.sleep(1)
    st = app.do()
    test = call(st, "cargo test")
    c(head(st)["open"] is True and test["badge"] and "case_40 " in test["tail"], f"应用：停下来没有回答的一轮不收，看得到停在哪（{head(st)['open']}，{test['badge']}）")

    # Being read further up as it ends: it stays open and nothing moves. Back at the end, it folds.
    said = "[patch] 往上翻着"
    st = runs(said)
    app.until(lambda s: settled(s["run"]["conversation"]), "停在最新一行")
    st = app.do("swipe 260")
    st = app.until(lambda s: not s["run"]["conversation"]["following"], "往上翻了")
    time.sleep(1)
    row = head(st)["id"]
    before = app.do()["run"]["conversation"]
    ends(said)
    st = app.until(lambda s: not head(s)["running"], "翻上去的时候做完")
    time.sleep(1)
    st = app.do(f"shot {chat}-turn-read")
    after = st["run"]["conversation"]
    c(head(st)["open"] is True and not after["following"] and stays(before, after), f"应用：往上翻着时做完，这一轮不收，看着的地方不动（{head(st)['open']}，动了的 {moves(before, after)}）")
    st = app.until(lambda s: head(s)["id"] == row and head(s)["open"] is False and settled(s["run"]["conversation"]), "回到最新一行才收起来", "scroll-end",
                   show=lambda s: (head(s), s["run"]["conversation"]["following"]))
    kinds = [r["kind"] for r in lead(st)["rows"]]
    c("activity" not in kinds[len(kinds) - kinds[::-1].index("head"):], "应用：回到最新一行，这一轮收成一行")

    # A turn of hundreds of commands: the page has its newest, and the older come a batch at a time over what is read, which stays
    # where it is, as it does when the turn is over meanwhile.
    h.act("message", member="lead", text="[calls:400] 跑很多命令")
    older = lambda s: next((r["count"] for r in lead(s)["rows"] if r["kind"] == "older"), None)  # noqa: E731
    st = app.until(lambda s: head(s)["running"] and call(s, "ls part400") and older(s) == 280 and settled(s["run"]["conversation"]), "几百条命令的一轮", show=lambda s: (older(s), lead(s)["rows"][-2:]))
    c(len(st["run"]["conversation"]["rows"]) <= 60, f"应用：只画最新的一段（画了 {len(st['run']['conversation']['rows'])} 行）")
    app.do("swipe 300")
    app.until(lambda s: not s["run"]["conversation"]["following"], "往上翻了")
    link = "显示更早的 60 条（还有 280 条）"
    app.until(lambda s: link in s["clickable"], "画到服务端没发的那些", "earlier", show=lambda s: s["clickable"])
    at = next(r["id"] for r in served()["sessions"]["member:lead"]["rows"] if r["kind"] == "older")
    place = lambda s: next((r["top"] for r in s["run"]["conversation"]["rows"] if r["id"] == at), -1)  # noqa: E731
    app.until(lambda s: 0 <= place(s) < 500, "翻到那里", "swipe 400", show=place)
    time.sleep(1)
    st = app.do(f"shot {chat}-turn-older")
    # What stands under the link: they come between it and the turns before.
    under = {**st["run"]["conversation"], "rows": [r for r in st["run"]["conversation"]["rows"] if r["top"] > place(st)]}
    st = app.until(lambda s: older(s) == 220, "再要 60 条", f"click {link}", show=lambda s: (older(s), s["clickable"]))
    time.sleep(1)
    after = app.do(f"shot {chat}-turn-older-more")["run"]["conversation"]
    c(call(st, "ls part221") and call(st, "ls part400"), "应用：点「显示更早的」，前面 60 条来了，后面的还在")
    c(stays(under, after), f"应用：更早的加进来时，看着的地方不动（{moves(under, after)}）")
    t.fake.touch("chat-go")
    app.until(lambda s: not head(s)["running"], "翻上去的时候做完")
    time.sleep(1)
    st = app.do()
    c(head(st)["open"] is True and older(st) == 220 and stays(after, st["run"]["conversation"]), f"应用：翻着时这一轮做完，看到的还在，地方不动（{older(st)}，{moves(after, st['run']['conversation'])}）")
    st = app.until(lambda s: head(s)["open"] is False and settled(s["run"]["conversation"]), "回到最新一行才收起来", "scroll-end", show=head)
    c(older(st) is None, "应用：收起来以后只剩一行")
    c(not st.get("unknown"), f"没有不认识的命令（{st.get('unknown')}）")
