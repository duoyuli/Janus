"""What ⌘Z takes back when things were done in two places: the last one done, wherever that was, and nothing out of sight."""

import time

from app import drawn
from scenarios import scenario
from scenarios.steward import ask, call
from stand_in_steward import stand_in_sidecar


@scenario("undo-order", own=True, app=True, budget=75)
def undo_order(ctx, c):
    """⌘Z 按做的先后撤销，不管是在侧栏移动项目还是删除跟进：最近做的先撤，再按一次撤前一件；倒过来做、提示消失以后也一样；换了栏、离开管家页，跟进就不再撤，移动过的项目还能撤；收起侧栏、按状态分组，移动也不再撤；打开设置，两件都不再撤"""
    with ctx.private("undo-order") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-undo-order-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    t = ctx.team("undo-order", members=("m1",))
    who = {"agent": t.agent()}
    for id_, name in (("ledger", "账本"), ("site", "官网")):
        ctx.api("POST", "/api/setup/projects", {"id": id_, "name": name, "path": ctx.path(id_), "who": who})
    texts = ["续订域名", "看看上周的抽奖活动结果"]

    def note():
        for text in texts:
            ask(ctx, call("add_follow_up", {"text": text}))

    note()
    app, first = ctx.app, t.project["id"]
    start, moved = ["site", "ledger", first], ["ledger", "site", first]
    ups = lambda of: sorted(f["text"] for f in of["followUps"]["open"])  # noqa: E731

    def now(s):
        return ([p["id"] for p in s["sidebar"]["projects"]], [p["id"] for p in ctx.api("GET", "/api/sidebar")["projects"]],
                ups(s["steward"]), ups(ctx.api("GET", "/api/steward?lang=zh")), s["sidebar"]["undo"])

    def comes(ids, left, undo, what, *lines):
        # The commands go once: waiting repeats its own, and a second ⌘Z would take back one more.
        app.do(*(lines or ("state",)))
        wanted = (ids, ids, sorted(left), sorted(left), undo)
        app.until(lambda s: now(s) == wanted, what, "state", show=now)
        time.sleep(0.5)
        st = app.do("state")
        c(now(st) == wanted, what)
        return st

    def drag(st):
        where = st["sidebar"]["heads"]["ledger"]
        return f"drag {where['x']},{where['y']} {where['x']},{where['y'] - 60}"

    def delete():
        return ("click 选择", *(f"click {t}" for t in texts), "click 删除 2 条")

    st = comes(start, texts, "", "开始时没有能撤的", "reload", "open steward", "steward-tab followUps")

    st = comes(start, [], "删除跟进", "删除两条跟进", *delete())
    st = comes(moved, [], "移动项目", "再把账本拖到最上面", drag(st))
    comes(start, [], "删除跟进", "⌘Z 先撤移动，跟进还没回来", "key command-z")
    st = comes(start, texts, "", "再按一次，跟进回来", "key command-z")

    st = comes(moved, texts, "移动项目", "倒过来：先移动", drag(st))
    comes(moved, [], "删除跟进", "再删除", *delete(), "shot undo-order")
    c(drawn(app.picture("undo-order")), "两件都做了，提示里有「撤销」（undo-order.png）")
    app.until(lambda s: "撤销" not in s["clickable"], "提示已经消失", "state")
    comes(moved, texts, "移动项目", "⌘Z 先把跟进放回来，项目没动", "key command-z")
    comes(start, texts, "", "再按一次，项目回到原处", "key command-z")
    comes(moved, texts, "移动项目", "⇧⌘Z 重做移动", "key command-shift-z")

    comes(moved, [], "删除跟进", "又删除了跟进", *delete())
    comes(moved, [], "移动项目", "换到另一栏，跟进不再能撤，移动还能", "steward-tab wiki")
    st = comes(start, [], "", "离开管家页，⌘Z 撤的是看得见的项目顺序", "open inbox", "key command-z")
    comes(start, [], "", "没有能撤的时，按了也没有变化", "key command-z")
    comes(moved, [], "移动项目", "又移了一次", drag(st))
    st = app.do("sidebar group state", "key command-z")
    c(st["sidebar"]["undo"] == "" and [p["id"] for p in ctx.api("GET", "/api/sidebar")["projects"]] == moved, "按状态分组时，⌘Z 不动看不见的顺序")
    st = comes(moved, [], "", "分回项目以后也不再撤", "sidebar group project", "key command-z")
    where = st["sidebar"]["heads"]["site"]
    comes(start, [], "移动项目", "再移一次，又能撤了", f"drag {where['x']},{where['y']} {where['x']},{where['y'] - 60}")
    comes(start, [], "", "收起侧栏，⌘Z 不动看不见的项目", "sidebar closed", "key command-z")

    # Others: the steward does not note again what the person deleted.
    texts = ["回物业的通知", "交房租"]
    note()
    st = comes(start, texts, "", "又记下两条", "sidebar open", "open steward", "steward-tab followUps")
    comes(moved, texts, "移动项目", "打开设置之前，先移动", drag(st))
    comes(moved, [], "删除跟进", "再删除，两件都能撤", *delete())
    st = comes(moved, [], "", "在设置里按 ⌘Z，两件都没有动", "open settings:general", "key command-z")
    c(st["settings"], "设置开着")
    st = comes(moved, [], "", "关上设置以后也不再撤", "close-sheet", "key command-z")
    c(not st["settings"], "设置关上了")
