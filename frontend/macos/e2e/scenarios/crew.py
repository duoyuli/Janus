"""Who does it, chosen and changed as the work goes: a temporary team of Agents, its people changed while a goal run goes on, others brought into a chat,
and an Agent out of quota handed over to another."""

import json
import os
import time

from app import drawn
from lib import git_repo, http, subtask, wait
from scenarios import listed, scenario


def member_of(row, **seat):
    """The member id of the one in `row`'s team who is `employee=` or, being an Agent itself, `agent=`."""
    return next(m["id"] for m in row["snapshot"]["members"]
                if m["employee"] == seat.get("employee", "") and ("agent" not in seat or m["agent"] == seat["agent"]))


@scenario("temporary-team", budget=60)
def temporary_team(ctx, c):
    """临时队伍：开始时直接放两个 Agent，不建数字员工和团队预设，负责人照样派活；任务进行中加一名数字员工，负责人在会话里得知，新来的人接到子任务；换负责人、不变的队伍被拒绝；队伍不合规则时不开始"""
    t = ctx.team("temporary-team", members=("m1",), script={"T1": ["write:one.txt"], "T2": ["write:two.txt"]}, fake_files=("steer",))
    lead, helper, m1 = {"agent": t.lead_agent["id"]}, {"agent": t.member_agent["id"]}, {"employee": t.member("m1")}
    before = ctx.api("GET", "/api/setup")
    team = {"lead": lead, "seats": [lead, dict(helper, job="写文件")]}
    alone = ctx.api_error("POST", "/api/start", {"project": t.project["id"], "who": {"team": {"lead": lead, "seats": [lead]}}, "text": "写两个文件"})
    c(alone[0] == 400 and "至少还需要一名成员" in alone[1], f"只有负责人的队伍不能开始（{alone[0]}：{alone[1][:60]}）")
    nowhere = ctx.api_error("POST", "/api/start", {"who": {"team": team}, "text": "写两个文件"})
    c(nowhere[0] == 400, f"没有项目时不能交给一支队伍（{nowhere[0]}：{nowhere[1][:60]}）")

    r = t.run("写两个文件", who={"team": team})
    r.lead()
    row = r.detail()["run"]
    who = [(m["name"], m["agent"], m["employee"]) for m in row["snapshot"]["members"]]
    c(sorted(w[1:] for w in who) == sorted([(t.lead_agent["id"], ""), (t.member_agent["id"], "")]), f"队伍里是两个 Agent 本身，没有数字员工（{who}）")
    after = ctx.api("GET", "/api/setup")
    ids = lambda setup, kind: sorted(x["id"] for x in setup[kind] if x["id"].startswith("temporary-team"))  # noqa: E731
    c(all(ids(before, k) == ids(after, k) for k in ("employees", "presets")), "没有为这次新建数字员工和团队预设")
    r.orchestrate(subtask("T1", member_of(row, agent=t.member_agent["id"])))
    r.wait_event("subtask.succeeded", subtask="T1")
    c(True, "负责人把子任务派给 Agent 本身，做完了")

    # Changed while it goes on: one more, the lead told; not another lead, not the same team.
    code, why = r.act_error("crew", team=team)
    c(code == 400, f"队伍没有变时拒绝（{code}：{why[:60]}）")
    code, why = r.act_error("crew", team={"lead": m1, "seats": [m1, helper]})
    c(code == 400 and "负责人还是" in why, f"进行中不能换负责人（{code}：{why[:60]}）")
    c(r.act("crew", team={"lead": lead, "seats": team["seats"] + [m1]}) == {"ok": True, "owner": "run"}, "进行中给队伍加一名数字员工")
    changed = r.wait_event("run.crew_changed")
    c([m["name"] for m in changed["data"]["joined"]] == ["temporary-team m1"] and changed["data"]["left"] == [], f"记录里写着谁加进来（{changed['text']}）")
    t.fake.wait_call("改了这个任务的队伍")
    c(True, "负责人在自己的会话里得知队伍改了")
    if ctx.app:
        members = [m["id"] for m in r.detail()["run"]["snapshot"]["members"]]
        ctx.app.until(lambda s: (s.get("run") or {}).get("id") == r.id and [m["id"] for m in s["run"]["members"]] == members, "任务页列出新加的人",
                      f"open run:{r.id}")
        ctx.app.do("crew", "shot temporary-team-crew", "crew")
        c(drawn(ctx.app.picture("temporary-team-crew")), f"应用：任务的成员里有新加的人（{members}），改队伍的弹层画出来了（temporary-team-crew.png）")
    r.orchestrate(subtask("T2", member_of(r.detail()["run"], employee=t.member("m1"))))
    r.wait_event("subtask.succeeded", subtask="T2")
    r.finish("两个文件写好了")
    c(sorted(f for f in os.listdir(t.repo) if f.endswith(".txt")) == ["one.txt", "two.txt"], "新来的人接到子任务做完，两个文件都合并进了项目")


