"""The steward passing the person's work on to a team (docs/domains/20261206-steward_projects.md#teams):
which teams it may use, a goal dispatched and what its run asks and delivers coming back into the
conversation, and drafts waiting for the person's go, with the stand-in sidecar and team."""

from app import drawn
from lib import subtask, wait
from scenarios import scenario
from scenarios.steward import ask, call, stand_in_sidecar


@scenario("steward_teams", own=True, budget=60)
def steward_teams(ctx, c):
    """管家把事交给团队：工具栏的「转交」页按五步写出流程，列出每个团队，只有不能派和先问我两档，新建的团队默认先问我，用户改成不能派后管家派不出去；设成先问我后，管家只起草，对话上方列出草稿，用户回复「派N」后任务进派发队列，来源是管家，目标里分开写着用户的原话和管家补充的背景，任务记录里标着来自管家；负责人的提问、协作者的批准请求、交付由 Janus 写成团队消息进对话，用户回答「提问 #1」经管家转给负责人，用自然语言回复「等你审批 #2」时管家按用户选的选项批准；草稿也能在应用里改过目标再派出，对话里随即写一句派给了哪个任务，再回「派N」说它已经派出，「不派」不派；转交页列出最近派出的任务；管家记下的跟进认出是哪个团队的事，用户在应用里看过 Janus 写好的目标后一键派出，只派一次，跟进写着那个任务的状态；应用显示的每一块都和服务端的视图一致"""
    with ctx.private("steward-teams") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/steward?lang=zh")
    ctx.api("PUT", "/api/steward/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-teams-0123456789"})
    ctx.api("POST", "/api/steward/consent", {"agree": True})
    t = ctx.team("site", members=("m1",), script={"T1": ["permission"]})
    ws = t.ws["id"]
    runs = lambda: [r for r in ctx.api("GET", f"/api/runs?team={ws}")["runs"] if r.get("origin") == "steward"]

    # The teams page of the toolbar: how it goes, then every team, a new one open to drafts at
    # once, then what it dispatched (nothing yet).
    pick = lambda a: {k: a["teams"][k] for k in ("flow", "rows", "choices", "note", "otherRuns", "dispatched")}
    st = app.until(lambda s: s.get("steward") is not None and pick(s["steward"]) == pick(server()), "应用的转交页和服务端一致",
                   "open steward", "steward-page teams")
    teams = st["steward"]["teams"]
    row = next(r for r in teams["rows"] if r["id"] == ws)
    c(st["stewardPage"] == "teams" and st["settings"] is False, "工具栏有「转交」一页，不在设置里")
    c([x["title"] for x in teams["flow"]] == ["你说一句", "管家选团队或对话、写目标", "你确认了才转交", "做完了，消息回到对话", "其他任务，也能问、也能推"],
      "「怎么转交」按五步写出流程")
    c(row["access"] == "ask" and [x["access"] for x in teams["choices"]] == ["off", "ask"],
      "「哪些团队可以协作」每个团队一行，新建的团队默认先问我，两档是不能派、先问我")
    c("团队或对话的 Agent 的模型" in teams["note"] and "新建的团队默认先问我" in teams["note"] and teams["dispatched"] == [],
      f"上方写明管家看到什么、什么发给谁、新团队默认先问我（{teams['note'][:40]}）；还没有派出的任务")
    app.do("steward-team " + ws + " off")
    c(next(r for r in pick(server())["rows"] if r["id"] == ws)["access"] == "off", "在转交页设成不能派，服务端存下了")
    said = ask(ctx, call("dispatch", {"team": ws, "goal": "把首页改成深色"}))
    said = next(m["text"] for m in server()["messages"] if m["id"] == said["id"])
    c(runs() == [] and "设成了「不能派」" in said, f"不能派时管家派不出去（{said[:60]}）")

    app.do("steward-team " + ws + " ask")
    c(next(r for r in pick(server())["rows"] if r["id"] == ws)["access"] == "ask", "在转交页设成先问我，服务端存下了")
    drafts = lambda a: a["teams"]["drafts"]

    # A draft first, sent once the person replies 「派N」: a goal run from the steward, the
    # person's words apart from its guess.
    ask(ctx, "把首页改成深色，周四给客户演示", call("dispatch", {"team": ws, "goal": "首页改成深色\n周四演示用", "context": "用户周四要给客户演示"}))
    st = app.until(lambda s: s.get("steward") is not None and drafts(s["steward"]) and drafts(s["steward"]) == drafts(server()),
                   "应用的对话上方列出草稿", "open steward", "steward-page conversation")
    d = drafts(st["steward"])[0]
    c(runs() == [] and d["title"] == "首页改成深色" and "把首页改成深色，周四给客户演示" in d["words"] and "why" not in d,
      "先问我：管家只起草，草稿写着原话，没有派出")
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
    st = app.until(lambda s: s.get("steward") is not None and pick(s["steward"]) == pick(server()) and s["steward"]["teams"]["dispatched"],
                   "转交页列出派出的任务", "open steward", "steward-page teams")
    listed = st["steward"]["teams"]["dispatched"]
    c([x["run"] for x in listed] == [r.id] and listed[0]["to"] == "「site」团队" and listed[0]["title"] == "首页改成深色" and listed[0]["via"] == "Janus 应用",
      f"「最近转交的」列出这个任务：标题、团队、从哪里说的和状态（{listed[0]['state']}）")
    app.do("open steward", "steward-page teams", "shot steward-teams-page")
    c(drawn(app.picture("steward-teams-page")), "应用：转交页画出来了（steward-teams-page.png）")
    hist = lambda s: {x["id"]: x for x in (s.get("histories") or {}).get(ws, [])}
    app.until(lambda s: hist(s).get(r.id, {}).get("origin") == "steward", "团队的任务记录标着来自管家", "reload", f"open home:{ws}")
    st = app.do(f"open home:{ws}", "shot steward-teams-home")
    c(hist(st)[r.id]["origin"] == "steward" and drawn(app.picture("steward-teams-home")),
      "应用：团队的任务记录里这个任务标着来自管家（steward-teams-home.png）")

    # The lead asks; Janus writes it into the conversation, numbered; the person's answer goes back.
    lead = r.lead()
    text, err = lead.call("ask_user", {"question": "深色用纯黑还是深灰？", "why": "要看用户的品牌", "options": ["纯黑", "深灰"]})
    c(not err, "负责人用 ask_user 把问题交给用户")
    notes = lambda a: [(m["text"], m["parts"]) for m in a["messages"] if m["kind"] == "team"]
    st = app.until(lambda s: s.get("steward") is not None and notes(s["steward"]) and notes(s["steward"]) == notes(server()),
                   "应用的对话里有团队的提问", "open steward", "steward-page conversation")
    text, parts = notes(st["steward"])[0]
    c(parts["src"] == "提问 #1" and "「site」团队" in parts["head"] and parts["run"] == r.id and "深色用纯黑还是深灰？" in text and "A. 纯黑" in text,
      f"提问写成「提问 #1」的团队消息：团队、问题和选项，能打开任务（{parts}）")
    app.do("open steward", "steward-page conversation", "shot steward-teams-question")
    c(drawn(app.picture("steward-teams-question")), "应用：团队提问的卡片画出来了（steward-teams-question.png）")
    ask(ctx, "#1 深灰", call("answer_run", {"n": 1, "answer": "深灰"}))
    answered = r.wait_event("question.answered")
    c("深灰" in str(answered.get("data")), "用户的回答经管家转给负责人")

    # A collaborator asks for approval: the note lists the options to reply to in words, and the
    # option the person picked goes back.
    r.orchestrate(subtask("T1", t.member("m1")))
    st = app.until(lambda s: s.get("steward") is not None and len(notes(s["steward"])) == 2 and notes(s["steward"]) == notes(server()),
                   "应用的对话里有等你审批", "open steward", "steward-page conversation")
    text, parts = notes(st["steward"])[1]
    c(parts["src"] == "等你审批 #2" and "rm -rf build" in text and "A. 允许一次" in text and "B. 始终允许" in text
      and "回复时带上 #2" in text and "只能在 Mac" not in text,
      f"批准写成「等你审批 #2」的团队消息：命令和带字母的选项，回复时带上 #2（{text[-80:]}）")
    app.do("open steward", "steward-page conversation", "shot steward-teams-approval")
    c(drawn(app.picture("steward-teams-approval")), "应用：等你审批的卡片画出来了（steward-teams-approval.png）")
    said = ask(ctx, "#2 始终允许吧", call("answer_run", {"n": 2, "choice": "B"}))
    granted = r.wait_event("approval.granted", subtask="T1")
    c("Always allow" in str(granted), f"用户在对话里说的选项经管家批准（{str(said)[:60]}）")

    r.finish("结论：首页改成了深灰的深色主题。")
    st = app.until(lambda s: s.get("steward") is not None and len(notes(s["steward"])) == 3 and notes(s["steward"]) == notes(server()),
                   "应用的对话里有交付", "open steward", "steward-page conversation")
    text, parts = notes(st["steward"])[2]
    c(parts["src"] == "交付" and "首页改成了深灰的深色主题" in text, "交付写成团队消息，带着结论")
    app.do("open steward", "steward-page conversation", "shot steward-teams-delivered")
    c(drawn(app.picture("steward-teams-delivered")), "应用：交付的卡片画出来了（steward-teams-delivered.png）")

    # A draft sent from the app with its goal edited.
    ask(ctx, "再加一个暗色切换", call("dispatch", {"team": ws, "goal": "加一个暗色切换"}))
    st = app.until(lambda s: s.get("steward") is not None and drafts(s["steward"]) and drafts(s["steward"]) == drafts(server()),
                   "应用的对话上方列出草稿", "open steward", "steward-page conversation")
    d = drafts(st["steward"])[0]
    c(len(runs()) == 1 and d["title"] == "加一个暗色切换" and "再加一个暗色切换" in d["words"],
      "又一张草稿：写着原话，没有派出")
    st = app.do("steward-goal-draft " + d["id"], "shot steward-teams-draft")
    c(st["stewardGoalDraft"] == d["id"] and drawn(app.picture("steward-teams-draft")), "应用：改目标的表单画出来了（steward-teams-draft.png）")
    app.do("steward-dispatch-draft " + d["id"] + " 加一个暗色切换，放在页头右边", "steward-goal-draft")
    sent = runs()
    edited = next((x for x in sent if x["id"] != r.id), None)
    c(edited is not None and ctx.run(edited["id"]).detail()["run"]["goal"].startswith("加一个暗色切换，放在页头右边") and drafts(server()) == [],
      "在应用里改过目标再派出：派出的是改过的目标，草稿没了")
    # Sent from the app, it is said in the conversation, so the steward does not take it for one
    # still waiting; named again, the person hears where it went.
    noted = lambda a: [m["text"] for m in a["messages"] if m["kind"] == "reply" and "已在应用里派出" in m["text"]]
    st = app.until(lambda s: s.get("steward") is not None and noted(s["steward"]) and noted(s["steward"]) == noted(server()),
                   "应用的对话里写着草稿已在应用里派出", "open steward", "steward-page home")
    line = noted(st["steward"])[0]
    c(line.startswith(f"草稿 {d['code']} 已在应用里派出：") and edited["id"] in line, f"在应用里派出后，对话里写一句派给了哪个任务（{line[:50]}）")
    again = ask(ctx, f"派{d['code']}")
    text = next(m["text"] for m in server()["messages"] if m["id"] == again["id"])
    c(text.startswith(f"草稿 {d['code']} 已经派出了") and edited["id"] in text and len(runs()) == len(sent),
      f"再回复「派{d['code']}」，说它已经派给了哪个任务，不再派（{text[:50]}）")

    # A draft answered in the conversation: 「派N」 sends it, 「不派」 lets it go; neither wakes the model.
    ask(ctx, "顺便把页脚也改了", call("dispatch", {"team": ws, "goal": "页脚也改成深色"}))
    code = drafts(server())[0]["code"]
    before = len(runs())
    ask(ctx, f"派{code}")
    c(len(runs()) == before + 1 and drafts(server()) == [], f"在对话里回复「派{code}」，草稿派出")
    ask(ctx, "再把登录页改了", call("dispatch", {"team": ws, "goal": "登录页也改成深色"}))
    ask(ctx, "不派")
    c(len(runs()) == before + 1 and drafts(server()) == [], "只有一张草稿时回复「不派」，不派出")
    # A follow-up it noted for this team: the person reads the goal Janus wrote and sends it in one
    # step, from the app; it goes once, and the follow-up then says how its run stands.
    ask(ctx, "记一下", call("add_follow_up", {"text": "周五前把首页改版的说明发给客户", "due": "2099-01-01", "team": "site"}))
    follow_ups = lambda a: a["followUps"]["open"]
    st = app.until(lambda s: s.get("steward") is not None and follow_ups(s["steward"]) and follow_ups(s["steward"]) == follow_ups(server()),
                   "应用的跟进和服务端一致", "open steward", "steward-page followUps")
    f = follow_ups(st["steward"])[0]
    c(f["team"] == {"id": ws, "name": "site"} and f["sent"] is None and f["goal"].startswith("周五前把首页改版的说明发给客户") and "截止" in f["goal"],
      f"管家记下一条跟进，认出是 site 团队的事；派出前的目标由 Janus 写好（{f['goal'][:40]}）")
    c(ctx.api_error("POST", "/api/steward/follow-ups/" + f["id"] + "/send", {"to": "team", "team": ws, "goal": " "})[0] == 400, "目标是空的派不出去")
    st = app.do("open steward", "steward-page followUps", "steward-follow-up-send " + f["id"], "shot steward-follow-up-send")
    c((st.get("stewardSend") or {}).get("id") == f["id"] and st["stewardSend"]["goal"] == f["goal"] and drawn(app.picture("steward-follow-up-send")),
      "应用：点「派给 site」先看到 Janus 写好的目标（steward-follow-up-send.png）")
    before = len(runs())
    app.do("steward-follow-up-confirm")
    wait(lambda: len(runs()) == before + 1, "跟进派成目标", 30)
    goal = next(x for x in runs() if x["dispatchKey"] == "follow-up:" + f["id"])
    c(ctx.run(goal["id"]).detail()["run"]["goal"] == f["goal"], "派出的目标就是用户看过的那段，来源是管家，key 是这条跟进")
    st = app.until(lambda s: s.get("steward") is not None and (follow_ups(s["steward"]) or [{}])[0].get("sent") and follow_ups(s["steward"]) == follow_ups(server()),
                   "应用的跟进写着派出的任务", "open steward", "steward-page followUps")
    sent = follow_ups(st["steward"])[0]["sent"]
    c(sent["run"] == goal["id"] and sent["to"] == "「site」团队" and sent["open"] == "看任务" and sent["line"],
      f"派出后跟进写着派给了哪个团队、那个任务现在怎样：{sent['to']} · {sent['line']}")
    c(ctx.api_error("POST", "/api/steward/follow-ups/" + f["id"] + "/send", {"to": "team", "team": ws, "goal": f["goal"]})[0] == 400 and len(runs()) == before + 1,
      "一条跟进只派一次")
    app.do("open steward", "steward-page followUps", "shot steward-follow-up-sent")
    c(drawn(app.picture("steward-follow-up-sent")), "应用：派出后的跟进画出来了（steward-follow-up-sent.png）")

    # The stand-in lead finishes every goal it is given (its go is still there): the ones not yet delivered are stopped.
    # One still being set up answers 409 for a moment.
    def stopped(h):
        return h.status() not in ("queued", "starting", "running") or h.act_error("cancel")[0] == 200
    for x in runs():
        wait(lambda: stopped(ctx.run(x["id"])), f"停下 {x['id']}", 60)
