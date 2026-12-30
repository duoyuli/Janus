"""The steward passing the person's work on to a project's team:
drafts waiting for the person's go, a goal dispatched and what its run asks and delivers coming back into the
conversation, and a project whose work goes without that go, with the stand-in sidecar and team."""

import json

import system
from app import drawn
from lib import subtask, wait
from scenarios import listed as in_sidebar, scenario
from scenarios.steward import ask, call, press, same_view, shot
from stand_in_steward import stand_in_sidecar


@scenario("steward_teams", own=True, budget=60)
def steward_teams(ctx, c):
    """管家把事交给项目的团队：管家页的「今天」按五步说明怎样交活，写明管家看到什么、发给谁；新建的项目不用打开什么，管家就能在里面起草，「让管家直接开工」默认关着；对话里和「今天」列出草稿，用户回复「派N」后任务进派发队列，来源是管家，目标里分开写着用户的原话和管家补充的背景，任务记录里标着来自管家；负责人的提问、协作者的批准请求、交付由 Janus 写成团队消息进对话，用户回答「提问 #1」经管家转给负责人，用自然语言回复「等你审批 #2」时管家按用户选的选项批准；草稿也能在应用里改过目标再派出，对话里随即写一句派给了哪个任务，再回「派N」说它已经派出，「不派」不派；「今天」列出最近交出去的任务；管家记下的跟进认出是哪个项目的事，用户在应用里看过 Janus 写好的目标后一键派出，只派一次，跟进写着那个任务的状态；在项目页打开「让管家直接开工」后，管家直接派出，不留草稿，同一句话只派一次，回答下面写着派了什么、能打开和停止那个任务，点「停止」任务就停下；临时对话仍先起草；关掉后又先起草；应用显示的每一块都和服务端的视图一致"""
    with ctx.private("steward-teams") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    page = lambda name: ("open steward", "steward-tab " + name)
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-teams-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    t = ctx.team("site", members=("m1",), script={"T1": ["permission"]})
    ws = t.project["id"]
    runs = lambda: [r for r in ctx.api("GET", f"/api/records?project={ws}")["records"] if r.get("origin") == "steward"]

    # What is handed off, on the panel's 今天: how it goes, then what it dispatched (nothing yet). Work
    # in a new project waits for the person's go.
    pick = lambda a: {k: a["projects"][k] for k in ("flow", "rows", "note", "dispatched")}
    st = same_view(ctx, "应用的「今天」和服务端一致", pick, *page("today"))
    handoffs = st["steward"]["projects"]
    if app:
        c(st["stewardTab"] == "today" and st["settings"] is False, "应用：交活在管家页的「今天」，不在设置里")
    c([x["title"] for x in handoffs["flow"]] == ["你说一句", "管家选项目、选谁来做、写目标", "先写成草稿，等你确认", "做完了，消息回到对话", "其他任务，也能问、也能推"],
      "「交活」按五步写出流程")
    auto = lambda: next(r for r in pick(server())["rows"] if r["id"] == ws)["autoDispatch"]
    c([(r["name"], r["autoDispatch"]) for r in handoffs["rows"]] == [("site", False)], "每个项目一行，新建的项目派活要用户确认")
    c("做事的 Agent 的模型" in handoffs["note"] and handoffs["dispatched"] == [],
      f"写明管家看到什么、什么发给谁（{handoffs['note'][:40]}）；还没有派出的任务")
    code, text = ctx.api_error("PUT", "/api/steward/settings", {"autoDispatch": {"site-nowhere": True}})
    c(code == 400, f"不存在的项目打不开（{code}：{text[:40]}）")
    code, text = ctx.api_error("PUT", "/api/steward/settings", {"projects": {ws: False}})
    c(code == 400, f"管家能不能动这个项目没有开关了，存它被拒绝（{code}：{text[:40]}）")
    drafts = lambda a: a["projects"]["drafts"]

    # A draft first, sent once the person replies 「派N」: a goal run from the steward, the
    # person's words apart from its guess.
    ask(ctx, "把首页改成深色，周四给客户演示", call("dispatch", {"project": ws, "goal": "首页改成深色\n周四演示用", "context": "用户周四要给客户演示", "who": t.preset["name"]}))
    st = same_view(ctx, "应用的对话上方列出草稿", drafts, *page(""), want=bool)
    d = drafts(st["steward"])[0]
    c(runs() == [] and d["title"] == "首页改成深色" and "把首页改成深色，周四给客户演示" in d["words"] and "why" not in d,
      "管家先起草，草稿写着原话，没有派出")
    c((d["target"], d["projectName"], d["who"], d["whoName"]) == ("team", "site", {"preset": t.preset["id"]}, t.preset["name"]),
      f"管家写了交给哪个团队，草稿就交给它（{d['to']} · {d['whoName']}）")
    ask(ctx, f"派{d['code']}")
    sent = runs()
    c(len(sent) == 1 and sent[0]["dispatchKey"].startswith("steward:") and drafts(server()) == [],
      f"回复「派{d['code']}」后派出一个目标，来源是管家，key 是那条消息（{[r.get('dispatchKey') for r in sent]}）")
    r = ctx.run(sent[0]["id"])
    r.fake = t.fake
    goal = r.detail()["run"]["goal"]
    c(goal.startswith("首页改成深色") and "用户的原话" in goal and "把首页改成深色，周四给客户演示" in goal and "管家补充的背景" in goal,
      "目标里先是管家写的目标，再是 Janus 抄入的用户原话，最后是写明是推测的背景")
    c(r.has("run.queued", actor="steward"), "进派发队列时记下是管家派的")
    st = same_view(ctx, "「今天」列出派出的任务", pick, *page("today"), want=lambda p: p["dispatched"])
    listed = st["steward"]["projects"]["dispatched"]
    c([x["run"] for x in listed] == [r.id] and listed[0]["to"] == "「site」项目" and listed[0]["title"] == "首页改成深色" and listed[0]["via"] == "Janus 应用",
      f"「交出去的」列出这个任务：标题、项目、从哪里说的和状态（{listed[0]['state']}）")
    shot(ctx, c, "steward-teams-page", "应用：「今天」画出来了（steward-teams-page.png）", "open steward", "steward-tab today")
    if app:
        app.until(lambda s: in_sidebar(s, ws)[r.id]["origin"] == "steward", "项目的任务标着来自管家", f"open project:{ws}")
        app.do(f"open project:{ws}", "shot steward-teams-project")
        c(drawn(app.picture("steward-teams-project")), "应用：项目里这个任务标着来自管家，项目页画出来了（steward-teams-project.png）")

    # The lead asks; Janus writes it into the conversation, numbered; the person's answer goes back.
    lead = r.lead()
    text, err = lead.call("ask_user", {"question": "深色用纯黑还是深灰？", "why": "要看用户的品牌", "options": ["纯黑", "深灰"]})
    c(not err, "负责人用 ask_user 把问题交给用户")
    notes = lambda a: [(m["text"], m["parts"]) for m in a["messages"] if m["kind"] == "team"]
    st = same_view(ctx, "应用的对话里有团队的提问", notes, *page(""), want=bool)
    text, parts = notes(st["steward"])[0]
    c(parts["src"] == "提问 #1" and "「site」项目" in parts["head"] and parts["run"] == r.id and "深色用纯黑还是深灰？" in text and "A. 纯黑" in text,
      f"提问写成「提问 #1」的团队消息：项目、问题和选项，能打开任务（{parts}）")
    shot(ctx, c, "steward-teams-question", "应用：团队提问的卡片画出来了（steward-teams-question.png）", "open steward", "steward-tab")
    ask(ctx, "#1 深灰", call("answer_run", {"n": 1, "answer": "深灰"}))
    answered = r.wait_event("question.answered")
    c("深灰" in str(answered.get("data")), "用户的回答经管家转给负责人")

    # A collaborator asks for approval: the note lists the options to reply to in words, and the
    # option the person picked goes back.
    r.orchestrate(subtask("T1", t.member("m1")))
    st = same_view(ctx, "应用的对话里有等你审批", notes, *page(""), want=lambda n: len(n) == 2)
    text, parts = notes(st["steward"])[1]
    c(parts["src"] == "等你审批 #2" and "rm -rf build" in text and "A. 允许一次" in text and "B. 始终允许" in text
      and "回复时带上 #2" in text and system.here("只能在 Mac 上") not in text,
      f"批准写成「等你审批 #2」的团队消息：命令和带字母的选项，回复时带上 #2（{text[-80:]}）")
    shot(ctx, c, "steward-teams-approval", "应用：等你审批的卡片画出来了（steward-teams-approval.png）", "open steward", "steward-tab")
    said = ask(ctx, "#2 始终允许吧", call("answer_run", {"n": 2, "choice": "B"}))
    granted = r.wait_event("approval.granted", subtask="T1")
    c("Always allow" in str(granted), f"用户在对话里说的选项经管家批准（{str(said)[:60]}）")

    r.finish("结论：首页改成了深灰的深色主题。")
    st = same_view(ctx, "应用的对话里有交付", notes, *page(""), want=lambda n: len(n) == 3)
    text, parts = notes(st["steward"])[2]
    c(parts["src"] == "交付" and "首页改成了深灰的深色主题" in text, "交付写成团队消息，带着结论")
    shot(ctx, c, "steward-teams-delivered", "应用：交付的卡片画出来了（steward-teams-delivered.png）", "open steward", "steward-tab")

    # A draft sent from the app with its goal edited.
    ask(ctx, "再加一个暗色切换", call("dispatch", {"project": ws, "goal": "加一个暗色切换", "who": t.preset["name"]}))
    st = same_view(ctx, "应用的对话上方列出草稿", drafts, *page(""), want=bool)
    d = drafts(st["steward"])[0]
    c(len(runs()) == 1 and d["title"] == "加一个暗色切换" and "再加一个暗色切换" in d["words"],
      "又一张草稿：写着原话，没有派出")
    if app:
        st = app.do("open steward", "steward-tab", f"steward-draft-show {d['id']}",
                    f"steward-draft-edit {d['id']} " + json.dumps({"goal": "加一个暗色切换，放在页头右边"}, ensure_ascii=False), "shot steward-teams-draft")
        mine = next(x for x in st["stewardDrafts"] if x["id"] == d["id"])
        c(mine["goal"] == "加一个暗色切换，放在页头右边" and mine["project"] == ws and drawn(app.picture("steward-teams-draft")),
          "应用：在对话的草稿卡片上改了目标，还是交给这个项目（steward-teams-draft.png）")
    press(ctx, "steward-dispatch-draft " + d["id"],
          "POST", f"/api/steward/dispatches/{d['id']}/send", {"goal": "加一个暗色切换，放在页头右边"})
    sent = runs()
    edited = next((x for x in sent if x["id"] != r.id), None)
    c(edited is not None and ctx.run(edited["id"]).detail()["run"]["goal"].startswith("加一个暗色切换，放在页头右边") and drafts(server()) == [],
      "在应用里改过目标再派出：派出的是改过的目标，草稿没了")
    # Sent from the app, it is said in the conversation, so the steward does not take it for one
    # still waiting; named again, the person hears where it went.
    noted = lambda a: [m["text"] for m in a["messages"] if m["kind"] == "reply" and "已在应用里派出" in m["text"]]
    st = same_view(ctx, "应用的对话里写着草稿已在应用里派出", noted, *page(""), want=bool)
    line = noted(st["steward"])[0]
    c(line.startswith(f"草稿 {d['code']} 已在应用里派出：") and edited["id"] in line, f"在应用里派出后，对话里写一句派给了哪个任务（{line[:50]}）")
    again = ask(ctx, f"派{d['code']}")
    text = next(m["text"] for m in server()["messages"] if m["id"] == again["id"])
    c(text.startswith(f"草稿 {d['code']} 已经派出了") and edited["id"] in text and len(runs()) == len(sent),
      f"再回复「派{d['code']}」，说它已经派给了哪个任务，不再派（{text[:50]}）")

    # A draft answered in the conversation: 「派N」 sends it, 「不派」 lets it go; neither wakes the model.
    ask(ctx, "顺便把页脚也改了", call("dispatch", {"project": ws, "goal": "页脚也改成深色", "who": t.preset["name"]}))
    code = drafts(server())[0]["code"]
    before = len(runs())
    ask(ctx, f"派{code}")
    c(len(runs()) == before + 1 and drafts(server()) == [], f"在对话里回复「派{code}」，草稿派出")
    ask(ctx, "再把登录页改了", call("dispatch", {"project": ws, "goal": "登录页也改成深色", "who": t.preset["name"]}))
    ask(ctx, "不派")
    c(len(runs()) == before + 1 and drafts(server()) == [], "只有一张草稿时回复「不派」，不派出")
    # A follow-up it noted for this project: the person reads the goal Janus wrote and sends it in one
    # step, from the app; it goes once, and the follow-up then says how its run stands.
    ask(ctx, "记一下", call("add_follow_up", {"text": "周五前把首页改版的说明发给客户", "due": "2099-01-01", "project": "site"}))
    follow_ups = lambda a: a["followUps"]["open"]
    st = same_view(ctx, "应用的跟进和服务端一致", follow_ups, *page("followUps"), want=bool)
    f = follow_ups(st["steward"])[0]
    c(f["project"] == {"id": ws, "name": "site"} and f["sent"] is None and f["goal"].startswith("周五前把首页改版的说明发给客户") and "截止" in f["goal"],
      f"管家记下一条跟进，认出是 site 项目的事；派出前的目标由 Janus 写好（{f['goal'][:40]}）")
    c(ctx.api_error("POST", "/api/steward/follow-ups/" + f["id"] + "/send", {"project": ws, "goal": " "})[0] == 400, "目标是空的派不出去")
    team = {"preset": t.preset["id"]}
    if app:
        st = app.do("open steward", "steward-tab followUps", "steward-follow-up-send " + f["id"])
        c(st["stewardSend"]["who"] == {"agent": t.member_agent["id"]} or st["stewardSend"]["who"] == {"agent": t.lead_agent["id"]},
          f"应用：没说交给谁时，先选好项目默认的 Agent（{st['stewardSend']['who']}）")
        st = app.do(f"steward-follow-up-to {ws} {json.dumps(team)}", "shot steward-follow-up-send")
        c((st.get("stewardSend") or {}).get("id") == f["id"] and st["stewardSend"]["goal"] == f["goal"] and drawn(app.picture("steward-follow-up-send")),
          "应用：点「派给 site」先看到 Janus 写好的目标（steward-follow-up-send.png）")
    before = len(runs())
    press(ctx, "steward-follow-up-confirm", "POST", f"/api/steward/follow-ups/{f['id']}/send", {"project": ws, "who": team, "goal": f["goal"]})
    wait(lambda: len(runs()) == before + 1, "跟进派成目标", 30)
    goal = next(x for x in runs() if x["dispatchKey"] == "follow-up:" + f["id"])
    c(ctx.run(goal["id"]).detail()["run"]["goal"] == f["goal"], "派出的目标就是用户看过的那段，来源是管家，key 是这条跟进")
    st = same_view(ctx, "应用的跟进写着派出的任务", follow_ups, *page("followUps"), want=lambda fs: fs[0]["sent"])
    sent = follow_ups(st["steward"])[0]["sent"]
    c(sent["run"] == goal["id"] and sent["to"] == "「site」项目" and sent["open"] == "看任务" and sent["line"],
      f"派出后跟进写着派给了哪个项目、那个任务现在怎样：{sent['to']} · {sent['line']}")
    c(ctx.api_error("POST", "/api/steward/follow-ups/" + f["id"] + "/send", {"project": ws, "goal": f["goal"]})[0] == 400 and len(runs()) == before + 1,
      "一条跟进只派一次")
    shot(ctx, c, "steward-follow-up-sent", "应用：派出后的跟进画出来了（steward-follow-up-sent.png）", "open steward", "steward-tab followUps")

    # Turned on for the project, what the person asks goes at once and once, with what went under
    # the answer, to open and to stop; a temporary chat still waits, and so does the project once
    # it is turned off.
    press(ctx, f"steward-auto-dispatch {ws} on", "PUT", "/api/steward/settings", {"autoDispatch": {ws: True}})
    c(auto() is True, "打开「让管家直接开工」，服务端存下了")
    if app:
        app.do(f"open project:{ws}", "shot steward-auto-project")
        c(drawn(app.picture("steward-auto-project")), "应用：项目页的「管家」一节画出来了（steward-auto-project.png）")
        app.do("guide-language en", f"open project:{ws}", "shot steward-auto-project-en")
        c(drawn(app.picture("steward-auto-project-en")), "应用：英文的这一节也画出来了（steward-auto-project-en.png）")
        app.do("guide-language zh-Hans")
    # The lead keeps at this one, with its go taken away: it is still there to stop.
    t.fake.remove("lead-go")
    before = {x["id"] for x in runs()}
    goal = {"project": ws, "goal": "页头加一个搜索框", "who": t.preset["name"]}
    reply = ask(ctx, "页头加个搜索框，直接做", call("dispatch", goal), call("dispatch", goal))
    new = [x for x in runs() if x["id"] not in before]
    c(len(new) == 1 and drafts(server()) == [], f"管家直接派出，没有草稿；同一句话派两次也只有一个任务（{len(new)} 个）")
    mark = lambda a: next(m["kept"] for m in a["messages"] if m["id"] == reply["id"])
    st = same_view(ctx, "应用的回答下面写着派了什么", mark, *page(""), want=lambda k: len(k) == 1)
    k = mark(st["steward"])[0]
    c(k["text"] == "交给「site」项目：页头加一个搜索框" and k["run"] == new[0]["id"] and k["open"] == "打开任务" and k["canUndo"] and k["undo"]["do"] == "停止",
      f"回答下面写着派了什么、交给谁，能打开任务、能停止（{k['text']}）")
    said = next(m["text"] for m in server()["messages"] if m["id"] == reply["id"])
    c("已经派出，不是草稿" in said and "已经在这个项目里交给过团队了" in said, f"管家得知已经派出，第二次没有再派（{said[:60]}）")
    shot(ctx, c, "steward-auto-sent", "应用：直接派出后的对话画出来了（steward-auto-sent.png）", "open steward", "steward-tab")
    # One still being set up cannot be stopped yet.
    wait(lambda: ctx.run(new[0]["id"]).status() != "starting", "直接派出的任务开工", 30)
    press(ctx, "steward-undo " + k["id"], "POST", f"/api/steward/activity/{k['id']}/undo")
    wait(lambda: ctx.run(new[0]["id"]).status() == "cancelled", "停下直接派出的任务", 30)
    st = same_view(ctx, "应用写着已停止", mark, *page(""), want=lambda k: k[0]["undone"])
    c(mark(st["steward"])[0]["undo"]["done"] == "已停止", "点「停止」，任务停下，写着已停止")
    ask(ctx, "查一下搜索框的做法", call("dispatch", {"goal": "调研搜索框", "who": t.member("m1")}))
    c([d["project"] for d in drafts(server())] == [""], "临时对话不属于任何项目，仍先起草")
    ask(ctx, "不派")
    press(ctx, f"steward-auto-dispatch {ws} off", "PUT", "/api/steward/settings", {"autoDispatch": {ws: False}})
    before = len(runs())
    ask(ctx, "再加个返回顶部", call("dispatch", {"project": ws, "goal": "加返回顶部", "who": t.preset["name"]}))
    c(auto() is False and len(runs()) == before and [d["project"] for d in drafts(server())] == [ws], "关掉后又先起草，等用户确认")
    ask(ctx, "不派")

    # What has not ended is stopped. One still being set up answers 409 for a moment.
    def stopped(h):
        return h.status() not in ("queued", "starting", "running") or h.act_error("cancel")[0] == 200
    for x in runs():
        wait(lambda: stopped(ctx.run(x["id"])), f"停下 {x['id']}", 60)
