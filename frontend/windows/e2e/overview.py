"""What waits on the person and what is in each project: the inbox, a project's page and its settings."""

import json
import os
import time

from app import drawn
from lib import subtask, wait
from scenarios import fits, leave, left_to_person, scenario, tab_to
from stewarding import begin, call, set_up, tell


def texts(state):
    return "\n".join(state["texts"])


def keys(entries):
    return [e["key"] for e in entries]


def width(picture):
    """How many pixels wide: where every PNG says it."""
    with open(picture, "rb") as f:
        return int.from_bytes(f.read(20)[16:], "big")


@scenario("inbox")
def inbox(ctx, c):
    """收件箱：有事等着就先开它，内容和服务端一致；推迟、忽略、就地回答都到服务端；别处处理过的自己消失；深浅色、英文、小窗口"""
    ctx.serve()
    t = ctx.team("asks", lead="claude", members=("m1", "m2"), script={"T1": ["permission"], "T2": ["permission"]})
    run = t.run("把旧的构建清掉")
    lead = run.lead()
    run.orchestrate(subtask("T1", t.member("m1")), subtask("T2", t.member("m2")))
    text, err = lead.call("ask", {"question": "部署到哪个环境？", "options": ["测试", "生产"], "recommend": "测试"})
    c(not err, "负责人把决定交给用户")
    asked = run.wait_event("question.escalated", actor="lead")["data"]["key"]

    def served():
        return ctx.api("GET", "/api/inbox?lang=zh")

    for s in ("T1", "T2"):
        run.wait_event("approval.requested", subtask=s)
    c(len(served()["pending"]) == 1, "协作者的审批先给负责人，收件箱里只有负责人问的")
    first, second = (e["data"]["key"] for e in left_to_person(run, "T1", "T2").values())

    # Another project's, which nobody has to answer: its lead is only at work.
    busy = ctx.team("books", lead="claude").run("整理旧账本")
    busy.lead()

    app = ctx.open()
    app.ready()
    st = app.until(lambda s: len(s["pending"]) == 3, "三件事都在收件箱里")
    c(st["screen"] == "inbox", "有事等着时，打开应用就是收件箱")
    now = served()
    c(keys(st["pending"]) == keys(now["pending"]) and [e["title"] for e in st["pending"]] == [e["title"] for e in now["pending"]], f"条目和顺序与服务端一致（{[e['title'] for e in st['pending']]}）")
    shown = texts(st)
    c("3 件事等你" in shown and all(e["title"] in shown and e["runTitle"] in shown for e in now["pending"]) and "rm -rf build" in shown, "页面写着几件事、每件是什么、要批准的命令")
    c(st["working"] == [busy.id] and "干活中" in shown and "整理旧账本" in shown and "需要你时会出现在上面。" in shown, "正在做的列在下面")
    app.do("appearance light", "shot inbox-light", "size 1024x768", "shot inbox-small")
    c(drawn(app.picture("inbox-light")) and drawn(app.picture("inbox-small")), "浅色（inbox-light.png），1024×768（inbox-small.png）")
    fits(app, c, "收件箱")
    question = next(e for e in st["pending"] if e["canWait"])
    held = [e for e in st["pending"] if not e["canWait"]]
    c(len(held) == 2 and st["clickable"].count("推迟") == 1, "没人在等的决定可以推迟，卡住 Agent 的审批不能")

    app.do("click 推迟", "shot-screen inbox-snooze")
    st = app.do("click 1 小时后")
    st = app.until(lambda s: keys(s["later"]) == [question["key"]], "推迟的移到「已推迟」")
    c(keys(served()["later"]) == [question["key"]] and "已推迟" in texts(st) and "再提醒" in texts(st), "推迟记在服务端，页面写着什么时候再提醒")
    app.do("shot inbox-later", "click 现在处理")
    st = app.until(lambda s: not s["later"] and len(s["pending"]) == 3, "「现在处理」拿回来")
    c(not served()["later"], "拿回来也记在服务端")

    # Answered right there.
    st = app.do("click 测试")
    st = app.until(lambda s: question["key"] not in keys(s["pending"]), "答过的决定消失")
    c("测试" in json.dumps(run.wait_event("question.answered", data__key=asked)["data"], ensure_ascii=False), "点选项就回答了，服务端收到「测试」")
    mine = held[0]
    which = mine["sub"].split(" ")[0]
    # From the keyboard, pressed once more than needed: the next one has the same buttons and is not answered by it.
    tab_to(app, mine["actions"][0])
    app.do("key space")
    st = app.until(lambda s: mine["key"] not in keys(s["pending"]), "答过的审批消失")
    c(st["focused"] not in held[1]["actions"], f"键盘没有停到下一条的按钮上（{st['focused']}）")
    app.do("key space", "key enter")
    time.sleep(2)
    st = app.do()
    c(st["screen"] == "inbox" and keys(st["pending"]) == keys(served()["pending"]) == [held[1]["key"]], f"多按的空格和回车没有替人答下一条（{keys(st['pending'])}）")
    c(run.wait_event("subtask.succeeded", subtask=which)["data"]["summary"].startswith("picked a"), f"审批的答复到了 Agent（{which}）")
    # And by another client.
    other = "T2" if which == "T1" else "T1"
    run.act("approve", key=second if other == "T2" else first, subtask=other, allow=False, option="r1", label="Reject")
    app.until(lambda s: not s["pending"], "别处答过的自己消失")
    c(run.wait_event("subtask.succeeded", subtask=other)["data"]["summary"] == "picked r1", "别处答过的审批，收件箱自己跟着少一件")

    run.finish("清理好了")
    st = app.until(lambda s: len(s["pending"]) == 1, "交付出现在收件箱")
    delivered = st["pending"][0]
    c(not delivered["actions"] and "去看看" in st["clickable"] and "1 件事等你" in texts(st), f"交付只有「去看看」（{delivered['title']}）")
    app.do("appearance dark", "shot inbox-dark", "click 忽略")
    st = app.until(lambda s: not s["pending"], "忽略后不再列出")
    now = served()
    c(not now["pending"] and not now["later"] and "没有事等你" in texts(st), "忽略记在服务端，页面写着没有事等你")
    app.do("appearance light", "shot inbox-empty")
    ctx.api("POST", "/api/inbox/marks", {"key": delivered["key"]})
    app.until(lambda s: len(s["pending"]) == 1, "在别处拿回来的，这里也回来")
    app.do("front", "click 去看看")
    st = app.until(lambda s: s["screen"] == f"run:{run.id}" and not s["pending"], "看过的交付自己离开收件箱", show=lambda s: (s["screen"], s["inFront"], s["pending"]))
    c(not served()["pending"], "「去看看」打开那个任务，看过了，服务端也不再列出")
    c(drawn(app.picture("inbox-dark")) and drawn(app.picture("inbox-empty")), "深色（inbox-dark.png），空的（inbox-empty.png）")
    c(not app.do()["unknown"], "没有不认的命令，执行中没有出错")
    leave(app)

    ctx.api("POST", "/api/inbox/marks", {"key": delivered["key"]})
    app = ctx.open(**{"janus.language": "en"})
    app.ready("英文界面连上服务")
    st = app.until(lambda s: len(s["pending"]) == 1, "拿回来的交付")
    c(st["screen"] == "inbox" and {"Take a Look", "Snooze"} <= set(st["clickable"]), "英文的收件箱")
    app.do("shot inbox-english")
    c(drawn(app.picture("inbox-english")), "英文（inbox-english.png）")
    fits(app, c, "英文的收件箱")


