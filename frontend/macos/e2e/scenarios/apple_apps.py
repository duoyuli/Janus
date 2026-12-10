"""The steward reading Calendar, Reminders and Notes on this Mac (docs/domains/20261206-steward_sources.md#apple_apps):
added from the menu, read only once macOS allowed it, through a stand-in of janus-apple
(backend/tests/fixtures/fake_apple.py, `JANUS_APPLE_HELPER`) that answers as the apps and macOS would."""

import json
import os
import time

from app import drawn
from scenarios import scenario
from scenarios.steward import stand_in_sidecar

FAKE = os.path.join(os.path.dirname(__file__), "..", "..", "..", "..", "backend", "tests", "fixtures", "fake_apple.py")
H = 3600 * 1000


def data(now, notes_allowed):
    """What the apps hold and what macOS says: a weekly meeting twice in two weeks, a holiday, an
    open reminder, a note changed this morning and an empty one."""
    def event(i, title, start, **extra):
        e = {"id": i, "title": title, "start": start, "end": start + H, "allDay": False, "location": "", "notes": "",
             "calendar": "工作", "subscribed": False, "declined": False, "attendees": 8, "organizer": "王磊", "modified": now - H}
        e.update(extra)
        return e
    return {
        "calendar": {"events": [event("W", "产品周会", now + 24 * H, location="3F"), event("W", "产品周会", now + 8 * 24 * H),
                                event("H", "元旦", now + 72 * H, calendar="中国节假日", subscribed=True, allDay=True)]},
        "reminders": {"reminders": [{"id": "R1", "title": "给小王回合同意见", "notes": "", "list": "工作", "due": now + 6 * H,
                                     "dueHasTime": True, "completed": False, "completedAt": None, "priority": 1, "modified": now - H}]},
        "notes": {"allowed": notes_allowed, "notes": [
            {"id": "N1", "title": "2027 年计划", "folder": "个人", "text": "2027 年计划\n1. 跑一次半马", "modified": now - H},
            {"id": "N2", "title": "空的", "folder": "个人", "text": "空的", "modified": now - 2 * H}]},
    }


@scenario("apple-apps", own=True, budget=40)
def apple_apps(ctx, c):
    """管家读这台 Mac 上的日历、提醒事项和备忘录：添加菜单里和系统通知放在一起；日历先说明会读什么、不读通讯录，「允许访问」这一步在点按钮之前不问 macOS、不能往下走，点了以后 macOS 允许，表单写「macOS 已允许」；按固定的规则读，预览收进 2（节假日不收，也不列成跳过），连上后卡片写今天收进的条数，没有「退出登录」，收回授权要去系统设置；备忘录 macOS 不允许时表单说去「自动化 › Janus」里打开，给出打开系统设置的按钮，在系统设置里打开后再检查一次就能往下走，收进改过的、空的不收；应用显示的每一块都和服务端的视图一致"""
    d = ctx.path("apple-apps")
    os.makedirs(d, exist_ok=True)
    file = os.path.join(d, "apple.json")
    now = int(time.time() * 1000)
    with open(file, "w") as f:
        json.dump(data(now, notes_allowed=False), f, ensure_ascii=False)
    helper = os.path.join(d, "janus-apple")
    with open(helper, "w") as f:
        f.write(f"#!/bin/sh\nexec '{ctx.python}' -I '{os.path.abspath(FAKE)}' '{file}' \"$@\"\n")
    os.chmod(helper, 0o755)
    with ctx.private("apple-apps", JANUS_APPLE_HELPER=helper) as ctx:
        run(ctx, c, file, now)