@scenario("bring-in", budget=60)
def bring_in(ctx, c):
    """对话中途拉人：和负责人聊过的临时对话，放进项目之前、没说过话时都不能拉人；放进项目后拉来一个 Agent，对话变成同一个 id 的任务，之前说的都在，原来聊的那位接着自己的会话当负责人，把聊的事做完并交付；侧栏里它从临时对话移到项目下，再从对话的接口读返回 404，对话里打开过的 Artifact 地址照样能用；审计页的「决策」列出放进项目和拉人"""
    t = ctx.team("bring-in", members=("m1",), script={"T1": ["write:fixed.txt"]})
    # The stand-in agent answers as in a chat in a folder whose path has `/chats/` in it.
    folder = git_repo(ctx.path("bring-in", "chats", "ledger"), {"README.md": "ledger\n"})
    lead, helper = {"employee": "bring-in-lead"}, {"agent": t.member_agent["id"]}
    pid = ctx.api("POST", "/api/setup/projects", {"name": "账本", "path": folder, "who": helper, "readCommits": False})["id"]
    team = {"lead": lead, "seats": [lead, helper]}

    r = ctx.open_chat(lead["employee"])
    code, why = r.act_error("crew", team=team)
    c(code == 400, f"没说过话的对话不能拉人（{code}：{why[:60]}）")
    r.act("message", member="lead", text="税额差一分")
    wait(lambda: ctx.replied(r.id, "税额差一分"), "负责人在对话里回复", 60)
    r.wait_status("running")
    r.act("message", member="lead", text="[artifact] 把差额列成一页")
    page = wait(lambda: r.has("artifact.published"), "负责人在对话里发布一页", 60)[0]["data"]["artifact"]
    r.wait_status("running")
    link = ctx.api("GET", f"{ctx.at(r.id)}/artifacts/{page}/link")["path"]
    code, why = r.act_error("crew", team=team)
    c(code == 400 and "先放进项目" in why, f"临时对话要先放进项目才能拉人（{code}：{why[:60]}）")
    if ctx.app:
        ctx.app.until(lambda s: (s.get("run") or {}).get("id") == r.id and r.id in [x["id"] for x in s["sidebar"]["loose"]], "侧栏把它列为临时对话",
                      f"open solo:{r.id}")
        ctx.app.do("move", "shot bring-in-move", "move")
        c(drawn(ctx.app.picture("bring-in-move")), "应用：「放进项目」的弹层画出来了（bring-in-move.png）")
    # The turn's end is told a moment after its words; until then the chat is busy (409).
    wait(lambda: r.act_error("project", project=pid)[0] == 200, "对话放进项目", 30)
    under = lambda: {p["id"]: [(x["id"], x["kind"]) for x in p["records"]] for p in ctx.api("GET", "/api/sidebar")["projects"]}[pid]  # noqa: E731
    c(under() == [(r.id, "chat")], "放进项目后，侧栏把这个对话列在项目下")

    said = wait(lambda: r.act("crew", team=team), "拉一个 Agent 进来", 30)
    ctx.owners.pop(r.id)
    c(said == {"ok": True, "owner": "run"} and ctx.api_error("GET", f"/api/solos/{r.id}")[0] == 404 and under() == [(r.id, "goal")],
      "对话变成了同一个 id 的任务，从任务的接口读，侧栏里也写成任务")
    # A page opened from the chat goes on: it is reloaded, asks for the other versions and shows them.
    read = lambda at: http(ctx.addr, "GET", at, raw=True, local=False)[1].decode()  # noqa: E731
    now = ctx.api("GET", f"{ctx.at(r.id)}/artifacts/{page}/link")["path"]
    c(link.startswith("/artifact/solo/") and now.startswith("/artifact/run/") and "季度报告" in read(link) and "季度报告" in read(f"{link}index.html")
      and '"version":1' in read(f"{link}.versions").replace(" ", ""), f"在对话里打开的 Artifact 页面，变成任务后原来的地址照样能刷新、列出版本（{link}）")
    if ctx.app:
        ctx.app.until(lambda s: listed(s, pid).get(r.id, {}).get("owner") == "run" and r.id not in [x["id"] for x in s["sidebar"]["loose"]]
                      and s["screen"] == f"run:{r.id}", "对话变成任务后，应用跟着打开任务", f"open run:{r.id}", "shot bring-in-task")
        c(drawn(ctx.app.picture("bring-in-task")), "应用：侧栏把它从临时对话移到项目下，任务页带着之前说的（bring-in-task.png）")
    c(r.has("run.crew") and ctx.replied(r.id, "税额差一分"), "之前说的还在，记着什么时候拉了人")
    r.fake = t.fake
    r.wait_event("session.prompt", data__channel="goal")
    row = r.detail()["run"]
    c("税额差一分" in row["goal"] and "loaded in" in t.fake.calls(), f"目标是聊的那件事（{row['goal']}），负责人接着原来的会话")
    r.orchestrate(subtask("T1", member_of(row, agent=t.member_agent["id"])))
    r.wait_event("subtask.succeeded", subtask="T1")
    r.finish("税额对上了")
    c(r.status() == "delivered" and os.path.exists(os.path.join(folder, "fixed.txt")), "拉来的 Agent 做完子任务，任务交付并合并进项目")
    if ctx.app:
        # Both were the person's doing: the audit log files them under 「决策」, each by its own kind.
        kinds = ctx.api("GET", "/api/meta")["auditCategories"]
        st = ctx.app.until(lambda s: "run.merged" in [e["raw"] for e in s["run"]["audited"]], "审计页按「决策」筛选", f"open run:{r.id}", "page audit", "audit decisions")
        rows = st["run"]["audited"]
        c({"run.in_project", "run.crew"} <= {e["type"] for e in rows} and all(e["type"] == e["raw"] and e["text"] and kinds[e["raw"]] == "decisions" for e in rows),
          f"应用：审计页的「决策」列出放进项目和拉人，各写着发生了什么（{[(e['type'], e['text'][:20]) for e in rows]}）")
        ctx.app.do(f"shot {r.id}-audit")
        c(drawn(ctx.app.picture(f"{r.id}-audit")), f"应用：审计页画出来了（{r.id}-audit.png）")
        every = ctx.app.do("audit all")["run"]
        c(len(every["audited"]) > len(rows) and all(e["type"] == e["raw"] for e in every["audited"]), "应用：没有认不出的事件")


