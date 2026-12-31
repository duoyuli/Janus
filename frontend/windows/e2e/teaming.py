"""A team's task: its board, everyone's sessions, and what the person can do to it."""

import json
import os
import uuid

import host_windows
from app import drawn
from lib import subtask, wait
from reviewing import readable, reasoned
from scenarios import fits, leave, left_to_person, scenario

PEOPLE = {"lead": ("林舟", "拆任务、管进度"), "han": ("韩松", "写后端代码"), "su": ("苏禾", "写界面")}
WORK = (("T1", "表结构和导出", "han", {}), ("T2", "记账页面", "su", {}), ("T3", "导入旧账本", "han", {"deps": ["T1"]}))


def team(ctx, script, **more):
    """林舟 leading 韩松 and 苏禾, on the scripted agent, in the project 账本; one task works at a time."""
    os.makedirs(ctx.home, exist_ok=True)
    with open(os.path.join(ctx.home, "config.toml"), "w", encoding="utf-8") as f:
        f.write("max_running_runs = 1\n")
    ctx.serve()
    made = ctx.team("ledger", lead="claude", members=("han", "su"), script=script, **more)
    for id_, (name, duty) in PEOPLE.items():
        was = next(e for e in ctx.api("GET", "/api/setup?lang=zh")["employees"] if e["id"] == f"ledger-{id_}")
        ctx.api("POST", "/api/setup/employees", {**was, "name": name, "duty": duty})
    for of, name in (("projects", "账本"), ("presets", "账本小组")):
        was = next(x for x in ctx.api("GET", "/api/setup?lang=zh")[of] if x["id"] == "ledger")
        ctx.api("POST", f"/api/setup/{of}", {**was, "name": name})
    for agent in (made.lead_agent, made.member_agent):
        ctx.api("POST", f"/api/agents/{agent['id']}/check")
    wait(lambda: all(a["phase"] == "ok" for a in ctx.api("GET", "/api/setup")["agents"]), "Agent 检查通过", 90)
    return made


def served(ctx, run):
    """The task as the service says it stands."""
    return ctx.api("GET", f"/api/runs/{run}/view?lang=zh")


def pills(subtasks):
    return {t["id"]: t["pill"]["text"] if isinstance(t["pill"], dict) else t["pill"] for t in subtasks}


def said(state, session):
    return [r.get("text") or r["type"] for r in state["run"]["conversations"][session]["rows"] if r["kind"] in ("text", "reply", "item")]