@scenario("project")
def project(ctx, c):
    """项目页：等你的在前，其余在后；旁边是值班、记忆、共享资料；改设置和共享资料到服务端；列表和侧栏里能改名、删除；删除项目先问，答应了才彻底删"""
    ctx.serve()
    ctx.hire()
    t = ctx.team("ledger", lead="claude", members=("m1",), script={"T1": ["permission"]}, shared_context="金额都用分存。")
    waiting = t.run("把旧的构建清掉")
    lead = waiting.lead()
    text, err = lead.call("remember", {"kind": "howto", "basis": "checked", "title": "怎么跑测试", "hook": "先装依赖再跑测试", "body": "先装依赖。"})
    c(not err, "记下一条项目记忆")
    waiting.orchestrate(subtask("T1", t.member("m1")))
    left_to_person(waiting, "T1")
    who = {"employee": ctx.employee}
    done = ctx.api("POST", "/api/start", {"project": "ledger", "who": who, "text": "查一下上个月的差额"})["id"]
    t.project_hub()
    ctx.api("POST", "/api/projects/ledger/loops", {"prompt": "看看有没有对不上的账", "schedule": {"cron": "0 9 * * *"}})
    # Its status stays "running" once answered, for its session stays open.
    ctx.run(done).wait_event("member.status", data__status="waiting_for_input")

    def saved():
        return next((p for p in ctx.api("GET", "/api/setup")["projects"] if p["id"] == "ledger"), None)

    app = ctx.open()
    app.ready()
    st = app.until(lambda s: "怎么跑测试" in texts(s) and "看看有没有对不上的账" in texts(s) and "把旧的构建清掉" in texts(s), "项目页读完", "open project:ledger")
    at = saved()["path"]
    c({os.path.dirname(at) + os.sep, os.path.basename(at)} <= set(st["texts"]) and "~\\" not in texts(st), f"文件夹写的是完整路径（{at}）")
    st = app.until(lambda s: s["copied"] == at and s["toast"] == "已复制", "右键路径，复制路径", f"menu {at}", "click 复制路径")
    c(not st["unknown"], "右键路径能复制完整的路径，说已复制")
    shown = st["texts"]
    c(shown.index("等你") < shown.index("把旧的构建清掉", shown.index("等你")) < shown.index("其他") and "金额都用分存。" in shown, "等你的排在前面，旁边有值班、记忆和共享资料")
    served = ctx.api("GET", "/api/loops?lang=zh")["loops"][0]
    c(any(served["scheduleText"] in x for x in shown), f"值班的时间是服务端写的（{served['scheduleText']}）")
    usual = saved()["who"]["agent"]
    agents = {a["id"]: a["name"] for a in (t.lead_agent, t.member_agent)}
    other = next(a for a in agents if a != usual)
    c(f"在 ledger 里做点什么，默认交给 {agents[usual]}" in shown, "快捷框写着默认的 Agent")
    app.do("appearance light", "shot project-light", "size 1024x768", "shot project-small", "appearance dark", "shot project-dark", "size 1100x720", "appearance light", "size 1440x900", "shot project-wide", "size 1100x720")
    c(width(app.picture("project-wide")) >= 1440, "宽窗口真有那么宽")
    c(all(drawn(app.picture(f"project-{x}")) for x in ("light", "small", "dark", "wide")), "浅色、1024×768、深色，宽窗口里两栏（project-light/small/dark/wide.png）")
    fits(app, c, "项目页")

    # Its settings.
    st = app.do("click 项目操作", "shot-screen project-menu")
    c({"项目设置…", "项目记忆", "在文件资源管理器中显示", "复制路径", "删除项目…"} <= set(st["clickable"]) and {"上移", "下移"} <= set(st["texts"] + st["clickable"]), "「项目操作」里的七项")
    st = app.do("click 项目设置…")
    c(st["sheet"] == "project:ledger" and "删除项目…" in st["clickable"], "项目设置打开了")
    c("跟着项目默认的 Agent" in st["texts"] and "团队时是负责人" not in st["texts"], "没指定谁来整理时，写着跟着项目默认的 Agent")
    app.do("shot project-settings", "appearance dark", "shot project-settings-dark", "appearance light")
    ctx.api("POST", f"/api/agents/{other}/check")
    wait(lambda: next(a for a in ctx.api("GET", "/api/setup")["agents"] if a["id"] == other)["phase"] == "ok", "另一个 Agent 检查通过", 90)
    shown = set(st["texts"] + st["clickable"])
    app.do("reload", "click 默认交给谁")
    st = app.until(lambda s: agents[other] in s["clickable"], "列出能选的 Agent", show=lambda s: s["clickable"])
    names = {x["name"] for of in ("employees", "presets") for x in ctx.api("GET", "/api/setup?lang=zh")[of]}
    more = set(st["texts"] + st["clickable"]) - shown
    c(not more & (names | {"团队", "Agent", "数字员工", "管理团队预设", "没有合适的人？找招聘顾问"}) and "找人" not in [f["name"] for f in st["fields"]], f"只有 Agent，没有团队、数字员工、招聘顾问和分组标题（{sorted(more)}）")
    app.do("shot-frame project-agents", f"click {agents[other]}")
    c(all(drawn(app.picture(p)) for p in ("project-settings", "project-settings-dark", "project-agents")), "项目设置（浅色、深色）和 Agent 列表（project-settings.png、project-settings-dark.png、project-agents.png）")
    app.do("fill 名字 总账", "click 整理记忆时读提交记录", "click 保存")
    st = app.until(lambda s: s["sheet"] is None and "总账" in texts(s), "保存后关上，页面换成新名字")
    now = saved()
    c((now["name"], now["readCommits"], now["sharedContext"], now["who"]) == ("总账", True, "金额都用分存。", {"agent": other}), "改的到了服务端，没改的不动")
    st = app.until(lambda s: "这个文件夹不存在" in texts(s) or "保存" not in s["clickable"], "不存在的文件夹不能保存", "project ledger", r"fill 文件夹 C:\gone\at-all")
    c("保存" not in st["clickable"], "文件夹不存在时「保存」不能点")
    app.do("shot project-no-folder", "answer no", "click 取消")
    st = app.do()
    c(st["sheet"] == "project:ledger" and (st["asked"] or {}).get("title") == "放弃未保存的更改？", "没保存就关，先问一句")
    st = app.do("answer yes", "click 取消")
    c(st["sheet"] is None and saved()["path"] == now["path"], "放弃后关上，服务端没有变")

    # What everyone working there is given.
    app.do("answer no", "click 修改", "fill 共享资料 金额都用分存。\\n日期用 UTC。", "shot shared-context", "click 保存")
    app.until(lambda s: s["sheet"] is None and "日期用 UTC。" in texts(s), "共享资料保存后显示在页面上")
    c(saved()["sharedContext"] == "金额都用分存。\n日期用 UTC。", "共享资料到了服务端，换行还在")
    app.do("click 修改", "fill 共享资料 " + "长" * (ctx.api("GET", "/api/setup")["limits"]["sharedContext"] + 1), "shot shared-context-long")
    st = app.do()
    c("保存" not in st["clickable"], "超过上限不能保存（shared-context-long.png）")
    app.do("answer yes", "click 取消", "answer no")

    # A record's own menu, on the page and in the sidebar.
    def called():
        return next(r["title"] for r in ctx.api("GET", "/api/records?project=ledger")["records"] if r["id"] == done)

    title = called()
    st = app.do(f"menu {title}", "shot-screen project-record-menu")
    c({"重命名", "在这个项目里新建", "删除…"} <= set(st["clickable"]), f"右键菜单有重命名、新建、删除（{st['unknown']}）")
    app.do("click 重命名", "fill 新标题 上月差额", "shot project-rename", "key enter")
    st = app.until(lambda s: "上月差额" in texts(s) and s["renaming"] is None, "新标题显示出来")
    c(called() == "上月差额", "改名到了服务端")
    app.do(f"rename {done}", "fill 新标题 不要这个", "shot sidebar-rename", "key escape")
    st = app.until(lambda s: s["renaming"] is None, "Esc 收起改名框")
    c(called() == "上月差额", "Esc 不改名")
    st = app.do("answer yes", "menu 上月差额", "click 删除…")
    app.until(lambda s: "上月差额" not in texts(s), "删掉的对话离开页面和侧栏")
    c(ctx.api_error("GET", f"/api/solos/{done}")[0] == 404, "对话在服务端也删掉了")

    # The project itself: asked first, in the server's words.
    asked = ctx.api("GET", "/api/setup/projects/ledger/deletion?lang=zh")
    st = app.until(lambda s: (s["asked"] or {}).get("title") == asked["title"], "先问一句", "answer no", "delete-project ledger")
    c((st["asked"]["text"], st["asked"]["warnings"], st["asked"]["ok"]) == (asked["text"], asked["warnings"], "删除") and asked["warnings"] and saved(), f"确认的话是服务端写的，答「取消」不删（{asked['warnings']}）")
    app.do("answer yes", "click 项目操作", "click 删除项目…")
    st = app.until(lambda s: "ledger" not in [p["id"] for p in s["projects"]] and s["screen"] != "project:ledger", "删掉后离开项目页", timeout=90)
    c(saved() is None and st["toasts"][-1:] != [], f"项目彻底删掉，应用说了结果（{st['toasts'][-1]}）")
    st = app.do("open project:ledger", "shot project-gone")
    c("项目不在了" in texts(st) and not st["problems"], f"再打开它的页面，写着项目不在了，没有别的出错（{st['problems']}）")
    c(not st["unknown"], f"没有不认的命令，执行中没有出错（{st['unknown']}）")