def run(ctx, c, file, now):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    asked = lambda: open(file + ".log").read() if os.path.exists(file + ".log") else ""

    def source(view, name):
        return next((s for s in view["sources"] if s["name"] == name), None)

    def same_card(what, name, want):
        def ok(st):
            mine = st.get("steward") and source(st["steward"], name)
            theirs = source(server(), name)
            return mine is not None and want(mine["connector"]) and mine["connector"] == theirs["connector"]
        return source(app.until(ok, what)["steward"], name)

    def sheet(what, want, *lines):
        return app.until(lambda s: s.get("stewardConnect") is not None and want(s["stewardConnect"]), what, *lines)["stewardConnect"]

    ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-apple-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})

    parts = [(p["title"], [i["preset"] or i["kind"] for i in p["items"]]) for p in server()["setup"]["parts"]]
    c([t for t, _ in parts] == ["这台 Mac", "Apple 应用", "账号", "服务"]
      and parts[1][1] == ["notifications", "calendar", "reminders", "notes"] and parts[3][1] == ["custom"],
      f"添加菜单分四组，系统通知、日历、提醒事项、备忘录在「Apple 应用」里，自己的 MCP 在「服务」里（{parts}）")

    # Calendar: macOS is asked only when the person clicks.
    st = sheet("打开连接日历的表单", lambda s: s["step"] == "about", "open steward", "steward-page sources", "steward-connect calendar")
    calendar = next(p for p in server()["setup"]["presets"] if p["preset"] == "calendar")
    never = next(r["v"] for r in calendar["say"] if r.get("no"))
    c("不读通讯录" in never, f"日历先说明会读什么，「不会」里写着不读通讯录（{never}）")
    st = sheet("到了允许访问的一步", lambda s: s["step"] == "allow" and s["flow"] is not None, "steward-connect-next")
    c(st["flow"]["login"] == "system" and st["flow"]["signed"] == "needed" and not st["ready"] and not asked(),
      "允许访问：点按钮之前不问 macOS，不能往下走")
    app.do("shot steward-allow-calendar")
    c(st["flow"]["allow"]["line"] == "允许 Janus 读日历…" and drawn(app.picture("steward-allow-calendar")),
      "应用：按钮写「允许 Janus 读日历…」（steward-allow-calendar.png）")
    st = sheet("macOS 允许了", lambda s: s["flow"]["signed"] == "done", "steward-connect-allow")
    c(st["ready"] and "macOS 已允许" in st["flow"]["signedLine"] and asked().count("calendar allow") == 1,
      f"点了以后问了 macOS 一次，表单写「{st['flow']['signedLine']}」")
    st = sheet("日历的预览", lambda s: s["step"] == "preview" and s["preview"] is not None, "steward-connect-next")
    c(st["preview"]["line"] == "过去一天和之后两周：收进 2" and not st["preview"]["skipped"],
      f"预览按固定的规则读：收进 2，节假日不收也不列出来（{st['preview']['line']}）")
    c(app.do("steward-connect-next")["stewardConnect"] is None, "日历连上了：表单关上")
    cal = same_card("日历的卡片收完第一遍", "日历", lambda k: k["status"]["kind"] == "ok" and k["today"]["line"])
    card = cal["connector"]
    c(card["today"]["line"] == "今天收进 2 条" and not card["today"]["skipped"] and not card["canSignOut"] and "隐私与安全性 › 日历" in card["revoke"],
      f"卡片写今天收进 2 条，没有退出登录，收回授权去系统设置（{card['today']['line']}）")
    st = app.until(lambda s: s.get("steward") is not None and s["steward"]["setup"]["parts"] == server()["setup"]["parts"],
                   "应用的添加菜单跟上服务端", "open steward")
    part = st["steward"]["setup"]["parts"][1]
    apple = part["items"]
    c([(i["preset"], i["added"]) for i in apple[1:]] == [("calendar", True), ("reminders", False), ("notes", False)]
      and apple[1]["sub"] == "已添加" and part["sources"] == [cal["id"]] and part["hint"] == "还能加"
      and [i["name"] for i in apple if i["suggest"]] == ["系统通知", "提醒事项", "备忘录"],
      f"日历加过以后：卡片在「Apple 应用」下，菜单里的「日历」置灰写着「已添加」，下面提示还能加的（{part}）")

    # Notes: macOS says no; the person turns Janus on in System Settings and checks again.
    st = sheet("备忘录：macOS 没有允许", lambda s: s["step"] == "allow" and s["flow"] and s["flow"].get("problem"),
               "steward-connect notes", "steward-connect-next", "steward-connect-allow")
    allow = st["flow"]["allow"]
    denied = st["flow"]["problem"]
    c("自动化 › Janus" in denied["fix"] and allow["settings"] and allow["line"] == "再检查一次" and not st["ready"],
      f"macOS 不允许：表单说去哪里打开，给出打开系统设置的按钮（{denied}）")
    app.do("shot steward-allow-denied")
    c(drawn(app.picture("steward-allow-denied")), "应用：被拒绝的一步画出来了（steward-allow-denied.png）")
    with open(file, "w") as f:
        json.dump(data(now, notes_allowed=True), f, ensure_ascii=False)
    st = sheet("再检查一次", lambda s: s["flow"]["signed"] == "done", "steward-connect-allow")
    c(st["ready"] and st["flow"]["allow"]["settings"] is None, "在系统设置里打开后再检查一次：可以往下走")
    sheet("备忘录的预览", lambda s: s["step"] == "preview" and s["preview"] is not None, "steward-connect-next")
    c(app.do("steward-connect-next")["stewardConnect"] is None, "备忘录连上了：表单关上")
    notes = same_card("备忘录的卡片收完第一遍", "备忘录", lambda k: k["status"]["kind"] == "ok" and k["today"]["line"])
    c(notes["connector"]["today"]["line"] == "今天收进 1 条" and [r["title"] for r in notes["connector"]["recent"]] == ["2027 年计划"],
      f"备忘录收进改过的，空的不收（{notes['connector']['today']['line']}）")
    app.do("open steward", "steward-page sources", "shot steward-apple-apps")
    c(drawn(app.picture("steward-apple-apps")), "应用：日历和备忘录的卡片画出来了（steward-apple-apps.png）")