@scenario("team-task")
def team_task(ctx, c):
    """团队任务：交给团队开工，看时间线和每个子任务，点开看它的会话并说话，看成员和验收标准，暂停、继续，交付；排队的、停止的；深色、窄窗口和英文"""
    t = team(ctx, {"T1": ["hold:t1-go:rich"], "T2": ["hold:t2-go"]}, fake_files=("steer",))
    app = ctx.open()
    app.ready()

    app.do("appearance light", "open start:ledger", 'start-who {"preset":"ledger"}', "start-text 做一个账本，能导出")
    app.until(lambda s: s["start"]["hindrance"] is None and "开始" in s["clickable"], "可以开始了", show=lambda s: s["start"])
    st = app.do("click 开始")
    st = app.until(lambda s: s["run"] and s["run"]["loaded"] and s["screen"].startswith("run:"), "任务打开了")
    run = st["run"]["id"]
    work = lambda: served(ctx, run)  # noqa: E731
    lead = t.fake.board(run, "lead")
    text, refused = lead.call("orchestrate", {"subtasks": [subtask(id_, t.member(who), **more, title=title) for id_, title, who, more in WORK]})
    c(not refused, f"负责人派了三件活（{text[:60] if refused else '已接受'}）")
    app.until(lambda s: {"T1 表结构和导出", "T2 记账页面"} <= set(s["clickable"]), "时间线上有开工的两件活", show=lambda s: s["clickable"])
    st = app.until(lambda s: pills(s["run"]["subtasks"]) == pills(work()["subtasks"]) and len(s["run"]["subtasks"]) == 3, "子任务的状态和服务端一致", show=lambda s: s["run"]["subtasks"])
    c({"林舟", "韩松", "苏禾", "收起时间线", "暂停", "停止", "验收标准"} <= set(st["clickable"]), f"看得到每个人的一行和能做的事，子任务的状态和服务端一致（{pills(st['run']['subtasks'])}）")
    app.do("shot team")
    c(drawn(app.picture("team")), "任务页（team.png）")

    st = app.do("point 林舟", "shot-screen member-card")
    c({"拆任务、管进度", "负责人"} <= set(st["texts"]), "指针停在林舟的名字上，卡片写着职责和怎么运行（member-card.png）")
    app.do("draft member:lead 等会儿再说")
    st = app.do("click T1 表结构和导出")
    st = app.until(lambda s: s["run"]["panel"] == "subtask:T1" and s["run"]["onScreen"] == ["member:lead", "subtask:T1"] and s["run"]["conversations"]["subtask:T1"]["rows"], "右边是 T1 的会话")
    c("韩松" in st["texts"] and {"会话", "要求", "结果"} <= set(st["clickable"]), "点 T1，右边是韩松做它的会话，负责人的对话还在左边")
    app.do("shot subtask")
    c(drawn(app.picture("subtask")), "子任务的会话（subtask.png）")
    app.do("focus subtask:T1", "letters 先把导出做了", "key enter")
    t.fake.wait_call("steer 先把导出做了")
    st = app.until(lambda s: "先把导出做了" in str(s["run"]["conversations"]["subtask:T1"]["rows"]) or any("先把导出做了" in x for x in s["texts"]), "会话里有刚说的话")
    talks = st["run"]["conversations"]
    c("ledger-han" not in str(st["texts"]) and st["texts"].count("韩松") >= 3, "他这一轮刚开始，也写着是韩松在做")
    c(talks["subtask:T1"]["draft"] == "" and talks["member:lead"]["draft"] == "等会儿再说", "在 T1 的会话里说一句，韩松的 Agent 收到了；给负责人写了一半的还在")
    app.do("shot subtask-said")
    st = app.do("click 要求", "shot subtask-brief")
    c("T1 的结果写清楚" in st["texts"] and any("派的活" in x for x in st["texts"]), "「要求」写着谁派的、验收标准（subtask-brief.png）")
    git = ctx.api("GET", f"/api/runs/{run}/view?lang=zh&session=subtask:T1")["sessions"]["subtask:T1"]["git"]
    c(git and git in st["texts"], "也写着在哪个仓库、哪个分支上做，和服务端一致")
    c("发给林舟。要和别人说，点时间线上那个人的一段" in st["texts"], "负责人的输入框旁边写着发给谁、怎么和别人说")
    st = app.do("click 结果")
    c("还没有结果。" in st["texts"], "还没做完，「结果」里说还没有")

    st = app.do("click 韩松")
    st = app.until(lambda s: s["run"]["panel"] == "member:ledger-han" and "子任务 2" in s["clickable"], "右边换成韩松")
    st = app.do("click 子任务 2", "shot member")
    c("韩松" in st["texts"] and sum(x == "导入旧账本" for x in st["texts"]) >= 1 and "写后端代码" in st["texts"], "韩松的职责、派给他的两件活（member.png）")
    st = app.do("click 验收标准", "shot plan")
    c(st["run"]["panel"] == "plan" and {f"{id_} 的结果写清楚" for id_, *_ in WORK} <= set(st["texts"]), "「验收标准」列出每件活的标准和成员（plan.png）")
    st = app.do("click 铺满页面，收起对话")
    c(st["run"]["panelFull"] and "member:lead" not in st["run"]["onScreen"], "面板铺满页面，对话收起")
    st = app.do("key escape")
    c(not st["run"]["panelFull"] and st["run"]["panel"] == "plan", "按 Esc 先还原")
    st = app.do("key escape")
    c(st["run"]["panel"] is None and st["run"]["conversations"]["member:lead"]["draft"] == "等会儿再说", "再按关上面板，写了一半的还在")

    app.do("click 暂停")
    st = app.until(lambda s: s["run"]["paused"] and "继续" in s["clickable"], "暂停了")
    c(work()["run"]["paused"] is True, "点「暂停」，服务端也暂停了")
    t.fake.touch("t1-go")
    wait(lambda: work()["subtasks"][0]["status"] == "succeeded", "T1 做完", 60)
    st = app.until(lambda s: pills(s["run"]["subtasks"]) == pills(work()["subtasks"]), "页面跟上")
    c(not any(x["id"] == "T3" and x["attempts"] for x in st["run"]["subtasks"]), f"暂停时已开工的 T1 照常做完，等它的 T3 不开工（{pills(st['run']['subtasks'])}）")
    app.do("shot paused")
    app.do("click 继续")
    app.until(lambda s: any(x["id"] == "T3" and x["attempts"] for x in s["run"]["subtasks"]), "T3 开工")
    c(work()["run"]["paused"] is not True, "点「继续」，T3 接着开工")

    waits = t.run("出一份月报").id
    st = app.do(f"open run:{waits}")
    st = app.until(lambda s: s["run"]["id"] == waits and s["run"]["loaded"] and "取消任务" in s["clickable"], "排队的任务打开了")
    c({"账本", "更多"} <= set(st["clickable"]), "排队时也有标题栏：所在的项目、改名和菜单")
    c(st["run"]["status"] == "queued" and "出一份月报" in st["texts"] and "马上开工" in st["clickable"], "同时只做一个任务：第二个写着在排队、为什么等，可以马上开工")
    app.do("shot queued")
    fits(app, c, "排队的任务")
    st = app.do("click 取消任务")
    c(st["asked"]["title"] == "停止这个任务？" and served(ctx, waits)["run"]["status"] == "queued", "取消前先问，没答应就还排着")
    app.do("answer yes", "click 取消任务", "answer no")
    st = app.until(lambda s: s["run"]["status"] == "cancelled" and "取消任务" not in s["clickable"], "取消了")
    c(served(ctx, waits)["run"]["status"] == "cancelled", "答应之后取消了，服务端一致")

    app.do(f"open run:{run}", "page subtask:T2", "appearance dark")
    app.until(lambda s: s["run"]["id"] == run and "subtask:T2" in s["run"]["onScreen"], "回到第一个任务")
    app.do("shot team-dark")
    c(drawn(app.picture("team-dark")), "深色（team-dark.png）")
    app.do("appearance light", "size 1024x768")
    app.do("shot team-narrow", "click 收起时间线", "page talk", "shot team-folded", "click 展开时间线")
    c(drawn(app.picture("team-narrow")) and drawn(app.picture("team-folded")), "1024×768（team-narrow.png），收起时间线（team-folded.png）")

    t.fake.touch("t2-go")
    app.until(lambda s: all(x["attempts"] for x in s["run"]["subtasks"]) and len(set(pills(s["run"]["subtasks"]).values())) == 1, "三件活都做完", show=lambda s: s["run"]["subtasks"])
    t.fake.finish_lead("## 结论\n账本能用了，能导出。")
    wait(lambda: any(e["type"] == "run.delivered" for e in ctx.api("GET", f"/api/runs/{run}")["events"]), "交付", 90)
    st = app.until(lambda s: s["run"]["status"] == work()["run"]["status"] and s["run"]["label"] == work()["page"].get("label", {}).get("text", s["run"]["label"]) and "停止" not in s["clickable"], "页面也交付了", show=lambda s: (s["run"]["status"], s["run"]["label"]))
    c(pills(st["run"]["subtasks"]) == pills(work()["subtasks"]), f"交付了（{st['run']['label']}），每件活的状态和服务端一致")
    app.do("size 1100x720", "shot delivered")
    c(drawn(app.picture("delivered")), "交付以后（delivered.png）")
    fits(app, c, "任务页")

    t.fake.remove("lead-go")
    third = t.run("换个主题色").id
    app.do(f"open run:{third}")
    app.until(lambda s: s["run"]["id"] == third and s["run"]["loaded"] and "停止" in s["clickable"], "第三个任务开工")
    st = app.do("click 停止")
    c(st["asked"]["ok"] == "停止" and served(ctx, third)["run"]["status"] != "cancelled", "停止前先问，没答应就接着做")
    app.do("answer yes", "click 停止", "answer no")
    st = app.until(lambda s: s["run"]["status"] == "cancelled" and not {"停止", "暂停", "继续"} & set(s["clickable"]), "停下了")
    c(served(ctx, third)["run"]["status"] == "cancelled", f"答应之后停下，不能再暂停和继续（{st['run']['label']}）")
    app.do("shot stopped")
    st = app.do()
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")
    leave(app)

    app = ctx.open(**{"janus.language": "en"})
    app.ready("英文界面连上服务")
    app.do("size 1024x768", f"open run:{run}", "page subtask:T1")
    st = app.until(lambda s: s["run"] and s["run"]["loaded"] and {"Session", "Result"} <= set(s["clickable"]), "英文的任务页", show=lambda s: s["clickable"])
    app.do("shot team-english", "page plan", "shot plan-english")
    c(drawn(app.picture("team-english")) and drawn(app.picture("plan-english")), "英文，1024×768（team-english.png、plan-english.png）")
    # Beside a collaborator at work, where the buttons leave the settings the least room.
    t.fake.remove("t1-go")
    last = t.run("Print invoices").id
    said, refused = t.fake.board(last, "lead").call("orchestrate", {"subtasks": [subtask("T1", t.member("han"), title="Print page")]})
    c(not refused, f"又派了一件（{said[:60] if refused else '已接受'}）")
    app.do("size 1280x860", f"open run:{last}", "page subtask:T1")
    st = app.until(lambda s: "Stop & Take Over" in s["run"]["conversations"].get("subtask:T1", {}).get("buttons", []), "协作者在做", show=lambda s: s["run"]["conversations"].keys())
    app.do("shot team-english-beside")
    c(drawn(app.picture("team-english-beside")), "英文，旁边是正在做的协作者（team-english-beside.png）")


