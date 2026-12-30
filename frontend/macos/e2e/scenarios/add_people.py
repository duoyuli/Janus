"""The list that adds people to a team: by group, a whole group at once, and nobody of the built-in one."""

import json

from app import drawn
from lib import wait
from scenarios import scenario

GROUP = "产品小组"


@scenario("add-people", own=True, budget=90)
def add_people(ctx, c):
    """往队伍里加人：内置的「对话」分组整组不出现，搜索范围里也没有，服务端也拒绝；Agent 在最前，数字员工按分组一节一节列出，未分组在最后，没有「其余 N 位」；分组标题旁的「全选」把能用的都加进来，再点「取消全选」移掉，至少留一位，未分组没有「全选」；选一个人的列表里仍有「对话」分组的人；任务进行中负责人不会被移掉；浅色、深色、英文"""
    with ctx.private("add-people") as ctx:
        t = ctx.team("add-people", members=("m1", "m2", "loose"), script={"T1": ["ok"]})
        pid, agent = t.project["id"], t.agent()
        lead, m1, m2 = "add-people-lead", t.member("m1"), t.member("m2")
        # The lead's Agent is another than the members': unchecked, the lead could not work and would be passed over.
        ctx.api("POST", f"/api/agents/{t.lead_agent['id']}/check")
        wait(lambda: next(x["phase"] for x in ctx.api("GET", "/api/setup")["agents"] if x["id"] == t.lead_agent["id"]) == "ok", "负责人的 Agent 检查通过", 90)
        # Everyone can work, those of the built-in group too: nothing but their group keeps them out of a team.
        for id_, e in {e["id"]: e for e in ctx.api("GET", "/api/setup")["employees"]}.items():
            ctx.api("POST", "/api/setup/employees", {**{k: v for k, v in e.items() if k != "seedUpdates"}, "agent": e["agent"] or agent,
                                                     "group": GROUP if id_ in (lead, m1, m2) else e["group"]})
        off = ctx.api("POST", "/api/setup/employees", {"id": "add-people-off", "name": "add-people off", "duty": "还没绑定", "agent": "", "group": GROUP})["id"]
        setup = ctx.api("GET", "/api/setup?lang=zh")
        names = {e["id"]: e["name"] for e in setup["employees"]}
        fixed = [e for g in setup["employeeGroups"] if g["fixed"] for e in g["employees"]]
        rest = [g for g in setup["employeeGroups"] if not g["fixed"]]
        c(len(fixed) == 3 and not [e["name"] for e in setup["employees"] if e["unavailable"] and e["id"] != off], "除了没绑定的那位，都能用，包括内置的三位")
        c(rest[-1]["group"] == "" and GROUP in [g["group"] for g in rest], f"有内置分组、自己的分组和未分组（{[g['title'] for g in setup['employeeGroups']]}）")
        a = {"agent": agent}
        together = lambda who: {"project": pid, "text": "一起做", "who": {"team": {"lead": a, "seats": [a, {"employee": who}]}}}  # noqa: E731
        for who in fixed:
            code, why = ctx.api_error("POST", "/api/start?lang=zh", together(who))
            c(code == 400 and f"「{names[who]}」在「对话」分组里" in why and "不能加进队伍" in why, f"{names[who]} 不能进队伍，原因是它的分组（{code}：{why[:80]}）")
        other = ctx.run(ctx.api("POST", "/api/start", together(m1))["id"])
        c([m["employee"] for m in other.detail()["run"]["snapshot"]["members"]].count(m1) == 1, "同样的请求换成别的数字员工就能开始")
        # One still being set up answers 409 for a moment.
        wait(lambda: other.act_error("cancel")[0] == 200, "停下这个任务", 60)
        other.wait_status("cancelled")
        if not ctx.app:
            return

        app = ctx.app
        every, none = f"全选 {GROUP}", f"取消全选 {GROUP}"
        seats = lambda s: [x.get("employee") or x.get("agent") for x in (s["start"]["team"] or {}).get("seats", [])]  # noqa: E731
        app.do("reload", "size 1280x860", "close-sheet")
        start = f"start-who {json.dumps(a)}"
        st = app.until(lambda s: s["start"]["takesOthers"] and every in s["clickable"], "开始页的「拉人一起做」打开列表", f"open start:{pid}", start, "click 拉人一起做", show=lambda s: s["start"])
        listed = set(st["clickable"])
        c(not {names[x] for x in fixed} & listed, f"应用：列表里没有「对话」分组的人（{[names[x] for x in fixed]}）")
        can = {e["name"] for e in setup["employees"] if e["id"] not in fixed and not e["archived"] and not e["unavailable"]}
        rest = lambda s: next((x for x in s["clickable"] if x.startswith("其余 ")), None)  # noqa: E731
        c(len(can) > 6 and can <= listed and not rest(st), f"应用：别的人超过 6 位也都直接列出，没有「其余 N 位」（{len(can)} 位，没列出的：{sorted(can - listed)}）")
        c("全选 未分组" not in listed and "全选 Agent" not in listed, "应用：未分组和 Agent 没有「全选」")
        for look in ("light", "dark"):
            app.do(f"appearance {look}", f"shot add-people-{look}")
            c(drawn(app.picture(f"add-people-{look}")), f"应用：加人的列表画出来了（add-people-{look}.png）")
        app.do("appearance system")

        # The team's own list, on its button, once there is a team.
        team = f'start-who {json.dumps({"team": {"lead": a, "seats": [a, {"employee": m1, "clones": 2}]}})}'
        app.do("open inbox", f"open start:{pid}", team, "click 加人")
        st = app.until(lambda s: none in s["clickable"], "点「全选」，整组进来，按钮变成「取消全选」", f"click {every}", "shot add-people-all", show=lambda s: s["start"])
        c(seats(st)[:2] == [agent, m1] and set(seats(st)) == {agent, lead, m1, m2} and off not in seats(st), f"应用：没绑定 Agent 的跳过，也不挡「取消全选」（{seats(st)}）")
        c(st["start"]["team"]["lead"] == a and st["start"]["team"]["seats"][1].get("clones") == 2, "应用：负责人和已有的分身数不变")
        app.until(lambda s: s["start"]["who"] == a, "点「取消全选」，整组移掉，只剩原来那位", f"click {none}", show=lambda s: s["start"])

        only = f'start-who {json.dumps({"team": {"lead": {"employee": lead}, "seats": [{"employee": x} for x in (lead, m1, m2)]}})}'
        app.do("open inbox", f"open start:{pid}", only, "click 加人")
        app.until(lambda s: s["start"]["who"] == {"employee": lead}, "队伍全是这一组的人时，取消全选留下负责人", f"click {none}", show=lambda s: s["start"])

        # The list that picks one person is as it was: six first, and those of the built-in group in it.
        three = {names[x] for x in fixed}
        app.do("open inbox", f"project {pid}")
        st = app.until(rest, "选一个人的列表先列 6 位", "click 谁来整理项目记忆")
        app.until(lambda s: three <= set(s["clickable"]) and not rest(s), "点开「其余 N 位」，「对话」分组的三位都在", f"click {rest(st)}", "shot add-people-one",
                  show=lambda s: sorted(three - set(s["clickable"])))
        # The list is put away before its form, as a click beside it does: closed under it, the form and the list
        # stay on the driver's record of what is on screen, and the next list seems to have these people.
        app.do("click 谁来整理项目记忆")  # Once: a second click while it closes opens it again.
        app.until(lambda s: not three & set(s["clickable"]), "收起列表，名单里不再有这三位", show=lambda s: s["clickable"])
        app.until(lambda s: "保存" not in s["clickable"], "表单关掉了", "close-sheet", show=lambda s: s["clickable"])

        # A task under way: its lead stays, whatever is taken out.
        r = t.run("慢慢做")
        r.lead()
        app.until(lambda s: (s.get("run") or {}).get("id") == r.id and s["run"]["loaded"], "打开任务", f"open run:{r.id}")
        app.until(lambda s: "加人" in s["clickable"], "打开「加人或换人」", "crew", "shot add-people-task-crew")
        st = app.until(lambda s: none in s["clickable"], "「加人」打开列表", "click 加人", "shot add-people-task")
        c(not three & set(st["clickable"]) and three.isdisjoint(names[x] for x in (lead, m1, m2)), "应用：任务里加人也没有「对话」分组的人（add-people-task.png）")
        c(drawn(app.picture("add-people-task-crew")) and drawn(app.picture("add-people-task")), "应用：「加人或换人」和它的加人列表都画出来了（add-people-task-crew.png、add-people-task.png）")
        app.until(lambda s: every in s["clickable"], "取消全选", f"click {none}")
        # Someone new comes in: sent, the server has them, without the group taken out and under the same lead.
        new = next(e["id"] for e in setup["employees"] if e["group"] not in ("", GROUP) and e["id"] not in fixed and not e["archived"])
        app.do(f"click {names[new]}", "shot add-people-task-new", "click 加人", "shot add-people-task-changed")
        c(drawn(app.picture("add-people-task-changed")), "应用：移掉一组、加进一位以后的队伍画出来了（add-people-task-changed.png）")
        app.do("click 就这样改")
        changed = r.wait_event("run.crew_changed", timeout=30)["data"]
        joined, left = ([m["name"] for m in changed[k]] for k in ("joined", "left"))
        c(joined == [names[new]] and set(left) == {names[m1], names[m2]}, f"点「就这样改」，服务端记下{names[new]}加进来、移掉的一组离开，负责人没走（{joined}，{left}）")
        members = r.detail()["run"]["snapshot"]["members"]
        c([m["employee"] for m in members if m["lead"]] == [lead] and [m["employee"] for m in members].count(new) == 1, "服务端的队伍里多了他，负责人不变")
        app.until(lambda s: "就这样改" not in s["clickable"], "改好后弹层收起")
        app.do("crew", "shot add-people-task-after", "crew")
        c(drawn(app.picture("add-people-task-after")), "应用：再打开，队伍就是改过的（add-people-task-after.png）")
        app.do("open inbox")

        app.do("guide-language en", f"open start:{pid}", start, "click Bring People In", "shot add-people-en")
        c(drawn(app.picture("add-people-en")), "应用：英文的列表画出来了（add-people-en.png）")
        app.do("guide-language zh-Hans")
