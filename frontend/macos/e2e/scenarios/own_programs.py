"""OpenCode, Antigravity and Grok: their kinds and sign-ins in the catalog, all three refused as leads, and
OpenCode and Grok as collaborators. The stand-in OpenCode and Grok runtimes run the scripted agent as their own
program (`as_kind` and `GROK` in backend/testdata/fake_acp.py).
Antigravity's stand-in is put in once the server is up (`stand_in_antigravity`); what it reports in shapes of
its own is in backend/testdata/acp_updates.json."""

import json
import re

from app import drawn
from lib import stand_in_antigravity, subtask, wait
from scenarios import scenario


@scenario("own_programs", needs="setup", budget=45)
def own_programs(ctx, c):
    """OpenCode、Antigravity 和 Grok：类型和登录方式；三种都写明并且确实不能担任负责人：存数字员工、存团队预设、开任务都被拒绝并写明原因；Codex 派出的 OpenCode 协作者启动时拿到系统层并用看板交回结果；OpenCode 的对话照常回复；检查读出每个模型的推理强度，编辑页和新对话页按所选模型给出；Codex 派出的 Grok 协作者带着规则、资源包和 yoloMode 启动，用看板交回结果，用量每轮计一次；和 Grok 的对话照常回复；存着由 Grok 带队的预设，应用不换人，写明它不能当、可以换成谁；Antigravity 的数字员工没选权限时不请求批准，选了 Auto 的照常请求；Antigravity 用自己的工具写的计划显示成计划，它要求验证账号时按登录类错误告诉用户；Grok 的权限可以选，只在打开会话时生效；Codex 重试失败的模型请求时写明正在重试和原因，接上后不再写；Agent 压缩上下文时活动行写明正在压缩，会话里一条分隔线写着进行中、完成和前后大小，失败的写明原因，中途停下的写没有压缩完"""
    meta = ctx.api("GET", "/api/meta")
    kinds = {k["id"]: k for k in meta["kinds"]}
    oc, ag = kinds["opencode"], kinds["antigravity"]
    c([a["id"] for a in oc["auths"]] == ["import", "apikey"] and oc["isolation"] == "OPENCODE_CONFIG_DIR",
      f"OpenCode 的登录是复制本机配置和自定义 API，隔离目录变量是 OPENCODE_CONFIG_DIR（{oc['isolation']}）")
    c("OpenCode 不能担任负责人" in oc.get("note", ""), f"OpenCode 的类型写明不能担任负责人（{oc.get('note')}）")
    c([a["id"] for a in ag["auths"]] == ["import", "account", "apikey"] and "负责人" in ag.get("note", "")
      and ag["isolation"] == "--gemini-dir",
      f"Antigravity 共用本机 Google 登录、登录 Google 账号或用 API Key，写明不能担任负责人，配置目录经 --gemini-dir 给出（{ag.get('note')}）")
    runtimes = {a["id"]: a for a in ctx.api("GET", "/api/runtimes")["runtimes"]}
    runtime = runtimes["antigravity"]
    c(runtime["source"]["kind"] == "release" and runtime["package"] is None and not runtime["current"],
      f"Antigravity 的运行组件来自发布服务器，没有 npm 包，用到时才下载（{runtime['source']}）")
    gk = kinds["grok"]
    c([a["id"] for a in gk["auths"]] == ["import", "account", "apikey"] and gk["isolation"] == "GROK_HOME"
      and runtimes["grok"]["package"] == "@xai-official/grok",
      f"Grok 的登录是复制本机配置、Grok 账号和 xAI API Key，隔离目录变量是 GROK_HOME，运行组件来自 npm（{gk['isolation']} {runtimes['grok']['package']}）")
    c("Grok 不能担任负责人" in gk.get("note", ""), f"Grok 的类型写明不能担任负责人（{gk.get('note')}）")

    # Antigravity may not lead.
    ctx.api("POST", "/api/setup/agents", {"id": "own-ag", "kind": "antigravity", "name": "AG", "auth": "apikey", "apiKey": "e2e-key"})
    draft = ctx.api("POST", "/api/employees/draft?lang=zh", {"agent": "own-ag", "session": {}})
    c(draft["canLead"] is False and draft["leadNote"], f"Antigravity 的数字员工不能担任负责人，并写明原因（{draft['leadNote']}）")
    code, text = ctx.api_error("POST", "/api/setup/employees", {"id": "own-ag-lead", "name": "AG 负责人", "duty": "x", "agent": "own-ag", "lead": True})
    c(code == 400, f"把 Antigravity 的数字员工存为负责人被拒绝（{code} {text.strip()[:60]}）")
    # Never checked, so its runtime is never downloaded.
    ctx.api("DELETE", "/api/setup/agents/own-ag")

    # OpenCode may not lead: not as an employee, in a preset, or in a team put together for one run.
    t = ctx.team("own", members=("m1",), member_kind="opencode")
    member, agent_id = t.member("m1"), t.member_agent["id"]
    no_lead(ctx, c, t, agent_id, "OpenCode")

    # It collaborates.
    run = t.run("派一个子任务给 OpenCode")
    run.orchestrate(subtask("T1", member))
    run.wait_event("subtask.succeeded", subtask="T1")
    calls = t.fake.calls()
    c(re.search(r"^opencode launch \d+ system ok$", calls, re.M), "OpenCode 启动时就拿到了系统层（内联配置）")
    c("submit T1 taken" in calls, "OpenCode 协作者用看板的 submit 交回结果")
    run.finish("有 OpenCode 协作者的任务交付了")

    # A chat on OpenCode answers.
    chat = ctx.open_chat(member, opened=False)
    chat.act("message", member="lead", text="你好")
    said = wait(lambda: chat.has("member.message"), "OpenCode 对话的回复", 60)
    c(said[0]["text"].startswith("回复：你好"), f"OpenCode 对话照常回复（{said[0]['text'][:40]}）")

    # Effort by model: the default `plain` has none, `deep` has its own (`models` in fake_acp.py).
    t.fake.touch("models")
    ctx.api("POST", f"/api/agents/{agent_id}/check")
    def checked():
        a = next(x for x in ctx.api("GET", "/api/setup")["agents"] if x["id"] == agent_id)
        return a if a["phase"] == "ok" and "effortByModel" in a["options"] else None
    options = wait(checked, "OpenCode 检查通过并读完各模型的推理强度", 90)["options"]
    deep = options["effortByModel"].get("deep") or {}
    c(options.get("effort") is None and options["effortByModel"].get("plain", "x") is None
      and [o["value"] for o in deep.get("options", [])] == ["low", "max", "default"],
      f"检查逐个切换模型：默认模型没有推理强度，deep 有自己的一组（{options['effortByModel']}）")
    c(options["effortFor"][""] is None and options["effortFor"]["deep"] == deep, "设置接口按模型给出编辑器的推理强度选项")
    def effort(picks):
        controls = ctx.api("POST", "/api/start/draft", {"who": {"agent": agent_id}, "controls": picks})["controls"]
        return next((x for x in controls if x["id"] == "effort"), None)
    picked = effort({"model": "deep", "effort": "max"})
    c(effort({}) is None and picked and picked["current"] == "max",
      f"开始页按所选模型给推理强度：默认模型没有，选 deep 后可以选 max（{picked}）")
    ctx.api("POST", "/api/setup/employees", {"id": "own-deep", "name": "深思", "duty": "x", "agent": agent_id, "model": "deep", "effort": "max"})

    # Grok may not lead either; it collaborates.
    g = ctx.team("own-grok", members=("m1",), member_kind="grok")
    no_lead(ctx, c, g, g.member_agent["id"], "Grok")
    run = g.run("派一个子任务给 Grok")
    run.orchestrate(subtask("T1", g.member("m1")))
    run.wait_event("subtask.succeeded", subtask="T1")
    calls = g.fake.calls()
    # The one bundle is the library's skills: setup's e2e-skill, so this scenario needs setup.
    c("grok rules ok plugins 1 yolo no-ask" in calls,
      "Grok 协作者打开会话时带着规则（rules）、资源包（pluginDirs）和 yoloMode，问用户的工具关掉了")
    c("submit T1 taken" in calls, "Grok 协作者用看板的 submit 交回结果")
    run.finish("有 Grok 协作者的任务交付了")
    chat = ctx.open_chat(g.member("m1"), opened=False)
    chat.act("message", member="lead", text="你好")
    said = wait(lambda: chat.has("member.message"), "Grok 对话的回复", 60)
    c(said[0]["text"].startswith("回复：你好"), f"Grok 对话照常回复（{said[0]['text'][:40]}）")
    used = ctx.api("GET", f"{ctx.at(chat.id)}/usage")["run"]
    turns, rest = divmod(used["tokens"]["total"], 28698)
    cost = used["cost"]["lines"]
    c(turns >= 1 and rest == 0 and len(cost) == 1 and cost[0]["currency"] == "USD" and abs(cost[0]["amount"] - turns * 0.01128664) < 1e-9,
      f"Grok 每轮的 token 和费用各计一次（{turns} 轮，{cost}）")

    lead_goes_to_grok(ctx, c, t, g)
    grok_permission(ctx, c, g)
    antigravity(ctx, c)
    codex_retries(ctx, c)
    compactions(ctx, c)

    if not ctx.app:
        return
    # The editor of a new Antigravity: its note says it can't lead.
    st = ctx.app.do("reload", "agent-edit new antigravity apikey", "shot antigravity-agent-editor")
    c(st.get("agentEditorEnv", "") == "", "应用：新建 Antigravity 的 API Key 登录不带环境变量模板")
    ctx.app.do("close-sheet")
    # The editor of an employee on `deep` offers that model's levels.
    st = ctx.app.do("employee own-deep", "shot employee-effort-by-model")
    shown = (st.get("employeeEdit") or {}).get("efforts")
    c(shown == [o["value"] for o in deep["options"]] and drawn(ctx.app.picture("employee-effort-by-model")),
      f"应用：数字员工编辑器选 deep 时，推理强度是服务端给它的那一组（{shown}，employee-effort-by-model.png）")
    # They are on OpenCode: the lead switch is off, with the server's reason under it.
    st = ctx.app.until(lambda s: (s.get("employeeEdit") or {}).get("canLead") is not None, "数字员工编辑器读到负责人判断")
    edit = st["employeeEdit"]
    c(edit["canLead"] is False and edit["leadNote"].startswith("OpenCode 不能担任负责人"),
      f"应用：OpenCode 的数字员工不能打开「可以担任负责人」，下面写明原因（{edit['leadNote']}）")
    ctx.app.do("close-sheet")