@scenario("team-keys")
def team_keys(ctx, c):
    """任务页的快捷键和窗口菜单：开合右边的面板、铺满、暂停和继续、复制交付摘要，用不上的变灰；Janus 自己暂停的任务写明原因，点「继续」接着做完"""
    t = team(ctx, {"T1": ["fail", "fail", "ok"], "T2": ["hold:t2-go"]})
    run = t.run("做一个账本，能导出")
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1100x720", f"open run:{run.id}")
    app.until(lambda s: s["run"] and s["run"]["loaded"] and "暂停" in s["clickable"], "任务打开了")

    st = app.do("key ctrl-1")
    c(st["run"]["panel"] == "changes", "Ctrl+1 打开「改动」")
    st = app.do("key ctrl-3")
    c(st["run"]["panel"] == "files", "Ctrl+3 换成「产出」")
    st = app.do("key ctrl-2", "key ctrl-shift-m")
    c(st["run"]["panel"] == "plan" and st["run"]["panelFull"], "Ctrl+2 换成「验收标准」，Ctrl+Shift+M 铺满页面")
    st = app.do("key ctrl-shift-m", "key ctrl-2")
    c(st["run"]["panel"] is None and not st["run"]["panelFull"], "再按一次还原，再按 Ctrl+2 关上")
    app.do("key ctrl-shift-p")
    app.until(lambda s: s["run"]["paused"], "Ctrl+Shift+P 暂停了")
    c(served(ctx, run.id)["run"]["paused"] is True, "Ctrl+Shift+P 暂停任务，服务端一致")
    st = app.do("size 1000x700", "click 窗口菜单", "click 任务", "shot-screen window-menu")
    c({"继续", "停止任务…", "导出审计日志…"} <= set(st["clickable"]) and not {"暂停", "复制交付摘要", "拒绝这一次", "从中断处继续"} & set(st["clickable"]), "菜单里能做的和现在的任务一致，还没交付所以不能复制摘要（window-menu.png）")
    app.do("key escape 2", "key ctrl-shift-p")
    app.until(lambda s: not s["run"]["paused"], "再按一次继续")
    st = app.do("key ctrl-shift-n")
    c(st["sheet"] == "new-project", "Ctrl+Shift+N 新建项目")
    st = app.do("key ctrl-1", "close-sheet")
    c(st["run"]["panel"] is None, "开着弹窗时，快捷键不动后面的页面")
    st = app.do("key ctrl-shift-t")
    c(st["screen"].startswith("start"), f"Ctrl+Shift+T 新建临时对话（{st['screen']}）")
    app.do("key alt-left")
    app.until(lambda s: s["run"] and s["run"]["id"] == run.id and s["run"]["loaded"], "Alt+← 回到任务")

    text, refused = t.fake.board(run.id, "lead").call("orchestrate", {"subtasks": [subtask(id_, t.member(who), **more, title=title) for id_, title, who, more in WORK[:2]]})
    c(not refused, f"负责人派了两件活（{text[:60] if refused else '已接受'}）")
    paused = run.wait_event("run.paused", actor="janus", timeout=90)
    note = served(ctx, run.id)["pauseNote"]
    st = app.until(lambda s: note["title"] in s["texts"], "写明 Janus 为什么暂停", show=lambda s: s["texts"])
    c(paused["data"]["subtask"] == "T1" and st["run"]["paused"] and note["fix"] in st["texts"], f"T1 重试也没有进展，Janus 暂停了任务，输入框上方写着原因和怎么办，和服务端一致（{note['title']}）")
    app.do("shot janus-paused")
    c(drawn(app.picture("janus-paused")), "Janus 暂停的任务（janus-paused.png）")
    fits(app, c, "Janus 暂停的任务")
    app.do("click 继续")
    run.wait_event("subtask.succeeded", subtask="T1", timeout=60)
    st = app.until(lambda s: not s["run"]["paused"] and note["title"] not in s["texts"], "继续以后原因不再显示")
    c(served(ctx, run.id).get("pauseNote") is None, "点「继续」，T1 接着做完了，服务端也没有这条了")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("team-changes")
def team_changes(ctx, c):
    """任务做到一半：对话里看得到派了什么、谁开始了、交了什么，子任务的经过和执行轨迹，用量，改目标，加人；和服务端一致"""
    t = team(ctx, {"T1": ["rich"], "T2": ["hold:t2-go"]})
    ctx.api("POST", "/api/setup/employees", {"id": "ledger-qin", "name": "秦越", "duty": "写测试", "agent": t.member_agent["id"]})
    task = t.run("做一个账本，能导出")
    run = task.id
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1200x780", f"open run:{run}")
    text, refused = t.fake.board(run, "lead").call("orchestrate", {"subtasks": [subtask(id_, t.member(who), **more, title=title) for id_, title, who, more in WORK[:2]]})
    c(not refused, f"负责人派了两件活（{text[:60] if refused else '已接受'}）")
    # Handing in its result comes before being done: from here on its row reads the same.
    task.wait_event("subtask.succeeded", subtask="T1", timeout=60)
    line = f"T1 表结构和导出 · 韩松 · {pills(served(ctx, run)['subtasks'])['T1']}"
    st = app.until(lambda s: line in s["clickable"] and any(x.startswith("T2 记账页面 · 苏禾") for x in s["clickable"]), "T1 做完了，对话里有派的活", show=lambda s: s["clickable"])
    kinds = [r["kind"] for r in st["run"]["conversations"]["member:lead"]["rows"]]
    c("post" in kinds, f"对话里列出负责人派的每件活、谁在做、做到哪了（{kinds}）")
    app.do("shot posts")
    c(drawn(app.picture("posts")), "团队的消息（posts.png）")

    st = app.do(f"click {line}")
    c(st["run"]["panel"] == "subtask:T1", "点其中一件，在旁边打开它")
    st = app.do("click 经过")
    trace = served(ctx, run)["page"]["subtasks"]["T1"]["trace"]
    st = app.do(f"click 执行轨迹 {len(trace)} 条", "shot course")
    c(len(trace) > 2 and any(trace[-1]["text"] in x for x in st["texts"]), f"「经过」里有它的 {len(trace)} 条执行轨迹（course.png）")

    st = app.do("click 验收标准")
    used = ctx.api("GET", f"/api/runs/{run}/usage?lang=zh")["words"]
    st = app.until(lambda s: used["sessions"] in s["texts"], "用量读到了", show=lambda s: s["texts"])
    c({r["label"] for r in used["rows"]} <= set(st["texts"]), "「用量」的每一行都是服务端写的")
    app.do("click 每个子任务和成员用了多少", "shot usage", "page talk")
    c(drawn(app.picture("usage")), "用量（usage.png）")

    st = app.do("click 目标")
    c(st["sheet"] == "goal" and any(f["text"] == "做一个账本，能导出" for f in st["fields"]) and "告诉负责人" not in st["clickable"], "目标整段打开，没改时不能发")
    st = app.do("fill 目标 做一个账本，能导出，也能导入", "shot goal")
    c("告诉负责人" in st["clickable"], "改了就可以告诉负责人（goal.png）")
    app.do("click 告诉负责人")
    app.until(lambda s: s["sheet"] is None, "目标面板关上")
    wait(lambda: served(ctx, run)["run"].get("goalNow") == "做一个账本，能导出，也能导入", "服务端换了目标", 60)
    t.fake.wait_call("goal 做一个账本，能导出，也能导入")
    c(True, "负责人的 Agent 收到了新目标")

    st = app.do("size 1000x700", "click 加人或换人")
    st = app.until(lambda s: "移除韩松" in s["clickable"], "弹层里是现在的队伍")
    c("就这样改" not in st["clickable"] and {"移除韩松", "移除苏禾"} <= set(st["clickable"]) and "移除林舟" not in st["clickable"], "队伍里现在的人都在，负责人不能换，没改时不能保存")
    st = app.do("click 加人", "fill 找人 秦越", "click 秦越", "key escape", "shot-screen team-added")
    c("移除秦越" in st["clickable"], "加了秦越（team-added.png）")
    app.do("click 就这样改")
    app.until(lambda s: "移除秦越" not in s["clickable"] and any(m["id"].startswith("ledger-qin") for m in s["run"]["members"]), "秦越进了任务")
    c([m["id"] for m in app.do()["run"]["members"]] == [m["id"] for m in served(ctx, run)["members"]], "成员和服务端一致")
    app.do("appearance dark", "page plan")
    # Who they are is read a moment after that they are there.
    st = app.until(lambda s: "秦越" in s["texts"], "计划页里有秦越的名字", show=lambda s: s["texts"])
    app.do("shot team-plan-dark")
    c("秦越" in st["texts"] and "ledger-qin" not in st["texts"], "深色的计划页里有秦越（team-plan-dark.png）")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("team-reading")
