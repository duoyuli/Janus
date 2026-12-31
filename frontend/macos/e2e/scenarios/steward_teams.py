"""The steward passing the person's work in a project on to its 项目主控, or straight to whom they named: drafts waiting for the person's
go, a chat with 项目主控 whose team's questions, approvals and result come back into the conversation, and a
project whose work goes without that go, with the stand-in sidecar and team. A temporary chat, and what
a chat says back, are in steward_chats.py."""

import json

import system
from app import drawn
from lib import subtask, wait
from scenarios import listed as in_sidebar, scenario
from scenarios.hub_asks import desk_team, handed_out
from scenarios.steward import ask, call, press, same_view, shot
from stand_in_steward import stand_in_sidecar

PROJECT_HUB = {"employee": "project-hub"}


@scenario("steward_teams", own=True, budget=150)
def steward_teams(ctx, c):
    """管家把项目里的事交出去：管家页的「今天」写明怎样交活；用户点名团队或 Agent 时草稿写着直接交给它，点名数字员工被拒；没点名就交给项目主控，草稿写着交给主控，改成临时对话就换成 Agent，改回项目又是主控；主控没选 Agent 时，草稿上写着原因、派不出去，也起草不了新的；用户回复「派N」后开一个和主控的对话，第一条里管家写的诉求、用户的原话和背景分开写，侧栏标着来自管家；主控把活派给团队，负责人的提问、协作者的批准请求写进管家的对话，用户回答后转到那个任务，做完以后主控说的话也写回来；草稿能在应用里改过目标再派出，再回「派N」说它已经派出，「不派」不派；跟进默认交给主控，用户可以改成团队，只派一次；打开「让管家直接开工」后马上交给主控，同一句话只交一次，回答下面能打开那个对话，点名团队就直接开团队任务，管家照用户的话停下它，交付后在返工的只停这次返工；回答下面写着看了几次进展、什么没做成，同一轮里改正了的只计入退回；关掉后又先起草；应用显示的每一块都和服务端的视图一致"""
    with ctx.private("steward-teams") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    page = lambda name: ("open steward", "steward-tab " + name)
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    ctx.api("PUT", "/api/steward/settings", {"briefOn": False, "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-teams-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    t, _, ws = desk_team(ctx, "steward-teams")
    t.fake.script({"T1": ["permission"]})
    agent = t.agent()
    name = "steward-teams 账本"
    records = lambda kind: [r for r in ctx.api("GET", f"/api/records?project={ws}")["records"] if r.get("origin") == "steward" and r["kind"] == kind]
    chats, runs = (lambda: records("chat")), (lambda: records("goal"))
    said = lambda answer: next(m["text"] for m in server()["messages"] if m["id"] == answer["id"])
    drafts = lambda a: a["projects"]["drafts"]
    notes = lambda a: [(m["text"], m["parts"]) for m in a["messages"] if m["kind"] == "team"]
    since = lambda n, src: (lambda a: [x for x in notes(a)[n:] if x[1]["src"].startswith(src)])  # noqa: E731
    first = lambda chat: next(e["data"].get("text", e["text"]) for e in ctx.api("GET", ctx.at(chat))["events"] if e["type"] == "user.message")

    # What is handed off, on the panel's 今天: how it goes, then what it dispatched (nothing yet).
    pick = lambda a: {k: a["projects"][k] for k in ("flow", "rows", "note", "dispatched", "projectHub")}
    st = same_view(ctx, "应用的「今天」和服务端一致", pick, *page("today"))
    handoffs = st["steward"]["projects"]
    if app:
        c(st["stewardTab"] == "today" and st["settings"] is False, "应用：交活在管家页的「今天」，不在设置里")
    c([x["title"] for x in handoffs["flow"]] == ["你说一句", "管家选项目、写诉求", "先写成草稿，等你确认", "做完了，消息回到对话", "其他任务，也能问、也能推"]
      and "项目主控" in handoffs["flow"][1]["detail"] and "点名" in handoffs["flow"][1]["detail"], "「交活」按五步写出流程，没点名交给项目主控，点了名直接派")
    c(handoffs["projectHub"]["who"] == PROJECT_HUB and handoffs["projectHub"]["problem"] is None, f"项目主控能接活（{handoffs['projectHub']}）")
    auto = lambda: next(r for r in pick(server())["rows"] if r["id"] == ws)["autoDispatch"]
    c(not any(r["autoDispatch"] for r in handoffs["rows"]) and handoffs["dispatched"] == [], "新建的项目派活要用户确认，还没有交出去的")
    code, text = ctx.api_error("PUT", "/api/steward/settings", {"autoDispatch": {"site-nowhere": True}})
    c(code == 400, f"不存在的项目打不开（{code}：{text[:40]}）")

    # An Agent or a team the person names is given it itself; a digital employee is not.
    refused = said(ask(ctx, "让他把首页改成深色", call("dispatch", {"project": ws, "goal": "首页改成深色", "to": t.member("worker")})))
    c("错误" in refused and "Agent" in refused and drafts(server()) == [], f"点名数字员工被拒，没有草稿（{refused[:60]}）")
    for named, who, whom in ((t.preset["name"], {"preset": t.preset["id"]}, f"团队「{t.preset['name']}」"), (t.member_agent["name"], {"agent": agent}, t.member_agent["name"])):
        ask(ctx, f"让 {named} 把首页改成深色", call("dispatch", {"project": ws, "goal": "首页改成深色", "to": named}))
        d = drafts(server())[0]
        c(d["who"] == who and d["to"].startswith(f"在 {name}") and d["to"].replace(" ", "").endswith(f"里交给{whom}".replace(" ", "")) and "不经过项目主控" in d["how"],
          f"点名「{named}」，草稿写着直接交给它（{d['to']}：{d['how']}）")
        ask(ctx, "不派")

    # A draft first, which the person can move out of the project and back.
    ask(ctx, "把首页改成深色，周四给客户演示", call("dispatch", {"project": ws, "goal": "首页改成深色\n周四演示用\n\n背景（推测）：上周改过一次配色"}))
    st = same_view(ctx, "应用的对话上方列出草稿", drafts, *page(""), want=bool)
    d = drafts(st["steward"])[0]
    c((d["who"], d["projectName"], d["title"]) == (PROJECT_HUB, name, "首页改成深色") and "周四给客户演示" in d["words"] and chats() == [],
      f"管家先起草，交给项目主控，写着原话，还没有开始（{d['to']}）")
    send = f"/api/steward/dispatches/{d['id']}/send"
    code, text = ctx.api_error("POST", send, {"who": {"employee": t.member("worker")}})
    c(code == 400 and "项目主控" in text and drafts(server()) != [], f"派出时换成数字员工被拒，草稿还在（{text[:50]}）")
    code, text = ctx.api_error("POST", send, {"project": "", "who": PROJECT_HUB})
    c(code == 400, f"改成临时对话时不能交给项目主控（{text[:50]}）")
    if app:
        mine = lambda s: next(x for x in s["stewardDrafts"] if x["id"] == d["id"])
        edit = lambda to: f"steward-draft-edit {d['id']} {json.dumps(to)}"  # noqa: E731
        st = app.do("open steward", "steward-tab", f"steward-draft-show {d['id']}", "shot steward-teams-project-hub", edit({"project": ""}), "shot steward-teams-loose")
        c(mine(st)["project"] is None and "agent" in (mine(st)["who"] or {}), f"应用：草稿改成临时对话，人换成 Agent（{mine(st)['who']}）")
        st = app.do(edit({"project": ws}))
        c((mine(st)["project"], mine(st)["who"]) == (ws, PROJECT_HUB) and all(drawn(app.picture(p)) for p in ("steward-teams-project-hub", "steward-teams-loose")),
          "应用：改回项目，人又是项目主控（steward-teams-project-hub.png、steward-teams-loose.png）")

    # 项目主控 with no Agent: said on the draft, and nobody else is given it.
    desk = next(e for e in ctx.api("GET", "/api/setup")["employees"] if e["id"] == "project-hub")
    put = lambda agent: ctx.api("POST", "/api/setup/employees", {k: v for k, v in desk.items() if k != "seedUpdates"} | {"agent": agent})  # noqa: E731
    put("")
    st = same_view(ctx, "项目主控没选 Agent，应用也知道", lambda a: a["projects"]["projectHub"], *page(""), want=lambda x: x["problem"])
    problem = st["steward"]["projects"]["projectHub"]["problem"]
    code, text = ctx.api_error("POST", send, {})
    refused = said(ask(ctx, "再改一下页脚", call("dispatch", {"project": ws, "goal": "改页脚"})))
    c("Agent" in problem and code == 400 and problem in text and problem in refused and len(drafts(server())) == 1 and chats() == [],
      f"项目主控没选 Agent：说明原因和去哪里处理，派不出去，也不起草、不换别人（{problem}）")
    shot(ctx, c, "steward-teams-problem", "应用：草稿上写着项目主控接不了活的原因（steward-teams-problem.png）", "open steward", "steward-tab", f"steward-draft-show {d['id']}")
    put(agent)
    same_view(ctx, "选好以后能交", lambda a: a["projects"]["projectHub"], *page(""), want=lambda x: x["problem"] is None)

    # Sent once the person replies 「派N」: a chat with 项目主控, which starts from three things kept apart.
    ask(ctx, f"派{d['code']}")
    c(len(chats()) == 1 and runs() == [] and drafts(server()) == [], f"回复「派{d['code']}」后开了一个对话，没有直接开任务")
    chat = ctx.run(chats()[0]["id"])
    text = first(chat.id)
    c([m["employee"] for m in chat.detail()["run"]["snapshot"]["members"]] == ["project-hub"] and text.startswith("首页改成深色")
      and 0 < text.find("上周改过一次配色") < text.find("用户的原话") < text.find("把首页改成深色，周四给客户演示"), "对话是和项目主控的，管家写的诉求和背景在前，用户的原话分开写在后")
    def told():
        seen = ctx.api("GET", f"{ctx.at(chat.id)}/view?lang=zh")
        rows = [seen["lines"].get(str(r.get("seq"))) for r in seen["sessions"]["member:lead"]["rows"]]
        return [(b["text"], b["by"]) for e in rows if e and e["kind"] == "bubbles" for b in e["items"] if b["by"]]
    says, by = wait(told, "第一条消息送到", 60)[0]
    c(by["line"].startswith("管家派给") and says.startswith("首页改成深色") and "用户的原话" not in says and by["words"].startswith("把首页改成深色，周四给客户演示"),
      f"对话里第一条是管家派的，用户的原话另起一段（{by['line']}）")
    if app:
        app.until(lambda s: s["run"]["id"] == chat.id and s["run"]["loaded"], "应用：打开那个对话", f"open solo:{chat.id}", "appearance light", "shot steward-said", "appearance dark", "shot steward-said-dark", "appearance light")
        c(drawn(app.picture("steward-said")) and drawn(app.picture("steward-said-dark")), "应用：管家派的那一段和用户的原话，浅色和深色（steward-said.png、steward-said-dark.png）")
    st = same_view(ctx, "「今天」列出交出去的对话", pick, *page("today"), want=lambda p: p["dispatched"])
    out = st["steward"]["projects"]["dispatched"]
    c([(x["solo"], x["run"], x["title"], x["via"]) for x in out] == [(chat.id, None, "首页改成深色", "Janus 应用")], f"「交出去的」列出它（{out[0]['to']}，{out[0]['state']}）")
    shot(ctx, c, "steward-teams-page", "应用：「今天」画出来了（steward-teams-page.png）", "open steward", "steward-tab today")
    if app:
        app.until(lambda s: in_sidebar(s, ws)[chat.id]["origin"] == "steward", "项目里的这个对话标着来自管家", f"open project:{ws}")
        c(True, "应用：项目里的这个对话标着来自管家")
    same_view(ctx, "项目主控的回复写回来", since(0, "回复"), *page(""), want=bool)

    # 项目主控 has the team do it. What its lead asks comes to the person's conversation, numbered.
    r = handed_out(ctx, t, chat, goal="深色首页\n首页改成深色", to=t.preset["id"])
    had = len(notes(server()))
    text, err = r.lead().call("ask", {"question": "深色用纯黑还是深灰？", "options": ["纯黑", "深灰"]})
    c(not err, "负责人用 ask 提问")
    st = same_view(ctx, "应用的对话里有团队的提问", since(had, "提问 #"), *page(""), want=bool)
    text, parts = since(had, "提问 #")(st["steward"])[0]
    n = int(parts["src"].rsplit("#", 1)[1])
    asked = lambda: next(x for m in server()["messages"] for x in m["asked"] or [] if x["code"] == f"#{n}")
    card = next(x for x in server()["cards"] if x["code"] == f"#{n}")
    c(asked()["you"] and asked()["options"] == ["纯黑", "深灰"] and card["of"]["id"] == r.id and card["key"] == f"{r.id}/{asked()['key']}",
      f"这条消息是提问的卡片，写着编号，能直接回答（{asked()['line']}，{asked()['state']['text']}）")
    c("深色用纯黑还是深灰？" in text and "A. 纯黑" in text and parts["solo"] == chat.id, f"项目主控没答，提问写进管家的对话，打开的是主控的对话（{text.splitlines()[0]}）")
    shot(ctx, c, "steward-teams-question", "应用：团队提问的卡片画出来了（steward-teams-question.png）", "open steward", "steward-tab")
    ask(ctx, f"#{n} 深灰", call("send", {"to": f"#{n}", "text": "深灰"}))
    c("深灰" in str(r.wait_event("question.answered").get("data")), "用户的回答经管家转给负责人")
    c(not asked()["you"] and "让管家转达" in asked()["answer"] and server()["cards"] == [], f"卡片写上了答案，不再等用户（{asked()['answer']}）")
    c(asked()["face"] == card["of"]["by"] and not asked().get("note"), f"答完以后仍是提问的人的头像，也不露出写给 Agent 的话（{asked()['face']['name']}）")
    shot(ctx, c, "steward-teams-answered", "应用：答完的卡片画出来了（steward-teams-answered.png）", "open steward", "steward-tab")

    # A collaborator asks for approval, which its lead leaves at the end of its turn: the note lists the
    # options, and the one the person picked goes back.
    had = len(notes(server()))
    r.orchestrate(subtask("T1", t.member("worker")))
    r.wait_event("approval.requested", subtask="T1")
    t.fake.finish_lead("结论：首页改成了深灰的深色主题。")
    st = same_view(ctx, "应用的对话里有等你审批", since(had, "等你审批 #"), *page(""), want=bool)
    text, parts = since(had, "等你审批 #")(st["steward"])[0]
    n = int(parts["src"].rsplit("#", 1)[1])
    c("rm -rf build" in text and "A. 允许一次" in text and "B. 始终允许" in text and f"回复时带上 #{n}" in text and system.here("只能在 Mac 上") not in text,
      f"批准写着命令和带字母的选项（{text[-80:]}）")
    shot(ctx, c, "steward-teams-approval", "应用：等你审批的卡片画出来了（steward-teams-approval.png）", "open steward", "steward-tab")
    ask(ctx, f"#{n} 始终允许吧", call("send", {"to": f"#{n}", "text": "始终允许"}))
    c("Always allow" in str(r.wait_event("approval.granted", subtask="T1")), "用户说的选项经管家批准")

    # What the person adds later goes to that chat, not to a new one.
    ask(ctx, "按钮也要深色", call("send", {"to": chat.id, "text": "按钮也要深色"}))
    wait(lambda: [e for e in chat.has("user.message") if "按钮也要深色" in e["data"].get("text", e["text"])], "补充的话进了项目主控的对话", 30)
    c(len(chats()) == 1, "补充说给同一个项目主控的对话，没有另开")
    says, by = wait(lambda: next((x for x in told() if x[1]["line"].startswith("管家告诉")), None), "补充的话送到", 60)
    c(says == "按钮也要深色" and by["words"].startswith("按钮也要深色") and "#" not in says, f"那里写成管家告诉它的，不带管家这边的编号（{by['line']}：{says}）")

    r.finish("结论：首页改成了深灰的深色主题。")
    wait(lambda: [e for e in chat.has("user.message") if (e["data"].get("handed") or {}).get("id") == r.id], "做完的交回项目主控", 60)
    st = same_view(ctx, "应用的对话里有项目主控的汇报", since(had, "回复"), *page(""), want=lambda x: any("深灰的深色主题" in text for text, _ in x))
    c(True, "团队做完，项目主控说的话写回管家的对话")
    # The next team's lead keeps at its goal.
    t.fake.remove("lead-go")
    shot(ctx, c, "steward-teams-delivered", "应用：汇报的卡片画出来了（steward-teams-delivered.png）", "open steward", "steward-tab")

    # A draft sent from the app with its goal edited.
    ask(ctx, "再加一个暗色切换", call("dispatch", {"project": ws, "goal": "加一个暗色切换"}))
    st = same_view(ctx, "应用的对话上方列出草稿", drafts, *page(""), want=bool)
    d = drafts(st["steward"])[0]
    if app:
        app.do("open steward", "steward-tab", f"steward-draft-show {d['id']}",
               f"steward-draft-edit {d['id']} " + json.dumps({"goal": "加一个暗色切换，放在页头右边"}, ensure_ascii=False), "shot steward-teams-draft")
        c(drawn(app.picture("steward-teams-draft")), "应用：在草稿卡片上改了目标（steward-teams-draft.png）")
    press(ctx, "steward-dispatch-draft " + d["id"],
          "POST", f"/api/steward/dispatches/{d['id']}/send", {"goal": "加一个暗色切换，放在页头右边"})
    edited = next((x["id"] for x in chats() if x["id"] != chat.id), None)
    c(edited is not None and first(edited).startswith("加一个暗色切换，放在页头右边") and drafts(server()) == [], "派出的是改过的目标，草稿没了")
    # Sent from the app, it is said in the conversation, so the steward does not take it for one
    # still waiting; named again, the person hears where it went.
    noted = lambda a: [m["text"] for m in a["messages"] if m["kind"] == "reply" and "已在应用里派出" in m["text"]]
    st = same_view(ctx, "应用的对话里写着草稿已在应用里派出", noted, *page(""), want=bool)
    line = noted(st["steward"])[0]
    c(line.startswith(f"草稿 {d['code']} 已在应用里派出：") and "项目的主控" in line, f"在应用里派出后，对话里写一句去了哪里（{line[:50]}）")
    text = said(ask(ctx, f"派{d['code']}"))
    c(text.startswith(f"草稿 {d['code']} 已经派出了") and len(chats()) == 2, f"再回复「派{d['code']}」，说它已经派出，不再派（{text[:50]}）")
    ask(ctx, "再把登录页改了", call("dispatch", {"project": ws, "goal": "登录页也改成深色"}))
    ask(ctx, "不派")
    c(len(chats()) == 2 and drafts(server()) == [], "只有一张草稿时回复「不派」，不派出")

    # A follow-up it noted for this project: the person reads the goal Janus wrote and sends it in one
    # step, from the app; it goes once, and the follow-up then says how its run stands. The team works
    # in the project's own folder, where the stand-in answers its lead as a chat: `[slow]` keeps that
    # turn going until it is stopped below.
    ask(ctx, "记一下", call("add_follow_up", {"text": "周五前把首页改版的说明发给客户 [slow]", "due": "2099-01-01", "project": ws}))
    follow_ups = lambda a: a["followUps"]["open"]
    st = same_view(ctx, "应用的跟进和服务端一致", follow_ups, *page("followUps"), want=bool)
    f = follow_ups(st["steward"])[0]
    c(f["project"] == {"id": ws, "name": name} and f["sent"] is None and f["goal"].startswith("周五前把首页改版的说明发给客户") and "截止" in f["goal"],
      f"管家记下一条跟进，认出是哪个项目的事；派出前的目标由 Janus 写好（{f['goal'][:40]}）")
    c(ctx.api_error("POST", "/api/steward/follow-ups/" + f["id"] + "/send", {"project": ws, "goal": " "})[0] == 400, "目标是空的派不出去")
    team = {"preset": t.preset["id"]}
    if app:
        st = app.do("open steward", "steward-tab followUps", "steward-follow-up-send " + f["id"])
        c(st["stewardSend"]["who"] == PROJECT_HUB, f"应用：没说交给谁时，先选好项目主控（{st['stewardSend']['who']}）")
        st = app.do(f"steward-follow-up-to {ws} {json.dumps(team)}", "shot steward-follow-up-send")
        c((st.get("stewardSend") or {}).get("id") == f["id"] and st["stewardSend"]["goal"] == f["goal"] and drawn(app.picture("steward-follow-up-send")),
          "应用：改成交给团队，先看到 Janus 写好的目标（steward-follow-up-send.png）")
    before = len(runs())
    press(ctx, "steward-follow-up-confirm", "POST", f"/api/steward/follow-ups/{f['id']}/send", {"project": ws, "who": team, "goal": f["goal"]})
    wait(lambda: len(runs()) == before + 1, "跟进派成目标", 30)
    goal = next(x for x in runs() if x["dispatchKey"] == "follow-up:" + f["id"])
    c(ctx.run(goal["id"]).detail()["run"]["goal"] == f["goal"], "派出的目标就是用户看过的那段，来源是管家，key 是这条跟进")
    st = same_view(ctx, "应用的跟进写着派出的任务", follow_ups, *page("followUps"), want=lambda fs: fs[0]["sent"])
    sent = follow_ups(st["steward"])[0]["sent"]
    c(sent["run"] == goal["id"] and sent["to"].startswith(f"「{name}」项目") and sent["open"] == "看任务" and sent["line"],
      f"派出后跟进写着派给了哪个项目、那个任务现在怎样：{sent['to']} · {sent['line']}")
    c(ctx.api_error("POST", "/api/steward/follow-ups/" + f["id"] + "/send", {"project": ws, "goal": f["goal"]})[0] == 400 and len(runs()) == before + 1,
      "一条跟进只派一次")
    # One still being set up cannot be stopped yet.
    wait(lambda: ctx.run(goal["id"]).status() != "starting", "跟进派出的任务开工", 30)
    row = next(x for g in server()["activity"] for x in g["rows"] if x["action"] == "undo" and x["line"].startswith(f"在 {name}") and "里交给" in x["line"])
    press(ctx, "steward-undo " + row["id"], "POST", f"/api/steward/activity/{row['id']}/undo")
    wait(lambda: ctx.run(goal["id"]).status() == "cancelled", "从操作记录停下派给团队的任务", 30)
    c(True, "跟进派给团队的任务，能从「操作记录」里停止")
    shot(ctx, c, "steward-follow-up-sent", "应用：派出后的跟进画出来了（steward-follow-up-sent.png）", "open steward", "steward-tab followUps")

    # Turned on for the project, what the person asks goes to 项目主控 at once and once, with what went under
    # the answer, to open; a temporary chat still waits, and so does the project once it is turned off.
    press(ctx, f"steward-auto-dispatch {ws} on", "PUT", "/api/steward/settings", {"autoDispatch": {ws: True}})
    c(auto() is True, "打开「让管家直接开工」，服务端存下了")
    if app:
        app.do(f"open project:{ws}", "shot steward-auto-project")
        c(drawn(app.picture("steward-auto-project")), "应用：项目页的「管家」一节画出来了（steward-auto-project.png）")
        app.do("guide-language en", f"open project:{ws}", "shot steward-auto-project-en")
        c(drawn(app.picture("steward-auto-project-en")), "应用：英文的这一节也画出来了（steward-auto-project-en.png）")
        app.do("guide-language zh-Hans")
    before = {x["id"] for x in chats()}
    had = {x["id"] for x in runs()}
    asked = said(ask(ctx, "让产品研发队加个搜索框，直接做", call("dispatch", {"project": ws, "goal": "加搜索框 [slow]", "to": t.preset["name"]})))
    team_run = next((x["id"] for x in runs() if x["id"] not in had), "")
    c(team_run and team_run in asked and {x["id"] for x in chats()} == before, f"直接开工时点名团队，直接开团队任务，不经过项目主控（{asked[:60]}）")
    wait(lambda: ctx.run(team_run).status() not in ("queued", "starting"), "团队任务开工", 60)
    # The stand-in answers this lead as a chat too: without `[slow]` the goal is delivered as soon as it is given.
    wait(lambda: ctx.run(team_run).has("session.prompt"), "负责人在做", 60)
    reply = ask(ctx, "搜索框先不做了", call("stop", {"id": team_run, "reason": "先不做了"}))
    stopped = said(reply)
    wait(lambda: ctx.run(team_run).status() == "cancelled", "管家停下团队任务", 30)
    act = next(m["acts"][0] for m in server()["messages"] if m["id"] == reply["id"])
    c("任务结束了" in stopped and act["said"] == "先不做了" and act["tail"] == "不能再接着做" and act["spans"][1]["open"]["id"] == team_run,
      f"管家照用户的话停下它，回答下面有一行写着停了哪件、为什么、不能再接着做（{act['tail']}）")

    # One that delivered and is at it again stops only that, once, and what it delivered stands.
    had = {x["id"] for x in runs()}
    ask(ctx, "让产品研发队改页脚，直接做", call("dispatch", {"project": ws, "goal": "改页脚", "to": t.preset["name"]}))
    again = ctx.run(next(x["id"] for x in runs() if x["id"] not in had))
    wait(lambda: again.status() == "delivered", "页脚交付", 60)
    prompts = len(again.has("session.prompt"))
    ask(ctx, "页脚再看看", call("send", {"to": again.id, "text": "[slow] 页脚再看看"}))
    wait(lambda: len(again.has("session.prompt")) > prompts, "交付后又在返工", 60)
    halt = call("stop", {"id": again.id, "reason": "先这样"})
    reply = ask(ctx, "返工停掉", halt)
    act = next(m["acts"][0] for m in server()["messages"] if m["id"] == reply["id"])
    c(again.status() == "delivered" and again.has("run.round_stopped") and not again.has("run.cancelled")
      and "交付过的结果不变" in said(reply) and act["tail"] == "交付过的结果不变",
      f"交付后在返工的只停这次返工，任务和交付过的结果都在（{said(reply)}）")
    looks = [call("status", {}), call("status", {"id": again.id})]
    reply = ask(ctx, "再停一次，看看还有什么", *looks, call("dispatch", {"project": "没有的项目", "goal": "给导出加进度条"}), call("send", {"to": "#99", "text": "周五能给吗"}), halt)
    twice = said(reply)
    c("没有在做" in twice and again.status() == "delivered", f"没有在做时再停，说清楚没有可停的（{twice}）")

    # What it looked at is counted under the answer, and what it did not get done is said there.
    words = lambda acts: ["".join(x["text"] for x in a["spans"]) + a.get("said", "") for a in acts or []]  # noqa: E731
    told = lambda a: next((words(m["acts"]), m["calls"]) for m in a["messages"] if m["id"] == reply["id"])  # noqa: E731
    st = same_view(ctx, "应用的回答下面写着看了几次、什么没做成", told, *page(""), want=lambda x: x[1])
    undone, calls = told(st["steward"])
    c(calls["line"] == "看进展 2 次" and words(calls["acts"]) == ["看进展", "看「改页脚」"], f"看了两次进展，各看了什么（{calls['line']}：{words(calls['acts'])}）")
    c(undone == ["没有派出「给导出加进度条」", "没有回答 #99：周五能给吗", "没有停下「改页脚」"], f"没做成的各写一行，编号写错的也看得出是哪件（{undone}）")
    if app:
        st = app.do("open steward", "steward-tab", "appearance light", "shot steward-calls", "click 看进展 2 次", "shot steward-calls-open", "appearance dark", "shot steward-calls-dark", "appearance light")
        c("看进展 2 次" in st["clickable"] and all(drawn(app.picture(p)) for p in ("steward-calls", "steward-calls-open", "steward-calls-dark")),
          "应用：看进展的次数点开列出看了什么，没派出的写成一行，浅色和深色（steward-calls.png、steward-calls-open.png、steward-calls-dark.png）")
        app.do("click 看进展 2 次", "guide-language en", "shot steward-calls-en", "guide-language zh-Hans")
        c(drawn(app.picture("steward-calls-en")), "应用：英文也画出来了（steward-calls-en.png）")
    right = {"project": ws, "goal": "给导出加进度条", "to": t.preset["name"]}
    had = {x["id"] for x in runs()}
    reply = ask(ctx, "让产品研发队给导出加进度条，直接做", call("dispatch", {**right, "project": "没有的项目"}), call("dispatch", right))
    undone, calls = told(server())
    c(undone == [] and calls["line"] == "退回 1 次" and len(runs()) == len(had) + 1, f"同一轮里改正了的只计入退回，不写没派出（{calls['line']}）")
    goal = {"project": ws, "goal": "页头加一个搜索框"}
    reply = ask(ctx, "页头加个搜索框，直接做", call("dispatch", goal), call("dispatch", goal))
    new = [x["id"] for x in chats() if x["id"] not in before]
    c(len(new) == 1 and drafts(server()) == [] and [m["employee"] for m in ctx.run(new[0]).detail()["run"]["snapshot"]["members"]] == ["project-hub"],
      f"管家直接交给项目主控，没有草稿；同一句话交两次也只有一个对话（{len(new)} 个）")
    mark = lambda a: next(m["dispatched"] for m in a["messages"] if m["id"] == reply["id"])
    st = same_view(ctx, "应用的回答下面写着派了什么", mark, *page(""), want=lambda k: len(k) == 1)
    k = mark(st["steward"])[0]
    c((k["title"], k["id"], k["owner"]) == ("页头加一个搜索框", new[0], "solo") and "项目的主控" in k["to"], f"回答下面写着派了什么、交给谁、现在怎样，能打开那个对话（{k['to']}，{k['state']['text']}）")
    c("已经派出，不是草稿" in said(reply), "管家得知已经派出")
    shot(ctx, c, "steward-auto-sent", "应用：直接派出后的对话画出来了（steward-auto-sent.png）", "open steward", "steward-tab")
    ask(ctx, "查一下搜索框的做法", call("dispatch", {"goal": "调研搜索框", "to": agent}))
    c([d["project"] for d in drafts(server())] == [""], "临时对话不属于任何项目，仍先起草")
    ask(ctx, "不派")
    press(ctx, f"steward-auto-dispatch {ws} off", "PUT", "/api/steward/settings", {"autoDispatch": {ws: False}})
    before = len(chats())
    ask(ctx, "再加个返回顶部", call("dispatch", {"project": ws, "goal": "加返回顶部"}))
    c(auto() is False and len(chats()) == before and [d["project"] for d in drafts(server())] == [ws], "关掉后又先起草，等用户确认")
    ask(ctx, "不派")
