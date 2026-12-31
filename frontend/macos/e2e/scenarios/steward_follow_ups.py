"""Follow-ups ignored or deleted together, and taken back: on the page as the person does it, and against what was
changed elsewhere meanwhile."""

from app import drawn
from scenarios import scenario
from scenarios.steward import ask, call
from stand_in_steward import stand_in_sidecar


@scenario("steward-follow-ups", own=True, budget=60)
def steward_follow_ups(ctx, c):
    """管家的跟进选几条一起忽略或删除：点整行、按住 Shift 选一段、⌘A、两个标题各自的全选，Esc 退出；忽略只动没处理的，处理过的也能一起删；提示里的「撤销」和 ⌘Z 把这一批放回原来的状态；别处刚处理过的不动，说明动了几条；列表重新读过，还在的选中保留；英文和窄窗口"""
    with ctx.private("steward-follow-ups") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-follow-ups-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    texts = ["给供应商回邮件", "把首页文案发给设计师", "续订域名", "看看上周的抽奖活动结果", "整理一月的读书清单"]
    for t in texts:
        ask(ctx, call("add_follow_up", {"text": t}))
    page = lambda: [(f["id"], f["text"], f["state"]) for k in ("open", "settled") for f in ctx.api("GET", "/api/steward?lang=zh")["followUps"][k]]  # noqa: E731
    ids = {text: i for i, text, _ in page()}
    stands = lambda: {text: state for _, text, state in page()}  # noqa: E731
    ctx.api("PUT", f"/api/steward/follow-ups/{ids[texts[4]]}", {"state": "done"})
    before, order = stands(), [i for i, _, _ in page()]

    # Asked with the page as it was: one done meanwhile is left as it is, then and when the rest comes back.
    seen = [{"id": ids[t], "state": "open"} for t in texts[:3]]
    ctx.api("PUT", f"/api/steward/follow-ups/{ids[texts[0]]}", {"state": "done"})
    said = ctx.api("POST", "/api/steward/follow-ups/settle?lang=zh", {"to": "deleted", "followUps": seen})
    c(said["changed"] == 2 and said["said"] == "删除了 2 条，另外 1 条刚在别处处理过，没有动" and stands()[texts[0]] == "done",
      f"别处刚做完的一条不动，其余照删，说明动了几条（{said['said']}）")
    said = ctx.api("POST", f"/api/steward/follow-ups/settle/{said['undo']}/undo?lang=zh")
    c(said["said"] == "恢复了 2 条" and stands() == {**before, texts[0]: "done"}, "撤销只恢复这一批动过的")
    ctx.api("PUT", f"/api/steward/follow-ups/{ids[texts[0]]}", {"state": "open"})
    c(page() and [i for i, _, _ in page()] == order, "和开始时一样")
    if not app:
        return

    first = [t for _, t, s in page() if s == "open"]
    app.until(lambda s: len(s["steward"]["followUps"]["settled"]) == 1 and len(s["steward"]["followUps"]["open"]) == 4, "应用列出了这几条", "open steward", "steward-tab followUps")
    st = app.do("click 选择", "shot steward-pick-none")
    c(st["stewardPicked"] == [], "点「选择」进入选择，一条都没选")

    # A real click on the first row, then one with ⇧ further down: everything between is picked.
    st = app.do(f"click {first[0]}")
    c(st["stewardPicked"] == [ids[first[0]]], "点整行选中")
    for y in range(120, 700, 18):
        st = app.do(f"shift-click-at -260,{y}")
        if len(st["stewardPicked"] or []) >= 3:
            break
    c(st["stewardPicked"] == order[:3], f"按住 Shift 点，选中一段（{st['stewardPicked']}）")
    st = app.do("page-key escape")
    c(st["stewardPicked"] is None and st["stewardTab"] == "followUps", "Esc 退出选择，跟进还开着")

    st = app.do("click 选择", "page-key command-a", "shot steward-pick-all", "appearance dark", "shot steward-pick-all-dark", "appearance light")
    c(st["stewardPicked"] == order, "⌘A 全选，处理过的也在内")
    c(all(drawn(app.picture(p)) for p in ("steward-pick-none", "steward-pick-all", "steward-pick-all-dark")),
      "应用：选择时的样子（steward-pick-none.png、steward-pick-all.png、steward-pick-all-dark.png）")
    st = app.do("page-key escape", "click 选择", "click 全选 1 条")
    c(st["stewardPicked"] == order[4:], "「处理过的」旁边的全选只选它自己的")
    st = app.do("click 全选 4 条", "click 忽略 4 条")
    st = app.until(lambda s: s["stewardPicked"] is None and "忽略了 4 条" in s["toasts"], "忽略只动没处理的 4 条")
    c(stands() == {**{t: "dismissed" for t in texts[:4]}, texts[4]: "done"}, f"服务端：4 条忽略，做完的还是做完（{stands()}）")

    # Back by the notice; what someone else changed meanwhile stays.
    app.do("click 选择", "page-key command-a", "click 删除 5 条")
    app.until(lambda s: "删除了 5 条" in s["toasts"], "删除了 5 条")
    c(page() == [], "哪个列表里都没有了")
    app.do("click 撤销", "shot steward-restored")
    app.until(lambda s: "恢复了 5 条" in s["toasts"], "「撤销」恢复了 5 条")
    c(stands() == {**{t: "dismissed" for t in texts[:4]}, texts[4]: "done"}, "删除的回到原来的样子：4 条忽略，1 条做完")
    ctx.api("PUT", f"/api/steward/follow-ups/{ids[texts[0]]}", {"state": "open"})
    app.do("page-key command-z")
    app.until(lambda s: any(t.startswith("恢复了 3 条，另外 1 条") for t in s["toasts"]), "⌘Z 再撤销前一次忽略，别处重新打开的那条不动")
    c(stands() == before, "都回到最初的样子")

    # What is picked stays while the list is read again; what is gone does not.
    app.do("click 选择", f"click {texts[1]}", f"click {texts[2]}")
    ctx.api("POST", "/api/steward/follow-ups/settle", {"to": "deleted", "followUps": [{"id": ids[texts[1]], "state": "open"}]})
    app.until(lambda s: s["stewardPicked"] == [ids[texts[2]]], "别处删掉的不再选中，另一条还选着")
    app.do("page-key command-a", "click 删除 4 条")
    app.until(lambda s: "删除了 4 条" in s["toasts"], "剩下的一起删除")
    c(page() == [] and app.do()["stewardPicked"] is None, "没有跟进了，也不在选择里")

    # In English and in a narrow window everything at the foot still fits.
    for t in texts[:3]:
        ask(ctx, call("add_follow_up", {"text": "Reply: " + t}))
    app.do("guide-language en", "size 900x700", "open steward", "steward-tab followUps")
    st = app.until(lambda s: len(s["steward"]["followUps"]["open"]) == 3, "列出三条")
    st = app.do("click Select", "page-key command-a", "shot steward-pick-english", "page-key escape", "guide-language zh-Hans")
    c(st["stewardPicked"] is None and drawn(app.picture("steward-pick-english")), "应用：英文、窄窗口里选择时的样子（steward-pick-english.png）")