def team_reading(ctx, c):
    """在旁边的会话里往上翻着看、话写到一半，这时来了新消息：看着的地方、光标和写了一半的话都还在；子任务的会话和成员的会话都一样"""
    t = team(ctx, {"T1": ["hold:t1-go:rich"], "T2": ["hold:t2-go"]}, fake_files=("steer",))
    run = t.run("做一个账本，能导出")
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1100x640", f"open run:{run.id}")
    text, refused = run.lead().call("orchestrate", {"subtasks": [subtask(id_, t.member(who), **more, title=title) for id_, title, who, more in WORK[:2]]})
    c(not refused, f"负责人派了两件活（{text[:60] if refused else '已接受'}）")
    t.fake.board(run.id, "T1")

    def say(words):
        ctx.api("POST", f"/api/runs/{run.id}/actions", {"type": "message", "subtask": "T1", "member": "", "text": words, "commandId": str(uuid.uuid4())})
        t.fake.wait_call(f"steer {words}")

    for i in range(12):
        say(f"第 {i + 1} 件要留意的事")
    for what, page, session in (("子任务", "page subtask:T1", "subtask:T1"), ("成员", "page member:ledger-han", "member:ledger-han")):
        app.do(page)
        app.until(lambda s, session=session: session in s["run"]["onScreen"] and any("第 12 件" in x for x in s["texts"]) and s["run"]["beside"], f"{what}的会话打开了", show=lambda s: s["run"]["onScreen"])
        st = app.do(f"focus {session}", "letters 写到一半", "wheel 3 beside")
        was = st["run"]["beside"]
        c(was["top"] > 0 and not was["following"] and st["typing"], f"{what}的会话翻到中间，光标在输入框里（{was}）")
        say(f"{what}翻看时来的")
        app.until(lambda s: "有新消息" in s["clickable"], "新消息来了，只提示", show=lambda s: s["clickable"])
        st = app.do("letters 接着写")
        now, draft = st["run"]["beside"], st["run"]["conversations"][session]["draft"]
        c(abs(now["top"] - was["top"]) < 2 and not now["following"], f"{what}的会话来了新消息，看着的地方不动（{was['top']:.0f} 到 {now['top']:.0f}）")
        c(st["typing"] and draft == "写到一半接着写", f"光标还在，接着写得下去（{draft}）")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")
    t.fake.touch("t1-go")
    t.fake.touch("t2-go")


@scenario("team-asks")
def team_asks(ctx, c):
    """任务里的审批和提问：负责人的对话里和子任务的会话里都有卡片，标题上点「等你处理」逐个找到；批准一次、拒绝一次、答一次提问，都和服务端一致"""
    t = team(ctx, {"T1": ["permission-marks"], "T2": ["permission-marks"]})
    run = t.run("做一个账本，能导出")
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1200x780", f"open run:{run.id}")
    lead = run.lead()
    text, refused = lead.call("orchestrate", {"subtasks": [subtask(id_, t.member(who), **more, title=title) for id_, title, who, more in WORK[:2]]})
    c(not refused, f"负责人派了两件活（{text[:60] if refused else '已接受'}）")
    asked = left_to_person(run, "T1", "T2")
    text, refused = lead.call("ask", {"question": "账本放在哪？", "options": ["本机", "网盘"], "recommend": "本机"})
    asked["lead"] = run.wait_event("question.escalated", actor="lead")
    keys = {of: e["data"]["key"] for of, e in asked.items()}
    first, second = sorted(("T1", "T2"), key=lambda x: asked[x]["seq"])

    def settled(of):
        """What the service writes under the request once it is over."""
        of_it = lambda r: next((p["asked"] for p in (r.get("post") or {}, r.get("line") or {}) if (p.get("asked") or {}).get("key") == keys[of]), None)  # noqa: E731
        return next(a["answer"] for a in map(of_it, served(ctx, run.id)["sessions"]["member:lead"]["rows"]) if a)

    def pressed(of, kind):
        return [e for e in run.has(kind) if e["data"]["key"] == keys[of]]

    st = app.until(lambda s: s["run"] and len(s["run"]["mentions"]) == 3, "三件事等用户", show=lambda s: s["run"] and s["run"]["mentions"])
    view = served(ctx, run.id)
    titles = [x["title"] for x in view["cards"]]
    # The words on the buttons are the service's, not the agent's.
    labels = {a["label"] for x in view["cards"] for a in x.get("actions", ())}
    allow = next(a["label"] for x in view["cards"] if x["key"] == keys[first] for a in x["actions"] if a["prominent"])
    app.until(lambda s: set(titles) <= set(s["texts"]) and labels | {"本机", "网盘"} <= set(s["clickable"]), "三张卡片都画出来", show=lambda s: s["clickable"])
    c(len(titles) == 3, f"负责人的对话里有这三张卡片，标题和选项与服务端一致（{titles}，{sorted(labels)}）")
    app.do("shot asks")
    c(drawn(app.picture("asks")), "等用户处理的任务（asks.png）")

    st = app.do(f"click 事件 {asked['T1']['seq']}，在审计日志中查看")
    st = app.until(lambda s: s["run"]["audit"] and s["run"]["audit"]["rows"], "审计日志读到了", show=lambda s: s["run"]["audit"])
    c((st["run"]["panel"], st["run"]["audit"]["open"]) == ("audit", asked["T1"]["seq"]) and any('"approval.requested"' in x and keys["T1"] in x for x in st["texts"]), "点审批卡上的时间，审计日志打开在这条请求上，列着它的原始记录（asks-event.png）")
    st = app.do("shot asks-event")
    c(any(x.startswith(f"{asked['T1']['seq']} ") for x in st["whole"]), "这条记录从开头显示，看得到是哪一条")
    app.do("page talk")

    label = view["capsule"]["text"]
    went = [app.do(f"click {label}")["run"]["shown"] for _ in range(4)]
    c(went == [*view["feed"]["mentions"], view["feed"]["mentions"][0]], f"标题上的「{label}」每点一次到下一件，最后回到第一件（{went}）")

    app.do(f"click {allow}")
    app.until(lambda s: len(s["run"]["mentions"]) == 2, "批准以后少一件")
    c(wait(lambda: pressed(first, "approval.granted"), "服务端记下批准") and not pressed(first, "approval.denied"), f"在负责人的对话里批准了 {first}，服务端记的是批准")
    c(run.wait_event("subtask.succeeded", subtask=first)["data"]["summary"] == "picked a1", f"{first} 的 Agent 收到的是「Allow once」，接着做完了")
    st = app.until(lambda s: settled(first) and settled(first) in s["texts"], "卡片换成处理结果", show=lambda s: s["texts"])
    command = "rm -f *_old*.csv && wc -l `ls *.tmp`"
    c(command in st["texts"], f"答完以后，卡片上的命令仍一个字不变（{[x for x in st['texts'] if 'csv' in x]}）")
    c(any(x["key"] == keys[second] for x in served(ctx, run.id)["cards"]), f"原地写着怎么处理的（{settled(first)}），{second} 的还在等")

    app.do("size 1024x768", "appearance dark", f"page subtask:{second}")
    st = app.until(lambda s: [r["key"] for r in s["run"]["conversations"].get(f"subtask:{second}", {}).get("requests", [])] == [keys[second]], f"{second} 的会话里，输入框上方是它的审批")
    st = app.do("shot asks-subtask")
    readable(c, st, {a["label"] for x in served(ctx, run.id)["cards"] if x["key"] == keys[second] for a in x["actions"]}, "子任务会话，1024×768，深色")
    reasoned(c, st, "子任务会话，1024×768，深色")
    c(drawn(app.picture("asks-subtask")), "子任务会话里的审批，深色，1024×768（asks-subtask.png）")
    app.do(f"press command-backspace subtask:{second}")
    app.until(lambda s: len(s["run"]["mentions"]) == 1, "拒绝以后少一件")
    c(wait(lambda: pressed(second, "approval.denied"), "服务端记下拒绝") and not pressed(second, "approval.granted"), f"在 {second} 的会话里按 Ctrl+Backspace，服务端记的是拒绝")
    c(run.wait_event("subtask.succeeded", subtask=second)["data"]["summary"] == "picked r1", f"{second} 的 Agent 收到的是「Reject」")

    app.do("size 720x480")
    label = served(ctx, run.id)["capsule"]["text"]
    st = app.do(f"click {label}")
    c(st["run"]["panel"] is None, "窄窗口里面板盖着对话时，去找等处理的事先关上面板")
    c(st["run"]["titleRoom"] >= 60 and not {"目标", "暂停", "停止"} & set(st["clickable"]), f"窄窗口里任务名还看得到，能做的事收进菜单（名字宽 {st['run']['titleRoom']}）")
    st = app.do("shot asks-narrow", "click 更多")
    c({"目标", "暂停", "停止"} <= set(st["clickable"]), "菜单里有「目标」「暂停」「停止」")
    app.do("shot-screen asks-narrow-menu", "key escape", "size 1024x768", "click 网盘")
    app.until(lambda s: not s["run"]["mentions"], "提问也答了")
    said = json.dumps(run.wait_event("question.answered", data__key=keys["lead"])["data"], ensure_ascii=False)
    c("网盘" in said and not served(ctx, run.id)["cards"], f"服务端收到的回答是「网盘」，没有再等用户的事（{said}）")
    st = app.until(lambda s: settled("lead") in s["texts"], "提问换成答复", show=lambda s: s["texts"])
    app.do("shot asks-over")
    c(drawn(app.picture("asks-over")), "都处理完以后（asks-over.png）")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


