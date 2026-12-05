"""The assistant passing the person's work on to a team (docs/domains/20261202-assistant.md#teams):
which teams it may use, a goal passed on and what its run asks and delivers coming back into the
conversation, and drafts waiting for the person's go, with the stand-in sidecar and team."""

from app import drawn
from lib import wait
from scenarios import scenario
from scenarios.assistant import ask, call, stand_in_sidecar


@scenario("assistant_teams", own=True, budget=60)
def assistant_teams(ctx, c):
    """助理把事交给团队：工具栏的「与团队协作」页按四步写出流程，列出每个工作区，默认不能派，不能派时助理派不出去；设成直接派后，助理派出的任务进派发队列，来源是助理，目标里分开写着用户的原话和助理补充的背景，任务记录里标着来自助理；负责人的提问、交付由 Janus 写成带编号的团队消息进对话，用户回答「提问 #1」经助理转给负责人；设成先问我时只起草，对话上方列出草稿，在应用里改过目标再派出，在对话里回复「派N」也能派出，「不派」不派；与团队协作页列出最近派出的任务；助理记下的跟进认出是哪个团队的事，用户在应用里看过 Janus 写好的目标后一键派出，只派一次，跟进写着那个任务的状态；应用显示的每一块都和服务端的视图一致"""
    with ctx.private("assistant-teams") as ctx:
        run(ctx, c)