def no_lead(ctx, c, t, agent_id, kind):
    """Agent `agent_id`, a `kind`, is refused as the lead wherever one is kept or started, and the answer says why."""
    draft = ctx.api("POST", "/api/employees/draft?lang=zh", {"agent": agent_id, "session": {}})
    c(draft["canLead"] is False and draft["leadNote"].startswith(f"{kind} 不能担任负责人"),
      f"{kind} 的数字员工不能担任负责人，并写明原因（{draft['leadNote']}）")
    c({"agent": agent_id} not in ctx.api("GET", "/api/setup")["leads"], f"能当负责人的名单里没有 {kind}")
    team = {"lead": {"agent": agent_id}, "seats": [{"agent": agent_id}, {"employee": t.member("m1")}]}
    for what, path, body in (
            ("存为负责人", "/api/setup/employees", {"id": "own-lead", "name": "负责人", "duty": "x", "agent": agent_id, "lead": True}),
            ("存带队的团队预设", "/api/setup/presets", {"id": "own-team", "name": "队伍", **team}),
            ("开一个由它带队的任务", "/api/start", {"text": "带队", "project": t.project["id"], "who": {"team": team}})):
        code, text = ctx.api_error("POST", path, body)
        c(code == 400 and f"是 {kind}，不能担任负责人" in text and "换成 Codex 或 Claude Code" in text,
          f"把 {kind} {what}被拒绝，写明原因和能当的有哪些（{code} {text.strip()[:120]}）")