# The tools' names and the names of what they take: none of them is for the person to read.
TOOLS = ("orchestrate", "settle_questions", "board_post", "subtasks", "recommend", "depends_on", "still_open", "{\"", "\": ")


@scenario("team-said", beside=True)
def team_said(ctx, c):
    """负责人和协作者用协作工具做的事，在对话里都是写好的话：协作者问负责人是一张卡片，写着谁问谁、答了什么，不用你答的没有按钮；带话、不改各是一行，点名字打开那件活；挑错列出找到的问题；合并写着谁合的、改了几个文件、怎么撤回；都和服务端一致，看不到工具名、参数名和 JSON；浅色、深色和窄窗口"""
    t = team(ctx, {"T1": ["write:notes.md"], "T2": ["ask", "ok"], "C1": ["find:T1 find"], "C2": ["still:I2"], "lead-told": ["decline:I2", "ok"]})
    run = t.run("做一个账本，能导出")
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1200x780", f"open run:{run.id}")

    def drawn_rows(s):
        """What was done with the tools, as the app has it, by kind."""
        rows = s["run"]["conversations"]["member:lead"]["rows"] if s["run"] and s["run"]["loaded"] else []
        return [r["drawn"] for r in rows if r.get("drawn")]

    def shown(s, kind):
        return [d for d in drawn_rows(s) if kind in d]

    def posts(kind):
        rows = ctx.api("GET", f"{ctx.at(run.id)}/view?session=member:lead&detail=1&lang=zh")["sessions"]["member:lead"]["rows"]
        return [r["post"][kind] for r in rows if (r.get("post") or {}).get(kind)]

    def plain(s):
        """No name of a tool, nor anything of what it was called with, is on screen."""
        return [x for x in s["texts"] if any(name in x for name in TOOLS)]

    run.lead()
    run.orchestrate(*(subtask(id_, t.member(who), title=title) for id_, title, who, _ in WORK[:2]))
    st = app.until(lambda s: shown(s, "asked"), "协作者问负责人", show=drawn_rows)
    card = shown(st, "asked")[0]
    c(not card["you"] and "负责人" in card["asked"] and not card["answer"] and card["code"] and any(card["asked"] in x for x in st["texts"]), f"卡片写着谁问谁、第几号，不用你答（{card}）")
    c(not st["run"]["mentions"] and "回答" not in st["clickable"], "没有要你点的按钮")
    c(st["run"]["conversation"]["going"] is None, f"负责人这一轮还短，它在忙什么只写在开头（{st['run']['conversation']}）")
    app.do("shot said-asked")
    run.answer("T2", "用 SQLite，一个文件")
    st = app.until(lambda s: shown(s, "asked")[0]["answer"], "负责人答了", show=drawn_rows)
    card = shown(st, "asked")[0]
    c("用 SQLite，一个文件" in card["answer"] and any(card["answer"] in x for x in st["texts"]) and card["answer"] == posts("asked")[0]["answer"], f"同一张卡片写上了谁答的、答了什么（{card['answer']}）")
    run.wait_event("subtask.succeeded", subtask="T2")
    run.wait_event("subtask.succeeded", subtask="T1")
    # The lead's turn has grown past the window: what it is at stands at the end of the page too.
    st = app.until(lambda s: s["run"]["conversation"]["going"], "负责人这一轮的开头滚出去以后，页底写着它在忙", "size 1200x520", show=lambda s: s["run"]["conversation"])
    going = st["run"]["conversation"]["going"]
    c(going.startswith("正在工作 · ") and any(going.split(" · ")[0] in x for x in st["texts"]), f"页底那一行（{going}）")
    app.do("shot said-going", "size 1200x780")
    words = "把金额的单位写进说明"
    text, err = run.lead().call("send", {"to": "T1", "text": words})
    c(not err, f"负责人给 T1 带话（{text[:60]}）")
    st = app.until(lambda s: any(words in d["act"] for d in shown(s, "act")) or any(words in x for x in s["texts"]), "带的话写成一行", show=drawn_rows)
    c("打开 T1" in st["clickable"] and not plain(st), f"点名字能打开 T1，没有工具名和参数名（{shown(st, 'act')}，{plain(st)}）")
    app.do("shot said-told")
    app.until(lambda s: s["run"]["panel"] == "subtask:T1", "点名字，旁边打开 T1", "click 打开 T1", show=lambda s: s["run"]["panel"])
    app.do("page talk")
    wait(lambda: len(run.has("subtask.succeeded", subtask="T1")) == 2, "T1 又做完了", 60)

    run.finish("## 结论\n账本能用了，能导出。")
    st = app.until(lambda s: (s["run"]["delivery"] or {}).get("n") == 1, "挑过错，交付了", show=lambda s: s["run"]["delivery"])
    found = shown(st, "found")
    c(found and [i["text"] for i in posts("found")[0]["issues"]] == found[0]["issues"], f"挑错的人找到的问题列在卡片上，和服务端一致（{found}）")
    c(any("I2" in d["act"] and "不改" in d["act"] for d in shown(st, "act")), f"负责人不改的写成一行（{[d['act'] for d in shown(st, 'act')]}）")
    c(not plain(st), f"还是没有工具名和参数名（{plain(st)}）")
    app.do("shot said-found")

    run.say("这个先不管，合并吧 [merge]")
    st = app.until(lambda s: shown(s, "merged"), "合并了", show=drawn_rows)
    merged, there = shown(st, "merged")[0], posts("brought")[0]
    c((merged["merged"], merged["undo"]) == (there["title"], there["undo"]) and {there["title"], there["files"], there["undo"]} <= set(st["texts"]), f"合并的卡片写着谁合的、合到哪、改了几个文件、怎么撤回（{there}）")
    app.do("shot said-merged", "appearance dark", "shot said-merged-dark", "size 720x480", "shot said-merged-narrow", "appearance light", "size 1200x780")
    c(all(drawn(app.picture(f"said-{x}")) for x in ("asked", "told", "found", "merged", "merged-dark", "merged-narrow")), "提问、带话、挑错、合并，深色和窄窗口（said-asked.png、said-told.png、said-found.png、said-merged.png、said-merged-dark.png、said-merged-narrow.png）")
    st = app.do()
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("team-lines")
def team_lines(ctx, c):
    """群聊和协作者会话里的一行话：编号和后面的字之间有空；点字、点右边的空白都能展开，点名字只打开它；长的结论展开以后只在「原来 / 改成」里再写一次；窄面板里编号写全，先截长的那段话；合并卡片的「看改动」和标题对齐；中文、英文，浅色和深色"""
    t = team(ctx, {"T1": ["write:notes.md", "hold:redo"], "T2": ["hold:pages"] * 6, "C1": ["ok"]})
    run = t.run("做一个账本，能导出")
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1200x780", f"open run:{run.id}")

    def laid(s, where="conversation"):
        """The words drawn there and where, those of symbols left out."""
        return [x for x in (s["run"][where] or {}).get("laid", []) if not "\ue000" <= x["text"][0] <= "\uf8ff"]

    def after(words, text, begins):
        """The number `text` and the words drawn right after it, which begin so."""
        return next(((a, b) for a, b in zip(words, words[1:]) if a["text"] == text and b["text"].startswith(begins)), None)

    def spaced(pair):
        return pair is not None and abs(pair[0]["top"] - pair[1]["top"]) < 3 and 2 <= pair[1]["left"] - pair[0]["right"] <= 6

    def times(s, words):
        return sum(x["text"].startswith(words) for x in laid(s))

    run.lead()
    run.orchestrate(subtask("T1", t.member("han"), title="表结构和导出"), subtask("T2", t.member("su"), title="记账页面", deps=["T1"]))
    run.wait_event("subtask.succeeded", subtask="T1")
    text, err = t.fake.board(run.id, "T2").call("board_post", {"text": "页面的表头定了：日期、类别、金额"})
    c(not err, f"T2 写了进展（{text[:60]}）")
    st = app.until(lambda s: after(laid(s), "T2", "写了进展"), "群聊里写着 T2 的进展", show=laid)
    pair = after(laid(st), "T2", "写了进展")
    c(spaced(pair), f"编号 T2 和「写了进展」之间有空（{pair}）")
    app.do("shot lines-posted")

    def amend(words):
        text, err = run.lead().call("amend", {"subtask": "T1", "text": words})
        c(not err, f"负责人改了 T1 的结论（{text[:60]}）")

    amend("只导出今年的")
    app.until(lambda s: times(s, "只导出今年的") == 1, "改结论写成一行", show=laid)

    def clicked(where, opens, what):
        """One click, and what it leaves of the line."""
        app.do(where)
        app.until(lambda s: times(s, "改成") == opens, what, show=laid)

    clicked("mouse-beside 只导出今年的", 1, "点右边的空白，展开了")
    app.do("shot lines-opened")
    clicked("mouse-on 改了", 0, "点前面的字，收起来了")
    clicked("mouse-on 只导出今年的", 1, "点结论那几个字，又展开了")
    clicked("mouse 改了 T1 的结论：只导出今年的", 0, "点箭头，收起来了")
    st = app.until(lambda s: s["run"]["panel"] == "subtask:T1", "点行里的 T1，旁边打开它", "mouse 打开「T1」", show=lambda s: s["run"]["panel"])
    c(times(st, "改成") == 0, "那一行没有跟着展开")
    app.do("page talk")

    long = "导出接口改成按开票日期排序，不再按发票号排序；没有日期的单独列在最后，标成「没有日期」；金额一律保留两位小数，税额另起一列，合计写在最后一行，币种写在表头里。"
    amend(long)
    app.until(lambda s: any(x["cut"] for x in laid(s) if x["text"] == long), "长的结论在一行里截短", show=laid)
    app.do("mouse-on 导出接口改成")
    st = app.until(lambda s: times(s, "改成") == 1, "点那段话，展开了", show=laid)
    c(times(st, long[:12]) == 2 and sum(x["text"] == long and not x["cut"] for x in laid(st)) == 1, f"新结论除了那一行只写一次，写全（{[x for x in laid(st) if x['text'].startswith(long[:12])]}）")
    app.do("shot lines-long", "appearance dark", "shot lines-long-dark", "appearance light")

    text, err = run.lead().call("send", {"to": "T1", "text": "把金额的单位写进说明"})
    c(not err, f"T1 返工（{text[:60]}）")

    def narrow(app, shot, told, said):
        """In the panel, as narrow as the window makes it."""
        app.do("size 900x780", "page subtask:T2")
        st = app.until(lambda s: any(x["text"].startswith(told) for x in laid(s, "beside")) and any(x["text"].startswith(said[:12]) for x in laid(s, "beside")), "T2 的面板里写着上游返工和结论改了", show=lambda s: laid(s, "beside"))
        words = laid(st, "beside")
        number = [x for x in words if x["text"] == "T1"]
        c(len(number) >= 3 and not any(x["cut"] for x in number), f"窄面板里编号都写全（{number}）")
        c(any(x["cut"] for x in words if x["text"] == said), f"先截的是那段话（{[x for x in words if x['text'].startswith(said[:12])]}）")
        app.do(f"shot {shot}", "page talk", "size 1200x780")

    narrow(app, "lines-narrow", "Janus 告诉它", long)
    settings = host_windows.kept_settings(app.home, app.suite)
    app.quit()
    app = ctx.open(**{**settings, "janus.language": "en"})
    app.ready()
    app.do("appearance light", "size 1200x780", f"open run:{run.id}")
    st = app.until(lambda s: after(laid(s), "T2", "Posted progress") or after(laid(s), "T2", "posted progress"), "英文的群聊里写着 T2 的进展", "bring Open “T2”", show=laid)
    pair = after(laid(st), "T2", "Posted progress") or after(laid(st), "T2", "posted progress")
    c(spaced(pair), f"英文里编号后面也有空（{pair}）")
    app.do("shot lines-en")
    narrow(app, "lines-en-narrow", "Janus told it", long)

    t.fake.touch("redo")
    t.fake.touch("pages")
    run.finish("账本能用了，能导出。")
    app.until(lambda s: (s["run"]["delivery"] or {}).get("n") == 1, "交付了", show=lambda s: s["run"]["delivery"])

    def merged(s):
        """The title of what was brought to the branch, and 「看改动」 on its card."""
        words = laid(s)
        at = next((i for i, x in enumerate(words) if x["text"].endswith("to main")), None)
        return at is not None and next(((words[at], x) for x in words[at:] if x["text"] == "Changes"), None)

    st = app.until(merged, "合并的卡片上可以看改动", show=laid)
    title, link = merged(st)
    c(abs(link["left"] - title["left"]) <= 1, f"「看改动」和标题对齐（{title}，{link}）")
    app.do("wheel 2", "shot lines-delivered")
    c(all(drawn(app.picture(f"lines-{x}")) for x in ("en", "en-narrow", "delivered")), "截图都画出来了")
    st = app.do()
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("team-review", beside=True)
def team_review(ctx, c):
    """任务交付以后在它自己的页面上审阅：对话里是交付卡，「看改动」打开旁边的改动，子任务的「产出」和「产出」一页打开它的改动和文件；留下的提问在卡片上答；对话里也能看改动"""
    t = team(ctx, {"T1": ["write:notes.md"], "T2": ["ok"]})
    run = t.run("做一个账本，能导出")
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1200x780", f"open run:{run.id}")
    lead = run.lead()
    # The two work at once, and the agent writes the file without saying so: owning it is what
    # makes the change T1's rather than that of whichever of them ends first.
    owns = {"T1": {"owns": ["notes.md"]}}
    text, refused = lead.call("orchestrate", {"subtasks": [subtask(id_, t.member(who), **more, **owns.get(id_, {}), title=title) for id_, title, who, more in WORK[:2]]})
    c(not refused, f"负责人派了两件活（{text[:60] if refused else '已接受'}）")
    st = app.do("click 改动", "click 产出")
    c(st["run"]["panel"] == "files", "还没做出东西时，两页都能打开")
    for id_ in ("T1", "T2"):
        run.wait_event("subtask.succeeded", subtask=id_)
    keep = "金额一律用分存。"
    text, refused = lead.call("remember", {"kind": "decision", "title": "金额的单位", "hook": "存分", "body": "金额用分存，避免小数误差。", "shared_context": keep})
    c(not refused, f"负责人建议把一条写进共享资料（{text[:60] if refused else '已接受'}）")
    # The team kept is another one now: whoever is on this task is a team of its own.
    kept = next(x for x in ctx.api("GET", "/api/setup?lang=zh")["presets"] if x["id"] == "ledger")
    ctx.api("POST", "/api/setup/presets", {**kept, "seats": [s for s in kept["seats"] if s.get("employee") != t.member("su")]})
    _, refused = lead.call("ask", {"question": "要不要顺便发版？", "options": ["发", "先不发"]})
    c(not refused, "负责人留下一个提问")
    run.finish("## 结论\n账本能用了，能导出。")

    st = app.until(lambda s: (s["run"]["delivery"] or {}).get("n") == 1 and s["run"]["delivery"]["decisions"] == 1, "交付出现在页面上", show=lambda s: s["run"]["delivery"])
    view = served(ctx, run.id)
    shown = {view["page"]["changes"]["files"], view["page"]["headings"]["decisions"], *view["review"]["mergeNote"]}
    c(shown <= set(st["texts"]) and "看改动" in st["clickable"], f"对话里的交付卡和服务端一致（缺 {shown - set(st['texts'])}）")
    app.do("page talk", "shot review")
    c(drawn(app.picture("review")), "交付以后的任务页（review.png）")
    made = view["deliveries"][-1]["seq"]
    app.do(f"click 事件 {made}，在审计日志中查看")
    st = app.until(lambda s: s["run"]["audit"] and made in s["run"]["audit"]["rows"], "审计日志读到了", show=lambda s: s["run"]["audit"])
    c((st["run"]["panel"], st["run"]["audit"]["open"]) == ("audit", made) and any(f'"seq": {made}' in x and '"run.delivered"' in x for x in st["texts"]), "点交付卡上的时间，审计日志打开在这次交付上，列着它的原始记录（review-event.png）")
    st = app.do("shot review-event")
    c(any(x.startswith(f"{made} ") for x in st["whole"]), "这条记录从开头显示，看得到是哪一条")
    app.do("page talk")
    whole = next(d["path"] for d in view["page"]["inspector"]["diffs"] if d["kind"] == "run_changes")
    st = app.do("click 看改动")
    st = app.until(lambda s: any("notes.md" in x for x in s["texts"] + s["clickable"]), "改动里有 notes.md", show=lambda s: s["texts"])
    c(st["run"]["panel"] == "changes" and st["run"]["changes"] == whole, "「看改动」打开旁边的改动，是整个任务的")
    app.do("shot review-changes")
    c(drawn(app.picture("review-changes")), "旁边的改动（review-changes.png）")

    one = next(o for o in next(x for x in view["subtasks"] if x["id"] == "T1")["outputs"] if o["kind"] == "subtask_changes")
    st = app.do("page subtask:T1", "click 结果")
    line = next(x for x in st["clickable"] if x.startswith(one["name"]))
    st = app.do("shot review-result", f"click {line}")
    c(st["run"]["panel"] == "changes" and st["run"]["changes"] == one["path"], f"从 T1 的「结果」里打开它自己的改动（{line}）")
    st = app.do("click 看改动")
    c(st["run"]["changes"] == whole, "再从交付卡打开，回到整个任务的")

    st = app.do("click 产出", "appearance dark", "shot review-files")
    made = view["page"]["inspector"]
    names = {x["name"] for x in (*made["files"], *made["delivered"], *made["written"])}
    c(all(any(b.startswith(n) for b in st["clickable"]) for n in names) and (names or "它写的文档、网页和报告会出现在这里。" in st["texts"]), f"「产出」列出的和服务端一致（{sorted(names)}，review-files.png）")

    st = app.do("page talk")
    c({"加入共享资料…", "存为预设"} <= set(st["clickable"]) and f"· {keep}" in st["texts"], "卡片上有负责人的建议和「存为预设」")
    app.do("click 加入共享资料…")
    st = app.until(lambda s: s["sheet"] == "shared-context:ledger" and "保存" in s["clickable"], "打开共享资料，多了这一条")
    was = lambda: next(p for p in ctx.api("GET", "/api/setup?lang=zh")["projects"] if p["id"] == "ledger")["sharedContext"]
    c(keep not in was(), "保存之前什么都没写")
    app.do("shot review-context", "click 保存")
    wait(lambda: keep in was(), "保存以后，服务端的共享资料有了这一条")
    app.until(lambda s: not s["sheet"], "共享资料关上")
    st = app.do("click 存为预设")
    c(st["sheet"] == "preset", "「存为预设」打开这支队伍的预设")
    app.do("shot review-preset", "close-sheet")

    app.do("page talk", "size 1024x768", "shot review-dark", "click 先不发")
    app.until(lambda s: s["run"]["delivery"]["decisions"] == 0, "答过的提问从卡片上消失")
    c(run.wait_event("question.answered")["data"]["answer"] == "先不发" and drawn(app.picture("review-dark")), "在交付卡上答了留下的提问，服务端收到；深色，1024×768（review-dark.png）")

    chat = ctx.open_chat(t.member("han"))
    app.do(f"open solo:{chat.id}")
    chat.act("message", text="记一笔 [change extra.md]", member="lead")
    app.until(lambda s: s["run"]["id"] == chat.id and s["run"]["edited"] and "看改动" in s["clickable"], "对话里列出改的文件")
    st = app.do("click 看改动", "shot review-chat")
    c(st["run"]["panel"] == "changes" and any("extra.md" in x for x in st["clickable"]), "对话也能在旁边看它改了什么（review-chat.png）")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("team-audit")