@scenario("project-order")
def project_order(ctx, c):
    """项目的顺序：按住名字拖到别处，展开的内容先收起、松手恢复；Esc 放弃；Ctrl+Z 撤销，Alt+↑↓ 和右键菜单一次移一位；顺序由服务存，选项目的地方也一样，重启后还在；默认开始的项目不变；按状态分组时拖不动"""
    ctx.serve()
    ctx.hire()
    ids = {"ledger": "账本", "site": "官网", "notes": "笔记", "bot": "机器人"}
    for id_, name in ids.items():
        ctx.project(id_, id_, name)

    def served():
        side = [p["id"] for p in ctx.api("GET", "/api/sidebar")["projects"]]
        setup = [p["id"] for p in ctx.api("GET", "/api/setup")["projects"]]
        return side if side == setup else (side, setup)

    def listed(s):
        return [p["id"] for p in s["sidebar"]["projects"]]

    def comes(order, what, *lines):
        # Once: waiting repeats its commands, and the same key a second time would move it on.
        app.do(*lines)
        st = app.until(lambda s: listed(s) == order and served() == order, what, show=lambda s: (listed(s), served(), s["sidebar"]["dragging"], s["unknown"]))
        c(True, what)
        return st

    app = ctx.open()
    app.ready()
    comes(["bot", "notes", "site", "ledger"], "没排过时新建的在最上面", "open inbox")
    c(app.do("open start")["start"]["project"] == "ledger", "默认在第一个建的项目里开始")
    st = app.do("open inbox", "drag -90 账本", "shot project-order-drag")
    c(st["sidebar"]["dragging"] == "ledger" and st["sidebar"]["lands"] == 1 and "还没有内容，从这里开始" in st["texts"], f"拖着账本，落点在第一个下面（{st['sidebar']['lands']}，project-order-drag.png）")
    c(drawn(app.picture("project-order-drag")), "拖动时的侧栏画出来了")
    st = comes(["bot", "ledger", "notes", "site"], "松手后换了位置，服务和选项目的列表一样", "mouse-up")
    c(st["screen"] == "inbox" and st["sidebar"]["dragging"] is None, "拖动不会顺便打开项目")
    st = app.do("drag 60 账本", "key escape", "mouse-up")
    c(listed(st) == ["bot", "ledger", "notes", "site"] and st["sidebar"]["dragging"] is None and st["screen"] == "inbox", "Esc 放弃，什么也没变")
    app.do("drag 1 账本", "mouse-up")
    st = app.until(lambda s: s["screen"] == "project:ledger", "点开了项目", show=lambda s: (s["screen"], s["sidebar"]["dragging"]))
    c(st["sidebar"]["dragging"] is None and listed(st) == ["bot", "ledger", "notes", "site"], "手抖一下照旧是单击")
    comes(["ledger", "bot", "notes", "site"], "名字上按 Alt+↑，上移一位", "key alt-up")
    comes(["bot", "ledger", "notes", "site"], "焦点还在它上面，再按 Alt+↓ 移回来", "key alt-down")
    comes(["ledger", "bot", "notes", "site"], "Ctrl+Z 撤销一步", "key ctrl-z")
    comes(["bot", "ledger", "notes", "site"], "再撤销一步", "key ctrl-z")
    comes(["ledger", "bot", "notes", "site"], "Ctrl+Y 重做", "key ctrl-y")
    app.do("menu 账本", "shot-screen project-order-menu")
    comes(["bot", "ledger", "notes", "site"], "右键菜单的「下移」", "click 下移")
    ctx.project("new", "new", "新的")
    comes(["new", "bot", "ledger", "notes", "site"], "新建的在最上面，排好的不动")
    c(app.do("open start")["start"]["project"] == "ledger", "排过序，默认开始的项目没有变")
    app.do("sidebar group state", "open inbox")
    st = app.do("sidebar group project", "drag 90 新的", "sidebar group state")
    c(st["sidebar"]["dragging"] is None, "拖到一半换成按状态分组，就不拖了")
    app.do("mouse-up", "sidebar group project")
    comes(["new", "bot", "ledger", "notes", "site"], "顺序没有变")
    leave(app)
    ctx.server.stop()
    ctx.server.start()
    app = ctx.open()
    app.ready()
    comes(["new", "bot", "ledger", "notes", "site"], "服务和应用重启后还是这个顺序")
    for n in range(14):
        ctx.project(f"more-{n}", f"more-{n}", f"第 {n} 个，名字很长很长，侧栏里放不下 with English" if n % 2 else f"第 {n} 个")
    many = [*(f"more-{n}" for n in reversed(range(14))), "new", "bot", "ledger", "notes", "site"]
    comes(many, "项目多得放不下", "open inbox")
    # Quick, and out of the window at the end.
    app.do("drag 640 第 13 个，名字很长很长，侧栏里放不下 with English")
    app.until(lambda s: s["sidebar"]["lands"] == len(many) - 1, "拖到下边缘，列表自己滚到底", show=lambda s: s["sidebar"]["lands"])
    app.do("shot project-order-long")
    c(drawn(app.picture("project-order-long")), "滚到底时的侧栏（project-order-long.png）")
    st = comes([*many[1:], "more-13"], "松手放到最后一个", "mouse-up")
    c(not st["unknown"], f"没有不认的命令，执行中没有出错（{st['unknown']}）")