def run(ctx, c):
    stand_in_sidecar(ctx.home, ctx.python)
    app = ctx.app
    server = lambda: ctx.api("GET", "/api/assistant?lang=zh")
    ctx.api("PUT", "/api/assistant/settings", {"briefAt": "", "api": "openai", "baseUrl": "http://127.0.0.1:9/v1", "model": "stand-in",
                                               "key": "sk-e2e-teams-0123456789"})
    ctx.api("POST", "/api/assistant/consent", {"agree": True})
    t = ctx.team("site", members=("m1",))
    ws = t.ws["id"]
    runs = lambda: [r for r in ctx.api("GET", f"/api/runs?workspace={ws}")["runs"] if r.get("origin") == "assistant"]

    # The teams page of the toolbar: how it goes, then every workspace, none open to the assistant
    # until the person says so, then what it passed on (nothing yet).
    pick = lambda a: {k: a["teams"][k] for k in ("flow", "rows", "choices", "note", "sent")}
    st = app.until(lambda s: s.get("assistant") is not None and pick(s["assistant"]) == pick(server()), "应用的与团队协作页和服务端一致",
                   "open assistant", "assistant-page teams")
    teams = st["assistant"]["teams"]
    row = next(r for r in teams["rows"] if r["id"] == ws)
    c(st["assistantPage"] == "teams" and st["assistantSettings"] is False, "工具栏有「与团队协作」一页，不在助理设置里")
    c([x["title"] for x in teams["flow"]] == ["你说一句", "助理选团队、写目标", "派出，或先问你", "团队做，消息回到对话"],
      "「怎么协作」按四步写出流程")
    c(row["access"] == "off" and [x["access"] for x in teams["choices"]] == ["off", "ask", "auto"],
      "「哪些团队可以协作」每个工作区一行，默认不能派，三档是不能派、先问我、直接派")
    c("团队 Agent 的模型" in teams["note"] and teams["sent"] == [], f"上方写明打开后什么发给谁（{teams['note'][:40]}）；还没有派出的任务")
    said = ask(ctx, call("delegate", {"workspace": ws, "goal": "把首页改成深色"}))
    c(runs() == [], f"不能派时助理派不出去（{str(said)[:60]}）")

    app.do("assistant-team " + ws + " auto")
    c(next(r for r in pick(server())["rows"] if r["id"] == ws)["access"] == "auto", "在与团队协作页设成直接派，服务端存下了")

    # Passed on at once: a goal run from the assistant, the person's words apart from its guess.
    ask(ctx, "把首页改成深色，周四给客户演示", call("delegate", {"workspace": ws, "goal": "首页改成深色\n周四演示用", "context": "用户周四要给客户演示"}))
    sent = runs()
    c(len(sent) == 1 and sent[0]["dispatchKey"].startswith("assistant:"), f"直接派：助理派出一个目标，来源是助理，key 是那条消息（{[r.get('dispatchKey') for r in sent]}）")
    r = ctx.run(sent[0]["id"])
    r.fake = t.fake
    goal = r.detail()["run"]["goal"]
    c(goal.startswith("首页改成深色") and "用户的原话" in goal and "把首页改成深色，周四给客户演示" in goal and "个人助理补充的背景" in goal,
      "目标里先是助理写的目标，再是 Janus 抄入的用户原话，最后是写明是推测的背景")
    c(r.has("run.queued", actor="assistant"), "进派发队列时记下是助理派的")
    st = app.until(lambda s: s.get("assistant") is not None and pick(s["assistant"]) == pick(server()) and s["assistant"]["teams"]["sent"],
                   "与团队协作页列出派出的任务", "open assistant", "assistant-page teams")
    listed = st["assistant"]["teams"]["sent"]
    c([x["run"] for x in listed] == [r.id] and listed[0]["team"] == "site" and listed[0]["title"] == "首页改成深色" and listed[0]["via"] == "Janus 应用",
      f"「最近派出的」列出这个任务：标题、团队、从哪里说的和状态（{listed[0]['state']}）")
    app.do("open assistant", "assistant-page teams", "shot assistant-teams-page")
    c(drawn(app.picture("assistant-teams-page")), "应用：与团队协作页画出来了（assistant-teams-page.png）")
    hist = lambda s: {x["id"]: x for x in (s.get("histories") or {}).get(ws, [])}
    app.until(lambda s: hist(s).get(r.id, {}).get("origin") == "assistant", "工作区的任务记录标着来自助理", "reload", f"open home:{ws}")
    app.do(f"open home:{ws}", "shot assistant-teams-home")
    c(True, "应用：工作区的任务记录里这个任务标着来自助理（assistant-teams-home.png）")

    # The lead asks; Janus writes it into the conversation, numbered; the person's answer goes back.
    lead = r.lead()
    text, err = lead.call("ask_user", {"question": "深色用纯黑还是深灰？", "why": "要看用户的品牌", "options": ["纯黑", "深灰"]})
    c(not err, "负责人用 ask_user 把问题交给用户")
    notes = lambda a: [(m["text"], m["parts"]) for m in a["messages"] if m["kind"] == "team"]
    st = app.until(lambda s: s.get("assistant") is not None and notes(s["assistant"]) and notes(s["assistant"]) == notes(server()),
                   "应用的对话里有团队的提问", "open assistant", "assistant-page home")
    text, parts = notes(st["assistant"])[0]
    c(parts["src"] == "提问 #1" and "site 团队" in parts["head"] and parts["run"] == r.id and "深色用纯黑还是深灰？" in text and "A. 纯黑" in text,
      f"提问写成「提问 #1」的团队消息：团队、问题和选项，能打开任务（{parts}）")
    app.do("open assistant", "assistant-page home", "shot assistant-teams-question")
    c(drawn(app.picture("assistant-teams-question")), "应用：团队提问的卡片画出来了（assistant-teams-question.png）")
    ask(ctx, "深灰", call("answer_team", {"n": 1, "answer": "深灰"}))
    answered = r.wait_event("question.answered")
    c("深灰" in str(answered.get("data")), "用户的回答经助理转给负责人")

    r.finish("结论：首页改成了深灰的深色主题。")
    st = app.until(lambda s: s.get("assistant") is not None and len(notes(s["assistant"])) == 2 and notes(s["assistant"]) == notes(server()),
                   "应用的对话里有交付", "open assistant", "assistant-page home")
    text, parts = notes(st["assistant"])[1]
    c(parts["src"] == "交付" and "首页改成了深灰的深色主题" in text, "交付写成团队消息，带着结论")
    app.do("open assistant", "assistant-page home", "shot assistant-teams-delivered")
    c(drawn(app.picture("assistant-teams-delivered")), "应用：交付的卡片画出来了（assistant-teams-delivered.png）")

    # Ask first: a draft, sent from the app with its goal edited.
    app.do("assistant-team " + ws + " ask")
    ask(ctx, "再加一个暗色切换", call("delegate", {"workspace": ws, "goal": "加一个暗色切换"}))
    drafts = lambda a: a["teams"]["drafts"]
    st = app.until(lambda s: s.get("assistant") is not None and drafts(s["assistant"]) and drafts(s["assistant"]) == drafts(server()),
                   "应用的对话上方列出草稿", "open assistant", "assistant-page home")
    d = drafts(st["assistant"])[0]
    c(len(runs()) == 1 and d["title"] == "加一个暗色切换" and "再加一个暗色切换" in d["words"] and d["why"] == "这个团队设成了先问你",
      "先问我：助理只起草，草稿写着原话和为什么要确认，没有派出")
    st = app.do("assistant-goal-draft " + d["id"], "shot assistant-teams-draft")
    c(st["assistantGoalDraft"] == d["id"] and drawn(app.picture("assistant-teams-draft")), "应用：改目标的表单画出来了（assistant-teams-draft.png）")
    app.do("assistant-send-draft " + d["id"] + " 加一个暗色切换，放在页头右边", "assistant-goal-draft")
    sent = runs()
    edited = next((x for x in sent if x["id"] != r.id), None)
    c(edited is not None and ctx.run(edited["id"]).detail()["run"]["goal"].startswith("加一个暗色切换，放在页头右边") and drafts(server()) == [],
      "在应用里改过目标再派出：派出的是改过的目标，草稿没了")

    # A draft answered in the conversation: 「派N」 sends it, 「不派」 lets it go; neither wakes the model.
    ask(ctx, "顺便把页脚也改了", call("delegate", {"workspace": ws, "goal": "页脚也改成深色"}))
    code = drafts(server())[0]["code"]
    before = len(runs())
    ask(ctx, f"派{code}")
    c(len(runs()) == before + 1 and drafts(server()) == [], f"在对话里回复「派{code}」，草稿派出")
    ask(ctx, "再把登录页改了", call("delegate", {"workspace": ws, "goal": "登录页也改成深色"}))
    ask(ctx, "不派")
    c(len(runs()) == before + 1 and drafts(server()) == [], "只有一张草稿时回复「不派」，不派出")
    # A follow-up it noted for this team: the person reads the goal Janus wrote and sends it in one
    # step, from the app; it goes once, and the follow-up then says how its run stands.
    ask(ctx, "记一下", call("add_follow_up", {"text": "周五前把首页改版的说明发给客户", "due": "2099-01-01", "team": "site"}))
    follow_ups = lambda a: a["today"]["followUps"]
    st = app.until(lambda s: s.get("assistant") is not None and follow_ups(s["assistant"]) and follow_ups(s["assistant"]) == follow_ups(server()),
                   "应用的跟进和服务端一致", "open assistant", "assistant-page home")
    f = follow_ups(st["assistant"])[0]
    c(f["team"] == {"id": ws, "name": "site"} and f["run"] is None and f["goal"].startswith("周五前把首页改版的说明发给客户") and "截止" in f["goal"],
      f"助理记下一条跟进，认出是 site 团队的事；派出前的目标由 Janus 写好（{f['goal'][:40]}）")
    c(ctx.api_error("POST", "/api/assistant/follow-ups/" + f["id"] + "/send", {"workspace": ws, "goal": " "})[0] == 400, "目标是空的派不出去")
    st = app.do("open assistant", "assistant-page home", "assistant-follow-up-send " + f["id"], "shot assistant-follow-up-send")
    c((st.get("assistantSend") or {}).get("id") == f["id"] and st["assistantSend"]["goal"] == f["goal"] and drawn(app.picture("assistant-follow-up-send")),
      "应用：点「派给 site」先看到 Janus 写好的目标（assistant-follow-up-send.png）")
    before = len(runs())
    app.do("assistant-follow-up-confirm")
    wait(lambda: len(runs()) == before + 1, "跟进派成目标", 30)
    goal = next(x for x in runs() if x["dispatchKey"] == "follow-up:" + f["id"])
    c(ctx.run(goal["id"]).detail()["run"]["goal"] == f["goal"], "派出的目标就是用户看过的那段，来源是助理，key 是这条跟进")
    st = app.until(lambda s: s.get("assistant") is not None and (follow_ups(s["assistant"]) or [{}])[0].get("run") and follow_ups(s["assistant"]) == follow_ups(server()),
                   "应用的跟进写着派出的任务", "open assistant", "assistant-page home")
    sent = follow_ups(st["assistant"])[0]["run"]
    c(sent["id"] == goal["id"] and sent["line"], f"派出后跟进写着那个任务现在怎样：{sent['line']}")
    c(ctx.api_error("POST", "/api/assistant/follow-ups/" + f["id"] + "/send", {"workspace": ws, "goal": f["goal"]})[0] == 400 and len(runs()) == before + 1,
      "一条跟进只派一次")
    app.do("open assistant", "assistant-page home", "shot assistant-follow-up-sent")
    c(drawn(app.picture("assistant-follow-up-sent")), "应用：派出后的跟进画出来了（assistant-follow-up-sent.png）")

    # The stand-in lead finishes every goal it is given (its go is still there): the ones not yet delivered are stopped.
    # One still being set up answers 409 for a moment.
    def stopped(h):
        return h.status() not in ("queued", "planning", "running") or h.act_error("cancel")[0] == 200
    for x in runs():
        wait(lambda: stopped(ctx.run(x["id"])), f"停下 {x['id']}", 60)
