"""The steward tidying a folder the person lets it tidy (docs/domains/20261206-steward_sources.md#tidy):
the choice on the folder's card, a look that proposes a plan, the plan run from the app, and the
whole of it undone, with the stand-in sidecar. The Trash is a folder of the scenario's own
(`JANUS_TRASH_DIR`), so nothing reaches the person's."""

import os
import time

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.steward import press, same_view, shot, stand_in_sidecar

DAY = 24 * 3600


@scenario("steward-tidy", own=True, budget=45)
def steward_tidy(ctx, c):
    """管家收拾文件夹：文件夹默认只读，卡片上能选每天或每周收拾；「现在收拾」后管家提一份收拾方案，「今天」和文件夹卡片上写着等你确认；打开方案按类分组、写明不会做的事，执行时去掉一项就不做那一项；旧的安装包移到废纸篓、截图归到新建的文件夹，最近改过的不动；「操作记录」里整份撤销后文件夹回到原样；再看一次提的方案点「不用了」后文件夹不变；应用显示的每一块都和服务端的视图一致"""
    trash = ctx.path("steward-tidy", "trash")
    with ctx.private("steward-tidy", JANUS_TRASH_DIR=trash) as ctx:
        run(ctx, c, trash)


def run(ctx, c, trash):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-tidy-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})

    # A downloads folder: two installers from weeks ago, one from today, and two screenshots.
    folder = ctx.path("steward-tidy", "下载")
    old = time.time() - 30 * DAY
    for name, data, at in (("旧版.dmg", b"x" * 2048, old), ("工具.dmg", b"y" * 1024, old), ("新装的.dmg", b"z", None),
                           ("截屏 1.png", b"png1", old), ("截屏 2.png", b"png2", old), ("合同.pdf", b"%PDF", old)):
        p = os.path.join(folder, name)
        with open(p, "wb") as f:
            f.write(data)
        if at:
            os.utime(p, (at, at))
    listing = lambda: sorted(os.listdir(folder))
    before = listing()
    src = ctx.api("POST", "/api/steward/sources", {"kind": "folder", "path": folder})
    sid = src["id"]
    card = lambda a: next(s for s in a["sources"] if s["id"] == sid)["tidy"]

    # Read only until the person says otherwise; the choice is on the folder's card.
    st = same_view(ctx, "应用的文件夹卡片和服务端一致", card, "open steward", "steward-tab sources", f"steward-source-open {sid}")
    t = card(st["steward"])
    c(t["every"] == "off" and [x["every"] for x in t["choices"]] == ["off", "daily", "weekly"] and "不收拾" in t["line"],
      f"文件夹默认只读：卡片上写着不收拾，能选每天或每周（{t['line']}）")
    c(ctx.api_error("POST", f"/api/steward/sources/{sid}/tidy")[0] == 400, "没允许收拾时「现在收拾」被拒绝")
    press(ctx, f"steward-tidy {sid} weekly", "PUT", f"/api/steward/sources/{sid}", {"tidy": "weekly"})
    c(card(server())["every"] == "weekly", "在卡片上选了每周收拾，服务端存下了")

    # Look now: a plan waits for the person, nothing in the folder changed yet.
    press(ctx, f"steward-tidy-now {sid}", "POST", f"/api/steward/sources/{sid}/tidy")
    plans = wait(lambda: server()["today"]["tidyPlans"], "管家提了收拾方案", 60)
    plan = plans[0]
    c(listing() == before, "提方案时文件夹里什么都没变")
    groups = {g["name"]: [x["line"] for x in g["changes"]] for g in plan["groups"]}
    c(plan["title"] == "收拾下载" and plan["sourceId"] == sid and set(groups) == {"装过的安装包", "截图"},
      f"方案按管家写的类分组（{groups}）")
    c(not any("新装的.dmg" in x for xs in groups.values() for x in xs), "今天下载的安装包不在方案里：最近 7 天改过的不移到废纸篓")
    c(len(plan["keeps"]) == 4 and any("不永久删除" in k for k in plan["keeps"]), "方案写明执行时不会做的事")
    both = lambda a: (a["today"]["tidyPlans"], card(a))
    st = same_view(ctx, "应用里方案和卡片都和服务端一致", both, "open steward", "steward-tab today")
    c("有一份收拾方案等你看" in card(st["steward"])["line"], "文件夹卡片上写着有方案在等")
    shot(ctx, c, "steward-tidy-strip", "应用：「今天」列出等你确认的收拾方案（steward-tidy-strip.png）", "open steward", "steward-tab today")
    if app:
        st = app.do("open steward", "steward-tab today", f"steward-plan {plan['id']}", "shot steward-tidy-plan")
        c(st["stewardPlans"] == [plan["id"]] and drawn(app.picture("steward-tidy-plan")), "应用：打开方案，按类分组列出改动（steward-tidy-plan.png）")

    # Run it from the app without one screenshot's move: that one stays where it is.
    left_out = next(x for g in plan["groups"] for x in g["changes"] if x["line"].startswith("截屏 2.png"))
    ran = press(ctx, [f"steward-run-plan {plan['id']} {left_out['index']}", "steward-plan"],
                "POST", f"/api/steward/tidy-plans/{plan['id']}/run", {"skip": [left_out["index"]]})
    told = ran["toast" if app else "line"] or ""
    after = listing()
    c(after == ["合同.pdf", "截图", "截屏 2.png", "新装的.dmg"] and os.listdir(os.path.join(folder, "截图")) == ["截屏 1.png"],
      f"执行后旧安装包不在了，截图归进新建的文件夹，去掉的那一项没做（{after}）")
    c(sorted(os.listdir(trash)) == ["工具.dmg", "旧版.dmg"], "旧安装包移到了废纸篓，没有永久删除")
    c(server()["today"]["tidyPlans"] == [] and "收拾好了" in told, f"执行后方案不再等确认，提示做了几项（{told}）")

    # Undone as a whole from the log: the folder is as it was.
    rows = wait(lambda: [r for d in server()["activity"] for r in d["rows"] if r["kind"] == "收拾文件夹" and r["action"] == "undo"], "操作记录里有这次收拾", 10)
    c("按你的确认收拾了「收拾下载」" in rows[0]["line"], f"操作记录写着收拾了什么（{rows[0]['line']}）")
    press(ctx, f"steward-undo {rows[0]['target']}", "POST", f"/api/steward/activity/{rows[0]['target']}/undo")
    c(listing() == before and os.listdir(trash) == [], f"整份撤销后文件夹回到原样，废纸篓里的放回了原处（{listing()}）")

    # Another look, set aside: nothing changes.
    press(ctx, f"steward-tidy-now {sid}", "POST", f"/api/steward/sources/{sid}/tidy")
    again = wait(lambda: server()["today"]["tidyPlans"], "再看一次又提了方案", 60)[0]
    press(ctx, f"steward-dismiss-plan {again['id']}", "POST", f"/api/steward/tidy-plans/{again['id']}/dismiss")
    c(server()["today"]["tidyPlans"] == [] and listing() == before, "点「不用了」后方案不再等确认，文件夹不变")
    st = same_view(ctx, "应用里方案清空，卡片和服务端一致", both, "open steward", "steward-tab sources", f"steward-source-open {sid}")
    c("上次" in card(st["steward"])["line"], f"文件夹卡片上写着每周收拾和上次看的时间（{card(st['steward'])['line']}）")
    shot(ctx, c, "steward-tidy-card", "应用：文件夹的卡片画出来了（steward-tidy-card.png）")