@scenario("steward-direct", beside=True)
def steward_direct(ctx, c):
    """项目页的「让管家直接开工」：管家设好才有；打开先问，取消就拨回去，答应了才存；打开后管家直接交给项目主控，不留草稿，回答下面是那件活的卡片，点开就是那个对话；关掉后又先起草"""
    server = begin(ctx)
    ctx.hire()
    ctx.checked()
    ctx.project_hub()
    ctx.project("ledger", "账本")
    name = "让管家直接开工"
    direct = lambda: next(r for r in server.view()["projects"]["rows"] if r["id"] == "ledger")["autoDispatch"]
    chats = lambda: [r for r in ctx.api("GET", "/api/records?limit=500")["records"] if r.get("origin") == "steward"]
    app = ctx.open()
    app.ready()
    st = app.until(lambda s: "共享资料" in s["texts"] and s["steward"], "管家还没设好时的项目页", "open project:ledger")
    c(name not in st["clickable"], "管家还没设好，项目页没有这个开关")
    set_up(ctx)
    st = app.until(lambda s: name in s["clickable"], "设好以后自己出现")
    c(name not in st["on"] and direct() is False, "默认关着")
    st = app.do("answer no", f"click {name}")
    st = app.until(lambda s: s["asked"] and name not in s["on"], "取消后拨回去")
    c(st["asked"]["title"] == "让管家在「账本」里直接开工？" and direct() is False, "打开先问，取消就不打开，服务端没变")
    app.do("answer yes", f"click {name}")
    app.until(lambda s: name in s["on"] and direct() is True, "答应后打开")
    app.do("appearance light", "shot project-steward", "appearance dark", "shot project-steward-dark", "appearance light")
    c(drawn(app.picture("project-steward")) and drawn(app.picture("project-steward-dark")), "开着，浅色和深色（project-steward.png、project-steward-dark.png）")
    fits(app, c, "有管家开关的项目页")

    app.until(lambda s: s["screen"] == "steward", "去管家页", "open steward")
    tell(app, call("dispatch", {"goal": "整理旧账", "project": "账本"}))
    wait(lambda: len(chats()) == 1, "管家直接开了工", 60)
    with_ = [m["employee"] for m in ctx.api("GET", f"/api/solos/{chats()[0]['id']}")["run"]["snapshot"]["members"]]
    c(not server.view()["projects"]["drafts"] and with_ == ["project-hub"], f"打开后直接交给主控，不留草稿（{with_}）")
    # Once the work has its own answer, Janus writes that after the steward's: this one is not the last for long.
    given = lambda s: next((m["dispatched"] for m in s["steward"]["messages"] if m["kind"] == "reply" and m.get("dispatched")), [])  # noqa: E731
    st = app.until(lambda s: given(s) and not s["stewardWorking"], "回答下面有那件活")
    work = given(st)[0]
    c({"整理旧账", work["state"]["text"]} <= set(st["texts"]) and any(t.startswith(work["to"]) for t in st["texts"]) and f"打开「{work['title']}」" in st["clickable"],
      f"卡片写着是什么、交给谁、现在怎样（{work['to']}，{work['state']['text']}）")
    app.do("shot steward-given")
    c(drawn(app.picture("steward-given")), "回答下面派出的活（steward-given.png）")
    app.until(lambda s: s["screen"] == f"solo:{chats()[0]['id']}", "点「打开」就是那个对话", f"click 打开「{work['title']}」")
    app.until(lambda s: name in s["on"] and not s["stewardWorking"], "回到项目页", "open project:ledger")
    app.do("answer no", f"click {name}")
    app.until(lambda s: name not in s["on"] and direct() is False, "关掉不问，马上生效")
    app.do("open steward")
    tell(app, call("dispatch", {"goal": "核对月账", "project": "账本"}))
    wait(lambda: server.view()["projects"]["drafts"], "又先起草", 60)
    c(len(chats()) == 1, "关掉后先写成草稿，没有开始")
    st = app.do()
    c(not st["unknown"], f"没有不认的命令，执行中没有出错（{st['unknown']}）")