def lead_goes_to_grok(ctx, c, t, g):
    """The preset of team `t` is led by an employee whose Agent becomes Grok: it keeps its people and its lead,
    says why they can't and who can, and no work starts under them until the person puts another in charge."""
    boss, other = t.preset["lead"]["employee"], t.lead_agent["id"]
    for agent_id in (g.member_agent["id"], other):
        ctx.api("POST", f"/api/agents/{agent_id}/check")
        wait(lambda a=agent_id: next((x for x in ctx.api("GET", "/api/setup")["agents"] if x["id"] == a and x["phase"] == "ok"), None), f"{agent_id} 检查通过", 90)
    was = next(e for e in ctx.api("GET", "/api/setup")["employees"] if e["id"] == boss)
    grok = {"id": boss, "name": was["name"], "duty": was["duty"], "agent": g.member_agent["id"]}
    code, text = ctx.api_error("POST", "/api/setup/employees", {**grok, "lead": True})
    c(code == 400 and "换成 Codex 或 Claude Code" in text, f"负责人的 Agent 换成 Grok、还留着「可以担任负责人」，存不下（{code} {text.strip()[:120]}）")
    ctx.api("POST", "/api/setup/employees", {**grok, "lead": False})
    kept = next(p for p in ctx.api("GET", "/api/setup")["presets"] if p["id"] == t.preset["id"])
    why = [x["text"] for x in kept["problems"]]
    c(kept["lead"] == {"employee": boss} and len(kept["seats"]) == 2, "预设的成员和负责人都还在，没有换人")
    c(any("Grok，不能担任负责人，可以换成 Codex 或 Claude Code" in x for x in why), f"预设写明负责人为什么不能当、可以换成谁（{why}）")
    code, text = ctx.api_error("POST", "/api/start", {"text": "带队", "project": t.project["id"], "who": {"preset": t.preset["id"]}})
    c(code == 400 and "可以换成 Codex 或 Claude Code" in text, f"用这个预设开任务被拒绝，写明同样的原因（{code} {text.strip()[:120]}）")
    if not ctx.app:
        return
    picked = json.dumps({"preset": t.preset["id"]})
    ctx.app.do("reload", f"open start:{t.project['id']}", f"start-who {picked}", "start-text 带队")
    st = ctx.app.until(lambda s: s["start"]["problems"], "开始页读到负责人的问题", "shot start-lead-cannot")
    start = st["start"]
    c(start["who"] == {"preset": t.preset["id"]} and start["team"]["lead"] == {"employee": boss} and start["hindrance"] == start["problems"][0]
      and "可以换成 Codex 或 Claude Code" in start["hindrance"] and drawn(ctx.app.picture("start-lead-cannot")),
      f"应用：开始页不换人，写明负责人不能当、可以换成谁，「开始」点不了（{start['hindrance']}，start-lead-cannot.png）")
    ctx.app.do(f"preset {t.preset['id']}", "shot preset-lead-cannot")
    c(drawn(ctx.app.picture("preset-lead-cannot")), "应用：修改这个预设的窗口（preset-lead-cannot.png）")
    ctx.app.do("close-sheet")
    # Another joins who can: still nobody takes over until the person says so.
    team = {**start["team"], "seats": [*start["team"]["seats"], {"agent": other}]}
    ctx.app.do(f"start-who {json.dumps({'team': team})}")
    st = ctx.app.until(lambda s: "设为负责人" in s["clickable"], "能当的人旁边有「设为负责人」")
    c(st["start"]["team"]["lead"] == {"employee": boss} and st["start"]["hindrance"], "应用：加了能当的人，负责人还是原来那位，仍然不能开始")
    ctx.app.do("click 设为负责人")
    st = ctx.app.until(lambda s: s["start"]["hindrance"] is None, "换了负责人就能开始")
    c(st["start"]["team"]["lead"] == {"agent": other}, "应用：点了「设为负责人」才换，换好就能开始")


