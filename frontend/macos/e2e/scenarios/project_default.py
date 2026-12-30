"""Who a project's work goes to by default: an Agent, and nobody else."""

from app import drawn
from scenarios import scenario

KEEPER = "谁来整理项目记忆"
DEFAULT = "默认交给谁"


@scenario("project-default-agent", own=True, budget=60)
def project_default_agent(ctx, c):
    """项目默认只能交给一个 Agent：存成团队或数字员工被拒绝；新建项目和项目设置的「默认交给谁」只列 Agent，没有团队、数字员工和找招聘顾问，新项目先选好服务端给的那个；在设置里换一个，存下后开始页跟着换，也能为这一次换成团队；整理项目记忆的人空着时写「跟着项目默认的 Agent」，仍能选数字员工"""
    with ctx.private("project-default-agent") as ctx:
        t = ctx.team("project-default-agent", members=("m1",))
        agent, pid = t.agent(), t.project["id"]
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
        st = app.do(f"project {pid}", f"click {KEEPER}", "shot project-default-keeper")
        c("跟着项目默认的 Agent" in st["clickable"] and f"{t.name} m1" in st["clickable"] and "跟着默认交给的人" not in st["clickable"],
          "应用：整理记忆的人空着时跟着项目默认的 Agent，也能选数字员工（project-default-keeper.png）")
        app.do(f"click {t.name} m1", "click 保存")
        app.until(lambda s: s["sheet"] is None and project().get("keeper") == {"employee": t.member("m1")}, "整理记忆的人存成数字员工")

        # Another Agent, from the settings: the start page follows, and a team is for this once.
        lead = t.lead_agent
        ctx.api("POST", f"/api/agents/{lead['id']}/check")
        app.until(lambda s: next((a["phase"] for a in s["agents"] if a["id"] == lead["id"]), None) == "ok", "另一个 Agent 检查通过", timeout=90)
        app.do(f"project {pid}", f"click {DEFAULT}", f"click {lead['name']}", "click 保存")
        app.until(lambda s: s["start"]["who"] == {"agent": lead["id"]} and project()["who"] == {"agent": lead["id"]}, "换了默认的 Agent，开始页跟着换", f"open start:{pid}",
                  show=lambda s: s["start"])
        app.until(lambda s: (s["start"]["team"] or {}).get("seats"), "这一次换成团队", 'start-who {"preset": "%s"}' % t.preset["id"], show=lambda s: s["start"])
        c(project()["who"] == {"agent": lead["id"]}, "为这一次换人，项目默认的不变")
