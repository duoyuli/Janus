"""A team's task: its board, everyone's sessions, and what the person can do to it."""

import os

from app import drawn
from lib import subtask, wait
from scenarios import leave, scenario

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
    c(talks["subtask:T1"]["draft"] == "" and talks["member:lead"]["draft"] == "等会儿再说", "在 T1 的会话里说一句，韩松的 Agent 收到了；给负责人写了一半的还在")
    app.do("shot subtask-said")
    st = app.do("click 要求", "shot subtask-brief")
    c("T1 的结果写清楚" in st["texts"] and any("派的活" in x for x in st["texts"]), "「要求」写着谁派的、验收标准（subtask-brief.png）")
    st = app.do("click 结果")
    c("还没有结果。" in st["texts"], "还没做完，「结果」里说还没有")

    st = app.do("click 韩松")
    st = app.until(lambda s: s["run"]["panel"] == "member:ledger-han" and "子任务 2" in s["clickable"], "右边换成韩松")
    st = app.do("click 子任务 2", "shot member")
    c(sum(x == "导入旧账本" for x in st["texts"]) >= 1 and "写后端代码" in st["texts"], "韩松的职责、派给他的两件活（member.png）")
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
    wait(lambda: pills(work()["subtasks"])["T1"] == "完成" or work()["subtasks"][0]["status"] == "done", "T1 做完", 60)
    st = app.until(lambda s: pills(s["run"]["subtasks"]) == pills(work()["subtasks"]), "页面跟上")
    c(not any(x["id"] == "T3" and x["attempts"] for x in st["run"]["subtasks"]), f"暂停时已开工的 T1 照常做完，等它的 T3 不开工（{pills(st['run']['subtasks'])}）")
    app.do("shot paused")
    app.do("click 继续")
    app.until(lambda s: any(x["id"] == "T3" and x["attempts"] for x in s["run"]["subtasks"]), "T3 开工")
    c(work()["run"]["paused"] is not True, "点「继续」，T3 接着开工")

    waits = t.run("出一份月报").id
    st = app.do(f"open run:{waits}")
    st = app.until(lambda s: s["run"]["id"] == waits and s["run"]["loaded"] and "取消任务" in s["clickable"], "排队的任务打开了")
    c(st["run"]["status"] == "queued" and "出一份月报" in st["texts"] and "马上开工" in st["clickable"], "同时只做一个任务：第二个写着在排队、为什么等，可以马上开工")
    app.do("shot queued")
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