def grok_permission(ctx, c, g):
    """An employee on Grok `g` who asks first: what the check offers, what the session opens in, and that an open
    session has no such switch."""
    agent_id = g.member_agent["id"]
    ctx.api("POST", f"/api/agents/{agent_id}/check")
    wait(lambda: next((a for a in ctx.api("GET", "/api/setup")["agents"] if a["id"] == agent_id and a["phase"] == "ok"
                       and a["options"].get("mode")), None), "Grok 检查通过，带上权限", 90)
    ctx.api("POST", "/api/setup/employees", {"id": "own-asks", "name": "先问", "duty": "x", "agent": agent_id, "session": {"mode": "ask"}})
    chat = ctx.open_chat("own-asks")
    opened = [x for x in g.fake.calls().splitlines() if x.startswith("grok rules")][-1]
    c(opened.endswith(" asks no-ask"), f"选了 Ask 的 Grok 数字员工，会话打开时不带 yoloMode，会请求批准（{opened}）")
    view = ctx.api("GET", f"{ctx.at(chat.id)}/view")["sessions"]["member:lead"]
    c(all(x["via"] != "opening" for x in view["controls"]), "打开着的会话里不列出 Grok 的权限：它只在打开会话时生效")
    if not ctx.app:
        return
    st = ctx.app.do("reload", "employee own-asks", "shot grok-permission")
    edit = st.get("employeeEdit") or {}
    c(edit.get("permissions") == [{"name": "Mode", "value": "ask", "options": ["Ask", "Auto-review", "Always-approve"]}]
      and "新开的会话" in (edit.get("permissionsHint") or "") and drawn(ctx.app.picture("grok-permission")),
      f"应用：Grok 数字员工的权限有三种，写明从新开的会话起生效（{edit.get('permissions')} {edit.get('permissionsHint')}）")
    ctx.app.do("close-sheet")


