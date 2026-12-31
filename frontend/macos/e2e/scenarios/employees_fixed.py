"""The default digital employees that always stay, and their group, which comes first."""

from app import drawn
from lib import wait
from scenarios import scenario

FIXED = ("friend", "recruiter", "project-hub")
KEPT = "是 Janus 自带的"


@scenario("employees-fixed", own=True, budget=60)
def employees_fixed(ctx, c):
    """「对话」组排在最上面；老友、招聘顾问、项目主控改得了名字、职责、指令和 Agent，不能删除、归档、换分组，改了名也一样，这一组也不能改名；界面上没有这些按钮；自己的人照样能放进这一组、移出去、归档和删除"""
    with ctx.private("employees-fixed") as ctx:
        t = ctx.team("employees-fixed", members=("m1",))
        served = lambda: ctx.api("GET", "/api/setup?lang=zh")  # noqa: E731
        people = lambda: {e["id"]: e for e in served()["employees"]}  # noqa: E731

        def save(id_, **changes):
            return {**{k: v for k, v in people()[id_].items() if k != "seedUpdates"}, **changes}

        groups = served()["employeeGroups"]
        c(groups[0]["title"] == "对话" and groups[0]["fixed"] and set(FIXED) == set(groups[0]["employees"]) and not any(g["fixed"] for g in groups[1:]), f"「对话」组排在最前（{[g['title'] for g in groups]}）")
        c({i for i, e in people().items() if e["fixed"]} == set(FIXED), "三位标成固定的，别人都不是")

        # The person's own, in the same group: nothing is different about them.
        mine = ctx.api("POST", "/api/setup/employees", {"name": "自己人", "duty": "陪聊", "group": "对话", "agent": t.member_agent["id"]})["id"]
        c(mine in served()["employeeGroups"][0]["employees"] and not people()[mine]["fixed"], "自己的人能放进「对话」组，不会因此变成固定的")

        ctx.api("POST", "/api/setup/employees", save("project-hub", name="小林", duty="管账本", prompt="先问清楚。", agent=t.member_agent["id"]))
        now = people()["project-hub"]
        c((now["name"], now["duty"], now["prompt"], now["agent"]) == ("小林", "管账本", "先问清楚。", t.member_agent["id"]) and now["fixed"], "名字、职责、指令和 Agent 都能改，改了还是固定的")
        for id_ in FIXED:
            for what, method, path, body in (("删除", "DELETE", f"/api/setup/employees/{id_}", None), ("归档", "POST", f"/api/employees/{id_}/archive", None),
                                             ("换分组", "POST", "/api/setup/employees", save(id_, group="产品研发"))):
                code, said = ctx.api_error(method, path, body)
                c(code == 400 and people()[id_]["name"] in said and ("固定在" if what == "换分组" else KEPT) in said, f"{id_} 不能{what}，写明原因（{code} {said.strip()[:90]}）")
        code, said = ctx.api_error("POST", "/api/employee-groups/rename", {"from": "对话", "to": "聊天"})
        c(code == 400 and "固定在最前面" in said, f"这一组不能改名（{said.strip()[:80]}）")
        c(all(people()[i]["group"] == "对话" and not people()[i].get("archived") for i in FIXED), "三位都还在原处")

        if ctx.app:
            in_app(ctx, c, mine)
        else:
            ctx.api("POST", f"/api/employees/{mine}/archive")
        ctx.api("DELETE", f"/api/setup/employees/{mine}")
        c(mine not in people(), "自己的人在这一组里也能归档和删除")
        ctx.api("POST", "/api/setup/employees", save("ma-huateng", group="对话"))
        ctx.api("POST", "/api/setup/employees", save("ma-huateng", group=""))
        ctx.api("POST", "/api/employees/ma-huateng/archive")
        ctx.api("DELETE", "/api/setup/employees/ma-huateng")
        c("ma-huateng" not in people(), "别的默认数字员工照样能归档和删除")


def in_app(ctx, c, mine):
    app = ctx.app
    st = app.until(lambda s: s["employeeGroups"] and s["employeeGroups"][0]["title"] == "对话", "应用读到分组", "reload", "size 1280x860", "appearance light", "open settings:employees", "employee project-hub", "shot employees-fixed")
    c(st["employeeGroups"][0]["fixed"], "应用：「对话」组在最上面")
    app.do("appearance dark", "size 820x700", "shot employees-fixed-dark", "appearance system", "size 1280x860")
    c(drawn(app.picture("employees-fixed")) and drawn(app.picture("employees-fixed-dark")), "应用：项目主控的设置，头部没有「归档」，分组只写着（employees-fixed.png、employees-fixed-dark.png）")
    for id_ in ("friend", "recruiter", "project-hub"):
        st = app.do(f"row-menu employee:{id_}")
        c(st["rightClicked"] == ["试聊", "导出为文件…"], f"应用：{id_} 的菜单里没有归档和删除（{st['rightClicked']}）")
    st = app.do(f"row-menu employee:{mine}")
    c(st["rightClicked"] == ["试聊", "归档", "导出为文件…", "", "删除…"], f"应用：同一组里自己的人照样有（{st['rightClicked']}）")
    app.do(f"row-menu employee:{mine} 归档")
    wait(lambda: next(e for e in ctx.api("GET", "/api/setup")["employees"] if e["id"] == mine).get("archived"), "应用里归档了自己的人", 30)
