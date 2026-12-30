"""Who a project's work goes to by default: an Agent, and nobody else."""

from app import drawn
from scenarios import scenario

KEEPER = "谁来整理项目记忆"
DEFAULT = "默认交给谁"


@scenario("project-default-agent", own=True, budget=60)
def project_default_agent(ctx, c):
    """项目默认只能交给一个 Agent：存成团队或数字员工被拒绝；新建项目和项目设置的「默认交给谁」只列 Agent，没有团队、数字员工和找招聘顾问，新项目先选好服务端给的那个；在设置里换一个，存下后开始页跟着换，也能为这一次换成团队；整理项目记忆的人空着时写「跟着项目默认的 Agent」，仍能选数字员工"""
    with ctx.private("project-default-agent") as ctx:
        # Opened before any Agent can work, the form takes the default once there is one.
        chosen = lambda name: f"{DEFAULT}：{name}"  # noqa: E731
        if ctx.app:
            ctx.app.until(lambda s: chosen("") in s["clickable"], "没有能用的 Agent 时，新建项目的「默认交给谁」空着", "new-project", "shot project-default-late-empty")
        t = ctx.team("project-default-agent", members=("m1",))
        agent, pid = t.agent(), t.project["id"]
        if ctx.app:
            st = ctx.app.until(lambda s: chosen(t.member_agent["name"]) in s["clickable"], "Agent 检查通过后，开着的表单自动补上它", "shot project-default-late", timeout=30,
                               show=lambda s: (s["sheet"], s["clickable"]))
            # The same form: whoever is there stays when one more can work.
            c(chosen("") not in st["clickable"] and drawn(ctx.app.picture("project-default-late")), "应用：没有重开表单（project-default-late.png）")
            ctx.api("POST", f"/api/agents/{t.lead_agent['id']}/check")
            ctx.app.until(lambda s: next((a["phase"] for a in s["agents"] if a["id"] == t.lead_agent["id"]), None) == "ok", "又一个 Agent 检查通过", timeout=90)
            c(chosen(t.member_agent["name"]) in ctx.app.do()["clickable"], "又有 Agent 能用，已经补上的不动")
            ctx.app.do("close-sheet")
        project = lambda: next(p for p in ctx.api("GET", "/api/setup")["projects"] if p["id"] == pid)  # noqa: E731
        ctx.api("POST", "/api/setup/projects", {"id": pid, "who": {"agent": agent}})
        for who in ({"preset": t.preset["id"]}, {"employee": t.member("m1")}, {"team": {"lead": t.preset["lead"], "seats": t.preset["seats"]}}):
            code, why = ctx.api_error("POST", "/api/setup/projects", {"id": pid, "who": who})
            c(code == 400 and project()["who"] == {"agent": agent}, f"默认交给 {next(iter(who))} 被拒绝，原来的不变（{code}：{why[:60]}）")
        usual = ctx.api("GET", "/api/setup")["defaultWho"]
        c(list(usual) == ["agent"], f"新项目和临时对话默认交给的是一个 Agent（{usual}）")
        if not ctx.app:
            return

        app = ctx.app
        agents = {a["name"] for a in ctx.api("GET", "/api/setup")["agents"]}
        others = {e["name"] for e in ctx.api("GET", "/api/setup")["employees"]} | {p["name"] for p in ctx.api("GET", "/api/setup")["presets"]} | {"管理团队预设", "临时拉一支队伍"}

        def listed(st):
            return set(st["clickable"]) & (agents | others)

        app.until(lambda s: any(p["id"] == pid and p["who"] == {"agent": agent} for p in s["projects"]), "应用读到项目", "reload", "open inbox")
        for name, sheet in (("new", "new-project"), ("settings", f"project {pid}")):
            for look in ("light", "dark"):
                app.do(f"appearance {look}", sheet, f"shot project-default-{name}-{look}")
                c(drawn(app.picture(f"project-default-{name}-{look}")), f"应用：表单画出来了（project-default-{name}-{look}.png）")
                st = app.until(lambda s: agents & set(s["clickable"]), "打开「默认交给谁」", f"click {DEFAULT}", f"shot project-default-{name}-list-{look}")
                can = {a["name"] for a in ctx.api("GET", "/api/setup")["agents"] if not a["unavailable"]}
                c(can <= listed(st) <= agents, f"应用：只列 Agent（{sorted(listed(st))}，project-default-{name}-list-{look}.png）")
                app.do(f"click {DEFAULT}", "close-sheet")
        app.do("appearance system")

        # The keeper may still be a digital employee; left empty, it goes with the project's Agent.
        rest = lambda s: next((x for x in s["clickable"] if x.startswith("其余 ")), None)  # noqa: E731
        m1 = f"{t.name} m1"
        app.do(f"project {pid}")
        st = app.until(rest, "整理记忆的人先列 6 位，别的收在「其余 N 位」里", f"click {KEEPER}")
        st = app.until(lambda s: m1 in s["clickable"] and not rest(s), "点开「其余 N 位」，都列出来", f"click {rest(st)}", "shot project-default-keeper")
        c("跟着项目默认的 Agent" in st["clickable"] and "跟着默认交给的人" not in st["clickable"],
          "应用：整理记忆的人空着时跟着项目默认的 Agent，也能选数字员工（project-default-keeper.png）")
        keeps = lambda: project().get("keeper") == {"employee": t.member("m1")}  # noqa: E731
        app.do(f"click {m1}", "click 保存")
        app.until(lambda s: s["sheet"] is None and keeps(), "整理记忆的人存成数字员工")
        app.do("reload", f"project {pid}", "shot project-default-kept", "close-sheet")
        c(drawn(app.picture("project-default-kept")), "应用：重开项目设置，写着选好的那位（project-default-kept.png）")

        # Another Agent, from the settings: the start page follows, and a team is for this once.
        lead = t.lead_agent
        ctx.api("POST", f"/api/agents/{lead['id']}/check")
        app.until(lambda s: next((a["phase"] for a in s["agents"] if a["id"] == lead["id"]), None) == "ok", "另一个 Agent 检查通过", timeout=90)
        app.do(f"project {pid}", f"click {DEFAULT}", f"click {lead['name']}", "click 保存")
        app.until(lambda s: s["start"]["who"] == {"agent": lead["id"]} and project()["who"] == {"agent": lead["id"]}, "换了默认的 Agent，开始页跟着换", f"open start:{pid}",
                  show=lambda s: s["start"])
        c(keeps(), "重开的设置里换了默认的 Agent 再存，整理记忆的人还是选好的那位")
        app.until(lambda s: (s["start"]["team"] or {}).get("seats"), "这一次换成团队", 'start-who {"preset": "%s"}' % t.preset["id"], show=lambda s: s["start"])
        c(project()["who"] == {"agent": lead["id"]}, "为这一次换人，项目默认的不变")