@scenario("quota", own=True, budget=60)
def quota(ctx, c):
    """额度用完换人：协作者的 Agent 额度用完时，它的子任务停下等用户，不算失败，待处理里写明谁停下、能换成哪个 Agent；用户换成同类的另一个账号后子任务接着做完，数字员工的设置不变；之后开始别的事时，页面写明谁的额度用完了，默认换掉，照着开始的对话用换成的 Agent；在设置里点「已经好了」后不再提。Agent 报告了自己账号的额度时，设置里写明每个窗口用了多少、什么时候重置，卡片上写明它给的重置时间"""
    # Of its own: on the shared service another scenario's Agent of the same kind is offered as well.
    with ctx.private("quota") as ctx:
        run_quota(ctx, c)


def run_quota(ctx, c):
    t = ctx.team("quota", members=("m1",), script={"T1": ["write:done.txt"]})
    out, m1 = t.member_agent["id"], t.member("m1")
    # The collaborator's Agent and a second one of its kind, each an account of its own to the
    # stand-in; the lead's is another.
    def account(id_, name):
        return ctx.api("POST", "/api/setup/agents", {"id": id_, "kind": "claude", "name": f"quota {name}", "auth": "apikey",
                                                     "envText": f"FAKE_DIR={t.fake.dir}\nFAKE_ACCOUNT={name}\nexport ANTHROPIC_AUTH_TOKEN=e2e-token"})["id"]
    account(out, "fake-one")
    spare = account("quota-spare", "spare")
    ctx.api("POST", f"/api/agents/{spare}/check")
    wait(lambda: {x["id"]: x["phase"] for x in ctx.api("GET", "/api/setup")["agents"]}.get(spare) == "ok", "备用的 Agent 检查通过", 90)
    c(t.draft()["quota"] == [], "额度都还有时，开始之前不提")

    # What the runtime of the one that runs out says of its account, in the shape of the official ones.
    def at(hours):
        return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() + hours * 3600))
    def meter(id_, label, window, used, hours):
        return {"meterId": id_, "label": label, "usedPercent": used, "window": window, "resetsAt": at(hours), "status": "exceeded" if used == 100 else "ok"}
    t.fake.touch("quota-status.json", json.dumps({"fake-one": {
        "report": {"pools": [
            {"poolId": "plan", "label": "Plan usage", "state": "exhausted", "meters": [meter("five_hour", "5-hour limit", "PT5H", 100, 3), meter("seven_day", "Weekly limit", "P7D", 64.7, 70)]},
            {"poolId": "seven_day_opus", "label": "Opus weekly", "state": "available", "meters": [meter("seven_day", "Weekly limit", "P7D", 8, 70)]}]},
        "refused": {"poolId": "plan", "meterId": "five_hour", "resetsAt": at(3)}}}))

    r = t.run("写一个文件")
    r.lead()
    t.fake.touch("quota-fake-one")
    r.orchestrate(subtask("T1", m1))
    gone = r.wait_event("quota.ran_out")
    c(gone["data"]["agent"] == out and not r.has("subtask.failed"), f"记下哪个 Agent 的额度用完，子任务不算失败（{gone['text'][:60]}）")
    entry = lambda: next((e for e in ctx.api("GET", "/api/inbox?lang=zh")["pending"] if e["run"] == r.id and e["kind"] == "quota"), None)  # noqa: E731
    asked = wait(entry, "待处理里有额度用完的一条", 30)
    bodies = [a["body"] for a in asked["actions"]]
    c([b.get("to") for b in bodies] == [spare, None], f"待处理里能换成同类的另一个 Agent，或说我处理好了（{asked['title']}：{asked['text'][:60]}）")
    left = lambda lang: {a["id"]: a["quota"] for a in ctx.api("GET", f"/api/setup?lang={lang}")["agents"]}  # noqa: E731
    zh, en = left("zh"), left("en")
    c([(w["name"], w["used"]) for w in zh[out]["windows"]] == [("5 小时", "用完了"), ("每周", "用了 64%"), ("Opus，每周", "用了 8%")]
      and all(w["resets"].endswith(" 重置") for w in zh[out]["windows"]) and zh[out]["note"].endswith(" 的数"),
      f"设置里写明每个窗口用了多少、什么时候重置、是什么时候的数（{zh[out]}）")
    c([(w["name"], w["used"]) for w in en[out]["windows"]] == [("5 hours", "Used up"), ("Weekly", "64% used"), ("Opus, weekly", "8% used")]
      and zh[spare] is None, f"英文也一样；没有报告额度的 Agent 没有这一栏（{en[out]['note']}）")
    card = lambda lang: next(p["quota"] for p in ctx.api("GET", f"/api/runs/{r.id}/view?lang={lang}")["board"]["pending"] if p["kind"] == "quota")  # noqa: E731
    resets, says = card("zh")["resets"], [card("zh")["choices"][0]["goOn"], card("zh")["goOn"]]
    c(resets.startswith("quota fake-one 给的重置时间：") and "重置时间" not in asked["text"], f"卡片写明它给的重置时间（{resets}）")
    c(says == ["换成 quota spare 接着做", "还用 quota fake-one 接着做"] and asked["actions"][0]["label"] == says[0]
      and card("en")["choices"][0]["goOn"] == "Switch to quota spare and Go On", f"按钮上写明换成谁，还是用原来的（{says}）")
    if ctx.app:
        shown = lambda s: [(q["resets"], q["goOn"]) for q in (s.get("run") or {}).get("quota", [])] == [(resets, says[0])]  # noqa: E731
        ctx.app.until(shown, "应用：卡片上写着重置时间，按钮上写着换成谁", f"open run:{r.id}", show=lambda s: s.get("run"))
        windows = [" ".join([w["name"], w["used"], w["resets"]]) for w in zh[out]["windows"]]
        told = lambda s: [(q["id"], q["windows"]) for q in s.get("quota", [])] == [(out, windows)]  # noqa: E731
        ctx.app.until(told, "应用：设置里写着各个窗口", "reload", "open settings:agents", show=lambda s: s.get("quota"))
        for look in ("light", "dark"):
            for name, page in (("card", f"run:{r.id}"), ("settings", "settings:agents")):
                ctx.app.do(f"appearance {look}", f"open {page}", f"shot quota-{name}-{look}")
                c(drawn(ctx.app.picture(f"quota-{name}-{look}")), f"应用：额度画出来了（quota-{name}-{look}.png）")
        ctx.app.do("appearance system")
    code, why = r.act_error("quota", key=bodies[0]["key"], to=out)
    c(code == 400 and entry(), f"换成用完额度的那个自己被拒绝，还在等（{code}：{why[:60]}）")
    r.act(**{("type_" if k == "type" else k): v for k, v in bodies[0].items()})
    r.wait_event("subtask.succeeded", subtask="T1")
    now = next(m["agent"] for m in r.detail()["run"]["snapshot"]["members"] if m["employee"] == m1)
    c(now == spare and not entry(), f"换成 {spare} 后子任务做完，待处理里没有了")
    saved = next(e for e in ctx.api("GET", "/api/setup")["employees"] if e["id"] == m1)
    c(saved["agent"] == out, "只改这个任务，数字员工还绑着原来的 Agent")
    r.finish("写好了")

    # What starts next is told, and swaps unless the person says otherwise.
    d = ctx.api("POST", "/api/start/draft?lang=zh", {"who": {"employee": m1}})
    c([(q["agent"]["id"], q["instead"]["agent"]) for q in d["quota"]] == [(out, spare)] and d["swap"] == {out: spare} and d["quota"][0]["line"],
      f"开始之前写明谁的额度用完了，默认换掉（{d['quota'][0]['line']}）")
    if ctx.app:
        line = d["quota"][0]["line"]
        st = ctx.app.until(lambda s: [(q["agent"], q["swapped"], q["line"]) for q in s["start"]["quota"]] == [(out, spare, line)], "开始页写明谁的额度用完、换成谁",
                           "open start:loose", f'start-who {json.dumps({"employee": m1})}', "shot quota-start", show=lambda s: s["start"])
        c(st["start"]["problems"] == [] and drawn(ctx.app.picture("quota-start")), f"应用：开始页写着「{line}」，默认换掉，能不能开始看换成的那个（quota-start.png）")
        ctx.app.do(f"start-swap {out} own")
        ctx.app.until(lambda s: s["start"]["quota"] and s["start"]["quota"][0]["swapped"] is None, "也可以照用原来的", show=lambda s: s["start"])
    chat = ctx.api("POST", "/api/start", {"who": {"employee": m1}, "text": "你好", "swap": d["swap"]})["id"]
    wait(lambda: ctx.replied(chat, "你好"), "换了 Agent 的对话回复", 60)
    c([m["agent"] for m in ctx.api("GET", ctx.at(chat))["run"]["snapshot"]["members"]] == [spare], "照着开始的对话用换成的 Agent")
    ctx.api("POST", f"/api/agents/{out}/quota/clear")
    c(ctx.api("POST", "/api/start/draft?lang=zh", {"who": {"employee": m1}})["quota"] == [], "在设置里点「已经好了」后，开始之前不再提")

    # Out of quota a chat has failed and its session is closed; the card still asks who goes on.
    # The first one's quota is back and it passed its check, so the chat can go on on it.
    if ctx.app:
        t.fake.remove("quota-fake-one")
        ctx.api("POST", f"/api/agents/{out}/check")
        wait(lambda: {x["id"]: x["phase"] for x in ctx.api("GET", "/api/setup")["agents"]}[out] == "ok", "原来的 Agent 检查通过", 90)
        t.fake.touch("quota-spare")
        ctx.app.do(f"open solo:{chat}", "draft member:lead 再记一笔", "press command-return")
        view = lambda: ctx.api("GET", f"{ctx.at(chat)}/view?lang=zh")  # noqa: E731
        asks = lambda: [p["quota"]["choices"][0]["goOn"] for p in view()["board"]["pending"] if p["kind"] == "quota" and p["quota"]["choices"]]  # noqa: E731
        go = wait(asks, "对话的额度用完，服务端问换成谁", 60)[0]
        st = ctx.app.until(lambda s: [q["goOn"] for q in s["run"]["quota"]] == [go] and go in s["clickable"], "应用：对话里有换 Agent 的卡片", show=lambda s: s["run"])
        c("从中断处继续" not in st["clickable"], "应用：怎么接着做只问这一处")
        for look in ("light", "dark"):
            ctx.app.do(f"appearance {look}", f"shot quota-chat-{look}")
            c(drawn(ctx.app.picture(f"quota-chat-{look}")), f"应用：对话额度用完的卡片（quota-chat-{look}.png）")
        ctx.app.do("appearance system", f"click {go}")
        # The new session is told to go on with the person's last message, and answers that.
        wait(lambda: ctx.replied(chat, "[Janus] 你上一轮没做完就停了"), "换了 Agent，对话接着回复", 60)
        c([m["agent"] for m in ctx.api("GET", ctx.at(chat))["run"]["snapshot"]["members"]] == [out] and not asks(), "对话用的是换成的 Agent，不再问")