def antigravity_permission(ctx, c, t):
    """An employee on Antigravity `t` who chose no permission mode is not asked about, and one who chose Auto is:
    what the check offers, how each one's session starts, and that only the open one that asks can be switched."""
    agent_id = t.member_agent["id"]
    ctx.api("POST", f"/api/agents/{agent_id}/check")
    agent = wait(lambda: next((a for a in ctx.api("GET", "/api/setup")["agents"] if a["id"] == agent_id and a["phase"] == "ok"
                               and a["options"].get("mode")), None), "Antigravity 检查通过，带上权限", 90)
    mode = next(x for x in agent["options"]["controls"] if x["id"] == "mode")
    c([o["value"] for o in mode["options"]] == ["default", "accept-edits", "auto", "skip-permissions"] and mode["default"] == "skip-permissions",
      f"Antigravity 的权限是它自己的三种加 Skip permissions，默认是后者（{mode['default']}）")
    ctx.api("POST", "/api/setup/employees", {"id": "own-auto", "name": "选了 Auto", "duty": "x", "agent": agent_id, "session": {"mode": "auto"}})
    saved = next(e for e in ctx.api("GET", "/api/setup")["employees"] if e["id"] == "own-auto")
    c(saved["session"] == {"mode": "auto"}, f"明确选的 Auto 存得下（{saved['session']}）")
    for who, started, vias in ((t.member("m1"), "skips", ["opening"]), ("own-auto", "asks", ["config"])):
        chat = ctx.open_chat(who)
        opened = [x for x in t.fake.calls().splitlines() if x.startswith("antigravity dir")][-1]
        c(opened == f"antigravity dir ok {started}", f"{who} 的会话启动时{'带' if started == 'skips' else '不带'}跳过批准的参数（{opened}）")
        controls = chat.has("session.controls")[-1]["data"]["controls"]
        c([x["via"] for x in controls if x["id"] == "mode"] == vias, f"{who} 的会话记下它的权限怎样给的（{vias}）")
        shown = [x for x in ctx.api("GET", f"{ctx.at(chat.id)}/view")["sessions"]["member:lead"]["controls"] if x["id"] == "mode"]
        c(bool(shown) is (started == "asks") and all(o["value"] != "skip-permissions" for x in shown for o in x["options"]),
          "打开着的会话：不请求批准的不列出权限，会请求的只在 Antigravity 自己的几种之间切换")
        chat.act("message", member="lead", text="[ask-diff] 写个长文件")
        if started == "asks":
            asked = wait(lambda: chat.has("approval.requested"), "选了 Auto 的请求批准", 60)[-1]
            chat.act("approve", key=asked["data"]["key"], member="lead", allow=True, option="a1", label="Allow once")
        wait(lambda: ctx.replied(chat.id, "[ask-diff]"), f"{who} 的回复", 60)
        c(bool(chat.has("approval.requested")) is (started == "asks"), f"{who} {'的请求到了用户这里' if started == 'asks' else '没有停下来请求批准'}")
    if not ctx.app:
        return
    for who, value in ((t.member("m1"), "skip-permissions"), ("own-auto", "auto")):
        shot = f"antigravity-permission-{value}"
        edit = ctx.app.do("reload", f"employee {who}", f"shot {shot}").get("employeeEdit") or {}
        offered = edit.get("permissions") or [{}]
        c(offered[0].get("value") == value and (offered[0].get("options") or [None])[-1] == "Skip permissions" and len(offered[0]["options"]) == 4
          and "新开的会话" in (edit.get("permissionsHint") or "") and drawn(ctx.app.picture(shot)),
          f"应用：Antigravity 数字员工的权限选中 {value}，写明从新开的会话起生效（{offered}，{shot}.png）")
        ctx.app.do("close-sheet")