def team_audit(ctx, c):
    """任务的审计日志：Ctrl+4 打开，规则和事件都和服务端一致，按类别和子任务筛选，点开一条看原始记录；新的事件接着出现；从子任务的「经过」和菜单里也能打开"""
    t = team(ctx, {"T1": ["ok"], "T2": ["hold:t2-go"]})
    run = t.run("做一个账本，能导出")
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1200x780", f"open run:{run.id}")
    lead = run.lead()
    text, refused = lead.call("orchestrate", {"subtasks": [subtask(id_, t.member(who), **more, title=title) for id_, title, who, more in WORK[:2]]})
    c(not refused, f"负责人派了两件活（{text[:60] if refused else '已接受'}）")
    run.wait_event("subtask.succeeded", subtask="T1")
    run.wait_event("attempt.started", subtask="T2")

    log = lambda: ctx.api("GET", f"/api/runs/{run.id}")["events"]
    caught = lambda s: s["run"]["audit"] and s["run"]["audit"]["events"] == log()[-1]["seq"]
    st = app.do("key ctrl-4")
    c(st["run"]["panel"] == "audit", "Ctrl+4 打开审计日志")
    st = app.until(caught, "每条事件都读到了", show=lambda s: s["run"]["audit"])
    line = served(ctx, run.id)["auditLine"]
    c(st["run"]["audit"]["ok"] == line["ok"] and line["text"] in st["texts"], f"规则那一行和服务端一致（{line['text']}）")
    app.do("shot audit")
    c(drawn(app.picture("audit")), "审计日志（audit.png）")

    of = ctx.api("GET", "/api/meta")["auditCategories"]
    app.do("click 事件类别：全部", "click 消息")
    st = app.until(lambda s: s["run"]["audit"]["category"] == "messages", "只看消息")
    c(st["run"]["audit"]["rows"] == [e["seq"] for e in log() if of.get(e["type"]) == "messages"], f"类别是服务端分的（{len(st['run']['audit']['rows'])} 条）")

    st = app.do("page subtask:T1", "click 经过", "click 在审计日志中查看")
    mine = [e for e in log() if e.get("subtask") == "T1" or (e.get("data") or {}).get("target") == "T1"]
    c(st["run"]["panel"] == "audit" and st["run"]["audit"]["category"] == "all" and st["run"]["audit"]["rows"] == [e["seq"] for e in mine], f"从 T1 的「经过」打开，列出 T1 的 {len(mine)} 条事件")
    one = next(e for e in mine if e["type"] == "subtask.succeeded")
    st = app.do("click " + next(x for x in st["clickable"] if x.startswith(f"{one['seq']} ")))
    c(st["run"]["audit"]["open"] == one["seq"] and any(f'"seq": {one["seq"]}' in x and '"subtask.succeeded"' in x for x in st["texts"]), "点开一条，是它的原始记录")
    app.do("size 1024x768", "appearance dark", "shot audit-event")
    c(drawn(app.picture("audit-event")), "点开的事件，深色，1024×768（audit-event.png）")

    app.do("page talk", "click 更多", "click 查看审计日志")
    before = app.until(caught, "从菜单打开的是全部事件")["run"]["audit"]["events"]
    t.fake.touch("t2-go")
    run.wait_event("subtask.succeeded", subtask="T2")
    st = app.until(caught, "新的事件接着出现")
    c(st["run"]["audit"]["events"] > before and st["run"]["audit"]["rows"] == [e["seq"] for e in log()][:st["run"]["audit"]["events"]], f"没有漏，也没有重复（{before} → {st['run']['audit']['events']} 条）")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")