def antigravity(ctx, c):
    """Antigravity's permissions, and a chat on it: the plan it writes with its own tool shows as its plan, and
    its notice that the account has to be verified as an error of its account."""
    stand_in_antigravity(ctx.home, ctx.python)
    t = ctx.team("own-agy", members=("m1",), member_kind="antigravity")
    antigravity_permission(ctx, c, t)
    chat = ctx.open_chat(t.member("m1"))
    chat.act("message", member="lead", text="[play:antigravity-steps] 开始")
    wait(lambda: chat.has("member.plan"), "Antigravity 的计划", 60)

    def plan(shown, *steps):
        """The app draws the plan over the composer (`shown`) or no more, each step with its mark."""
        def drawn_so(r, s):
            p = r["conversations"]["member:lead"]["plan"]
            return p["shown"] is shown and [(x["text"], x["mark"]) for x in p["steps"]] == list(steps)
        return drawn_so
    ctx.ui(c, chat.id, plan(True, ("读代码", "进行中"), ("改代码", "未开始"), ("补文档", "未开始"), ("跑测试", "未开始")),
           "Antigravity 用 update_steps 写的计划在输入框上方", pages=("talk",))
    t.fake.touch("play-go")
    wait(lambda: ctx.replied(chat.id, "[play:antigravity-steps]"), "Antigravity 的回复", 60)
    c(len(chat.has("member.plan")) == 2 and not chat.has("tool.call"), "它的计划工具只记成计划，不记成工具调用")
    ctx.ui(c, chat.id, plan(False, ("读代码", "已完成"), ("改代码", "已完成"), ("补文档", "已跳过"), ("跑测试", "失败")),
           "跳过和失败的步骤照样写出来，没有剩下的步骤后计划收起")
    t.fake.touch("verify-account")
    chat.act("message", member="lead", text="再说一次")
    wait(lambda: chat.has("run.failed"), "账号要验证时对话停下", 60)
    problem = ctx.api("GET", f"{ctx.at(chat.id)}/view")["run"]["problem"]
    c("账号需要先验证" in problem["title"] and "Google 账号" in problem["fix"]
      and not any("Verification Required" in e["data"].get("text", "") for e in chat.has("member.message")),
      f"Antigravity 要求验证账号：服务端写明原因和去哪里处理，不记成回复（{problem['title']}：{problem['fix']}）")
    ctx.api("POST", f"/api/agents/{t.member_agent['id']}/check")
    failed = wait(lambda: next((a for a in ctx.api("GET", "/api/setup")["agents"] if a["id"] == t.member_agent["id"] and a["phase"] == "error"), None),
                  "检查不通过", 60)
    c("账号需要先验证" in failed["problem"]["title"], f"检查也不通过，写的是同一个原因（{failed['problem']['title']}）")


def codex_retries(ctx, c):
    """A chat on Codex whose model fails for a while: the running turn says it is trying again and why, until
    the model answers."""
    t = ctx.team("own-retry", members=("m1",), member_kind="codex")
    chat = ctx.open_chat(t.member("m1"))
    chat.act("message", member="lead", text="[play:codex-retry] 开始")
    wait(lambda: len(chat.has("session.retrying")) == 2, "Codex 的第二次重试", 60)

    def quiet(says):
        return lambda r, s: says(r["conversations"]["member:lead"]["quiet"] or "")
    ctx.ui(c, chat.id, quiet(lambda q: q.startswith("正在重试：") and "服务商暂时出了问题" in q),
           "Codex 重试失败的模型请求时，活动行写正在重试和原因", pages=("talk",))
    t.fake.touch("play-go")
    wait(lambda: chat.has("session.retrying")[-1]["data"].get("over"), "Codex 接上了", 60)
    ctx.ui(c, chat.id, quiet(lambda q: "正在重试" not in q), "接上以后不再写正在重试")
    t.fake.touch("play-end")
    wait(lambda: ctx.replied(chat.id, "[play:codex-retry]"), "Codex 的回复", 60)


def compactions(ctx, c):
    """An agent making room in its context: the running turn says so, and one line across the conversation says how
    it went. One that failed says why; one stopped midway, that it was."""
    t = ctx.team("own-compact", members=("m1",), member_kind="claude")
    chat = ctx.open_chat(t.member("m1"))
    chat.act("message", member="lead", text="[play:claude-compact] 开始")
    wait(lambda: chat.has("session.compaction"), "开始压缩", 60)

    def talk(r):
        return r["conversations"]["member:lead"]

    def across(*lines):
        return lambda r, s: [x["across"] for x in talk(r)["rows"] if x.get("type") == "session.compaction"] == list(lines)
    ctx.ui(c, chat.id, lambda r, s: across("正在压缩上下文")(r, s) and (talk(r)["quiet"] or "").startswith("正在压缩上下文 · "),
           "压缩上下文时，活动行写正在压缩和用了多久，会话里有一条分隔线", pages=("talk",))
    t.fake.touch("play-go")
    done = "已压缩上下文 · 13.2K → 3.4K tokens"
    ctx.ui(c, chat.id, lambda r, s: across(done)(r, s) and "正在压缩" not in (talk(r)["quiet"] or ""),
           "压缩完还是那一条分隔线，写着前后各占多少，活动行不再写正在压缩", pages=("talk",))
    t.fake.touch("play-end")
    wait(lambda: ctx.replied(chat.id, "[play:claude-compact]"), "压缩之后的回复", 60)
    chat.act("message", member="lead", text="[play:opencode-compact-failed] 再来")
    wait(lambda: ctx.replied(chat.id, "[play:opencode-compact-failed]"), "压缩失败之后的回复", 60)
    failed = "上下文没有压缩成功\nModel request failed: overloaded"
    ctx.ui(c, chat.id, across(done, failed), "压缩失败的写明原因", pages=("talk",))
    chat.act("message", member="lead", text="[play:claude-compact] 接着")
    wait(lambda: chat.has("session.compaction")[-1]["data"]["state"] == "in_progress", "又开始压缩", 60)
    chat.act("interrupt", member="lead")
    wait(lambda: chat.has("session.compaction")[-1]["data"]["state"] == "cancelled", "停下时压缩也结束", 60)
    ctx.ui(c, chat.id, across(done, failed, "上下文没有压缩完"), "中途停下的写没有压缩完", pages=("talk",))