@scenario("team-replay")
def team_replay(ctx, c):
    """回放：从审计日志里的一条事件回到当时，页面和服务端那时的样子一致，什么都不能做；左右键一条一条走；那时还没有的子任务说明白；Esc 回到实时"""
    t = team(ctx, {"T1": ["ok"], "T2": ["ok"]})
    run = t.run("做一个账本，能导出")
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1200x780", f"open run:{run.id}")
    lead = run.lead()
    text, refused = lead.call("orchestrate", {"subtasks": [subtask(id_, t.member(who), **more, title=title) for id_, title, who, more in WORK[:2]]})
    c(not refused, f"负责人派了两件活（{text[:60] if refused else '已接受'}）")
    for id_ in ("T1", "T2"):
        run.wait_event("subtask.succeeded", subtask=id_)
    run.finish("## 结论\n账本能用了，能导出。")
    app.until(lambda s: (s["run"]["delivery"] or {}).get("n") == 1, "交付出现在页面上", show=lambda s: s["run"]["delivery"])

    at = run.wait_event("attempt.started", subtask="T1")["seq"]
    then = lambda seq: ctx.api("GET", f"/api/runs/{run.id}/view?lang=zh&until={seq}")
    st = app.do("key ctrl-4")
    st = app.until(lambda s: any(x.startswith(f"{at} ") for x in s["clickable"]), "日志里有 T1 开工的那条", show=lambda s: s["run"]["audit"])
    app.do("click " + next(x for x in st["clickable"] if x.startswith(f"{at} ")), "click 回放到这里")
    as_then = lambda seq: lambda s: s["run"]["replay"] == seq and pills(s["run"]["subtasks"]) == pills(then(seq)["subtasks"]) and s["run"]["delivery"] is None
    st = app.until(as_then(at), "页面回到那一条事件", show=lambda s: [s["run"]["replay"], s["run"]["subtasks"]])
    c("回放" in st["texts"] and any(x.startswith(f"{at} / ") for x in st["texts"]), f"写着在回放第几条，子任务和服务端那时一致（{pills(st['run']['subtasks'])}）")
    c(not st["run"]["conversations"]["member:lead"]["enabled"] and not {"暂停", "停止", "加人或换人"} & set(st["clickable"]), "什么都不能做")
    app.do("shot replay")
    c(drawn(app.picture("replay")), "回放中的任务页（replay.png）")

    app.do("key right")
    app.until(as_then(at + 1), "→ 到下一条", show=lambda s: s["run"]["replay"])
    app.do("key left 2")
    app.until(as_then(at - 1), "← 往回两条", show=lambda s: s["run"]["replay"])
    app.do("page subtask:T1", "page replay:1")
    app.until(lambda s: "在当前回放位置，这个子任务还不存在。" in s["texts"], "第一条事件时还没有 T1", show=lambda s: s["texts"])
    st = app.do("size 720x480", "appearance dark", "shot replay-narrow")
    c(drawn(app.picture("replay-narrow")) and not any("回到实时" in x for x in st["beyond"]), "窄窗口，深色，「回到实时」整个看得到（replay-narrow.png）")
    app.do("size 1024x768")

    app.do("key escape")
    st = app.until(lambda s: s["run"]["replay"] is None and s["run"]["delivery"] and pills(s["run"]["subtasks"]) == pills(served(ctx, run.id)["subtasks"]), "Esc 回到实时，交付又在了", show=lambda s: [s["run"]["replay"], s["run"]["delivery"]])
    c(st["run"]["panel"] == "subtask:T1" and "回到实时" not in st["clickable"], "面板还开着，回放的一行收起来了")
    c(not st["unknown"] and not st["problems"], f"没有不认的命令，没有出错（{st['unknown']}{st['problems']}）")
