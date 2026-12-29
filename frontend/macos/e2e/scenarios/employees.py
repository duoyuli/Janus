"""Digital employees by group, exported as employee files, and 招聘顾问 proposing a team in a chat."""

import json
import os

from app import drawn
from lib import wait
from scenarios import scenario

def employee(ctx, **fields):
    """Save a digital employee as the editor does; returns it."""
    body = dict({"name": "", "duty": "", "group": "", "prompt": "", "agent": "", "model": "", "effort": "",
                 "session": {}, "lead": False, "proposeEmployees": False,
                 "canDispatch": False}, **fields)
    return ctx.api("POST", "/api/setup/employees", body)


def history(ctx, c, t):
    """Every save keeps a version: changed twice and put back to the first, the history and each
    version's changes drawn as the server words them, and a chat records the version it used."""
    fields = {"name": "审校", "duty": "审稿", "prompt": "逐段读。\n标出错字。", "agent": t.member_agent["id"]}
    eid = employee(ctx, **fields)["id"]
    employee(ctx, **dict(fields, id=eid, prompt="逐段读。\n标出错字和病句。"))
    employee(ctx, **dict(fields, id=eid, duty="审稿和校对", prompt="逐段读。\n标出错字和病句。"))
    employee(ctx, **dict(fields, id=eid, duty="审稿和校对", prompt="逐段读。\n标出错字和病句。"))

    def served():
        return ctx.api("GET", f"/api/employees/{eid}/history")["versions"]
    listed = served()
    c([(v["version"], v["by"], v["current"]) for v in listed] == [(3, "你", True), (2, "你", False), (1, "你", False)],
      f"改了两次留下三版，内容没变的保存不另记一版（{[(v['version'], v['by']) for v in listed]}）")
    c(listed[0]["changed"] == "改了：职责" and listed[1]["changed"] == "改了：指令",
      f"每一版写明改了哪些项（{listed[0]['changed']}；{listed[1]['changed']}）")
    two = ctx.api("GET", f"/api/employees/{eid}/history/2")
    c([(l["change"], l["text"]) for l in two["prompt"]] == [("same", "逐段读。"), ("removed", "标出错字。"), ("added", "标出错字和病句。")]
      and two["fields"] == [], "第 2 版和上一版比：指令按行对比，别的项没变")
    three = ctx.api("GET", f"/api/employees/{eid}/history/3")
    c([(f["label"], f["before"], f["after"]) for f in three["fields"]] == [("职责", "审稿", "审稿和校对")] and three["prompt"] == [],
      f"第 3 版和上一版比：职责改前改后（{three['fields']}）")

    if ctx.app:
        st = ctx.app.until(lambda s: s.get("employeeHistory") and s["employeeHistory"]["versions"] == listed,
                           "应用：历史版本的列表和服务端写的一样", "reload", "open settings:employees", f"employee {eid}", "employee-history")
        ctx.app.do("shot employee-history")
        c(drawn(ctx.app.picture("employee-history")), "应用：历史版本画出来了（employee-history.png）")
        st = ctx.app.do("employee-version 2", "shot employee-history-version")
        c(st["employeeHistory"]["opened"] == two and drawn(ctx.app.picture("employee-history-version")),
          "应用：打开第 2 版，指令的逐行对比和服务端写的一样（employee-history-version.png）")
        st = ctx.app.do("employee-version list")
        c(st["employeeHistory"]["opened"] is None and st["employeeHistory"]["versions"] == listed, "应用：从一版回到全部版本")
        st = ctx.app.do("employee-version 1", "employee-restore 1")
        edit = st["employeeEdit"] or {}
        c(st.get("employeeHistory") is None and st.get("toast") == "已恢复到第 1 版" and edit.get("id") == eid
          and (edit["draft"]["duty"], edit["dirty"]) == ("审稿", False),
          f"应用：恢复到第 1 版后留在编辑页，填着恢复的内容，提示已恢复（{st.get('toast')}）")
    else:
        ctx.api("POST", f"/api/employees/{eid}/history/1/restore")
    now = next(r for r in ctx.api("GET", "/api/setup")["employees"] if r["id"] == eid)
    c(now["duty"] == "审稿" and now["prompt"] == fields["prompt"], "恢复后职责和指令回到第 1 版")
    listed = served()
    c([(v["version"], v["by"]) for v in listed][:2] == [(4, "你恢复了第 1 版"), (3, "你")], "恢复记成新的第 4 版，算在你名下")
    if ctx.app:
        ctx.app.until(lambda s: s.get("employeeHistory") and s["employeeHistory"]["versions"] == listed,
                      "应用：再打开历史，最新一版是恢复的第 4 版", f"employee {eid}", "employee-history")
        ctx.app.do("close-sheet")

    # A chat with it records the version it was started on, and shows it on the member's card.
    chat = ctx.open_chat(eid, opened=False).id
    members = wait(lambda: ctx.api("GET", ctx.at(chat))["run"]["snapshot"].get("members"), "对话的成员准备好", 30)
    c([m["employeeVersion"] for m in members] == [4], "对话的成员记下用的是第 4 版")
    view = ctx.api("GET", f"{ctx.at(chat)}/view")
    c([m.get("version") for m in view["members"]] == ["数字员工第 4 版"], f"成员信息写明数字员工第 4 版（{[m.get('version') for m in view['members']]}）")
    ctx.ui(c, chat, lambda r, s: [m["version"] for m in r["members"]] == ["数字员工第 4 版"], "对话的成员卡片写明数字员工第 4 版")
    ctx.api("DELETE", ctx.at(chat))


@scenario("employees", budget=40)
def employees(ctx, c):
    """数字员工按分组列出：默认数字员工各在自己的组；整组改名和换 Agent、导出成文件；招聘顾问在对话里用工具交出团队，用户在对话里勾选后创建，从开始页去找的一键加进刚才的队伍，或者不要这一批"""
    t = ctx.team("employees", members=("m1",))
    setup = {r["id"]: r for r in ctx.api("GET", "/api/setup")["employees"]}
    groups = {rid: setup[rid]["group"] for rid in ("zhang-yiming", "lei-jun", "friend", "recruiter", t.member("m1"))}
    c(groups == {"zhang-yiming": "产品研发", "lei-jun": "产品研发", "friend": "对话", "recruiter": "对话", t.member("m1"): ""},
      f"默认数字员工各在自己的组，自己建的不分组（{groups}）")

    # Two of the person's own in a group, saved as the editor saves them.
    counsel = employee(ctx, name="法务顾问", duty="审合同、找风险条款", group="律所", lead=True,
                       prompt="逐条读合同，标出风险。", agent=t.member_agent["id"])
    paralegal = employee(ctx, name="律师管家", duty="整理案卷和证据目录", group="律所", prompt="整理材料，列出缺什么。",
                         agent=t.member_agent["id"])
    made = {"法务顾问": counsel, "律师管家": paralegal}

    # Export writes one Markdown file per employee: its name, duty, group and whether it leads, then its instructions.
    status, body, _ = ctx.api("GET", f"/api/employees/{counsel['id']}/file", raw=True)
    text = body.decode()
    c(status == 200 and text.startswith("---\n") and text.split("\n---\n")[0].splitlines()[1:]
      == ['name: "法务顾问"', 'duty: "审合同、找风险条款"', 'group: "律所"', "lead: true"] and text.rstrip().endswith("逐条读合同，标出风险。"),
      f"导出的文件只有名字、职责、分组、负责人和指令，没有 Agent 设置（{text.splitlines()[:7]}）")
    status, body, _ = ctx.api("GET", f"/api/employees/{paralegal['id']}/file", raw=True)
    c(status == 200 and "lead" not in body.decode().split("\n---\n")[0], "不是负责人的，文件里不写这一项")

    # A group renamed and put on another agent, as its menu does.
    if ctx.app:
        ctx.app.do("group-rename 律所|律所团队", f"group-bind 律所团队|{t.lead_agent['id']}")
    else:
        ctx.api("POST", "/api/employee-groups/rename", {"from": "律所", "to": "律所团队"})
        ctx.api("POST", "/api/employee-groups/bind", {"group": "律所团队", "agent": t.lead_agent["id"]})
    now = {r["id"]: r for r in ctx.api("GET", "/api/setup")["employees"]}
    c(all(now[r["id"]]["group"] == "律所团队" and now[r["id"]]["agent"] == t.lead_agent["id"] for r in made.values()),
      "整组改名、整组改用另一个 Agent")
    code, _ = ctx.api_error("POST", "/api/employee-groups/bind", {"group": "律所团队", "agent": "no-such-agent"})
    c(code == 400, f"不存在的 Agent 不能整组绑定（{code}）")
    if ctx.app:
        st = ctx.app.until(lambda s: any(g["group"] == "律所团队" for g in s["employeeGroups"]), "应用读到改名后的分组", "reload", "open settings:employees", "shot settings-employee-groups")
        # Other scenarios add employees meanwhile: each one the app lists sits in its server-side group.
        served = {r["id"]: r["group"] for r in ctx.api("GET", "/api/setup")["employees"]}
        listed = [(g["group"], rid) for g in st["employeeGroups"] for rid in g["employees"]]
        c(all(served.get(rid, g) == g for g, rid in listed) and st["employeeGroups"][-1]["group"] == ""
          and {rid for g, rid in listed if g == "律所团队"} == {r["id"] for r in made.values()},
          "应用：数字员工按分组列出，每人所在的组和服务一致，未分组排在最后")
        c(drawn(ctx.app.picture("settings-employee-groups")), "应用：按分组列出的数字员工画出来了（settings-employee-groups.png）")
        ctx.app.do("close-sheet")

    history(ctx, c, t)

    # 招聘顾问: a chat whose agent proposes the team it designed, which the person creates from the chat.
    recruiter = setup["recruiter"]
    c(recruiter["proposeEmployees"] is True and not any(r["proposeEmployees"] for r in ctx.api("GET", "/api/setup")["employees"] if r["id"] != "recruiter"),
      "只有招聘顾问可以在对话里提议数字员工")
    c([r["id"] for r in ctx.api("GET", "/api/setup")["employees"] if r["canDispatch"]] == ["liaison"], "只有接口人可以派活")
    ctx.api("POST", "/api/setup/employees", dict({k: v for k, v in recruiter.items() if k != "seedUpdates"}, agent=t.member_agent["id"]))
    team = [{"name": "店铺负责人", "duty": "统筹店铺运营", "group": "电商运营", "lead": True, "instructions": "你负责店铺运营。"},
            {"name": "文案", "duty": "写商品详情和活动文案", "group": "电商运营", "instructions": "你写文案。"},
            {"name": "客服", "duty": "回答买家的问题", "group": "电商运营", "instructions": "你做客服。"}]
    with open(os.path.join(t.fake.dir, "team.json"), "w") as f:
        json.dump(team, f, ensure_ascii=False)
    if ctx.app:
        # Adding someone by hand offers 招聘顾问 instead; editing someone does not.
        # The page behind the sheet comes first: it shows someone too.
        ctx.app.do("open settings:employees", "employee new")
        st = ctx.app.do("shot employee-editor-new")
        c(st["employeeEdit"]["offersRecruiter"] is True and drawn(ctx.app.picture("employee-editor-new")),
          "应用：新建数字员工的表单里有去找招聘顾问的入口（employee-editor-new.png）")
        st = ctx.app.do("close-sheet", f"employee {counsel['id']}")
        c(st["employeeEdit"]["offersRecruiter"] is False, "应用：编辑已有的数字员工时不提示招聘顾问")
        ctx.app.do("close-sheet")
        # A chat starts only on an agent that passed its check, as in Settings.
        ctx.api("POST", f"/api/agents/{t.member_agent['id']}/check")
        wait(lambda: {x["id"]: x["phase"] for x in ctx.api("GET", "/api/setup")["agents"]}.get(t.member_agent["id"]) == "ok", "Agent 检查通过", 90)
        # From the start page, where nobody in the list suits: what was written goes along.
        ctx.app.until(lambda s: (s["start"]["team"] or {}).get("seats"), "开始页选好项目和队伍", "reload", f"open start:{t.project['id']}",
                      f'start-who {json.dumps({"preset": t.preset["id"]})}', "start-text 开一家网店", show=lambda s: s["start"])
        st = ctx.app.until(lambda s: (s.get("run") or {}).get("chat"), "应用打开和招聘顾问的对话", "recruiter-chat")
        chat = st["run"]["id"]
        c("开一家网店" in st["run"]["drafts"].get("member:lead", ""), f"应用：开始页写的目标带进输入框，等用户发出（{st['run']['drafts']}）")
    else:
        chat = ctx.open_chat("recruiter", opened=False).id
    c([m["employee"] for m in ctx.api("GET", ctx.at(chat))["run"]["snapshot"]["members"]] == ["recruiter"], "对话的数字员工是招聘顾问")
    ctx.wait_open(chat, "招聘顾问的会话打开")
    ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "message", "member": "lead", "text": "开一家网店 [team]"})
    proposal = wait(lambda: ctx.api("GET", f"/api/chats/{chat}/proposal"), "招聘顾问用工具交出三位数字员工", 60)
    c([r["name"] for r in proposal["employees"]] == ["店铺负责人", "文案", "客服"] and [r["n"] for r in proposal["employees"]] == ["1", "2", "3"],
      "服务端记下这一批，按顺序编号")
    c(not any(r["group"] == "电商运营" for r in ctx.api("GET", "/api/setup")["employees"]), "用户确认之前一个也没有创建")
    def card():
        """The proposal's card in the conversation, as the server words it."""
        return ctx.api("GET", f"{ctx.at(chat)}/view?session=member:lead")["lines"][str(proposal["proposal"])]

    def drawn_card(r):
        return next((p for p in r.get("proposals", []) if p["proposal"] == proposal["proposal"]), None)

    served = card()
    c(served["kind"] == "proposal" and served["state"] == "open" and [x["name"] for x in served["employees"]] == ["店铺负责人", "文案", "客服"],
      f"提议是对话里的一张卡片，还没处理（{served['title']}）")
    # The person changes the shop's lead before creating it: a new name and other instructions.
    edited = {"name": "店长", "prompt": "你是店长，负责店铺运营。"}
    if ctx.app:
        st = ctx.ui(c, chat, lambda r, s: (lambda p: p is not None and p["state"] == "open" and p["employees"] == ["店铺负责人", "文案", "客服"]
                                           and p["title"] == served["title"])(drawn_card(r)),
                    "提议画在对话里，卡片列出服务端给的这一批：店铺负责人、文案、客服", pages=("density detail",))
        if st:
            ctx.app.do(f"shot {chat}-proposal-card")
            c(drawn(ctx.app.picture(f"{chat}-proposal-card")), f"应用：对话里的提议卡片画出来了（{chat}-proposal-card.png）")
        st = ctx.app.do("proposal-edit 1", f"proposal-set 1 name {edited['name']}", f"proposal-set 1 prompt {edited['prompt']}",
                        f"proposal-agent {t.member_agent['id']}", "proposal-toggle 3", "shot proposal-sheet")
        sheet = st["proposalSheet"]
        c(sheet["chat"] == chat and sheet["focus"] == "1" and [r["name"] for r in sheet["employees"]] == ["店铺负责人", "文案", "客服"]
          and sheet["picked"] == ["1", "2"], "应用：点卡片上的店铺负责人，确认表单打开在它上面；去掉客服后勾选两位")
        mine = sheet["edits"].get("1", {})
        c(mine.get("name") == edited["name"] and mine.get("prompt") == edited["prompt"] and mine.get("group") == "电商运营" and mine.get("lead") is True,
          f"应用：改了名字和指令，分组和负责人照旧（{mine}）")
        groups = ctx.api("GET", f"/api/chats/{chat}/proposal?lang=zh")["groups"]
        c(sheet["groups"] == [{"title": g["title"], "employees": g["employees"]} for g in groups],
          "应用：确认表单按服务端给的分组列出")
        c(drawn(ctx.app.picture("proposal-sheet")), "应用：确认表单画出来了（proposal-sheet.png）")
        # Closed and opened again on the same proposal, the changes are still there.
        st = ctx.app.do("close-sheet", "proposal-open")
        c((st["proposalSheet"] or {}).get("edits", {}).get("1", {}).get("name") == edited["name"] and st["proposalSheet"]["picked"] == ["1", "2"],
          "应用：关掉表单再打开，改过的和勾选的都还在")
        ctx.app.do("proposal-create")
        st = ctx.ui(c, chat, lambda r, s: (drawn_card(r) or {}).get("state") == "created" and s.get("proposalSheet") is None,
                    "创建后卡片留在对话里，写明创建了谁，表单关闭")
        if st:
            after = card()
            mine = drawn_card(st["run"])
            c(mine["status"] == after["status"] and mine["created"] == [x["name"] for x in after["created"]] and "店长" in mine["status"],
              f"应用：卡片的结果和服务端一致（{mine['status']}）")
            ctx.app.do(f"shot {chat}-proposal-created")
            c(drawn(ctx.app.picture(f"{chat}-proposal-created")), f"应用：创建后的卡片画出来了（{chat}-proposal-created.png）")
            ids = {x["id"] for x in after["created"]}
            st = ctx.app.until(lambda s: ids <= {x.get("employee") for x in s["start"]["team"]["seats"]}, "从卡片把创建的人加进刚才的队伍，回到开始页",
                               "proposal-join", "shot start-joined", show=lambda s: s["start"])
            c(st["start"]["project"] == t.project["id"] and t.member("m1") in {x.get("employee") for x in st["start"]["team"]["seats"]}
              and st["start"]["text"] == "开一家网店", "应用：原来的项目、队伍和写的目标都还在（start-joined.png）")
    else:
        lead = next(r for r in proposal["employees"] if r["n"] == "1")
        change = {k: lead[k] for k in ("name", "duty", "group", "lead", "prompt")} | edited
        ctx.api("POST", f"/api/chats/{chat}/proposal",
                {"proposal": proposal["proposal"], "picks": ["1", "2"], "edits": {"1": change}, "agent": t.member_agent["id"]})
    made = [e for e in ctx.api("GET", ctx.at(chat))["events"] if e["type"] == "employees.created"]
    c(len(made) == 1 and made[0]["data"]["edited"] == ["1"], "服务端记下用户改过哪一位")
    c(card()["state"] == "created", "对话里的卡片写明已经创建")
    shop = [r for r in ctx.api("GET", "/api/setup")["employees"] if r["group"] == "电商运营"]
    c(sorted(r["name"] for r in shop) == ["店长", "文案"], "勾选的两位成为「电商运营」组，没勾选的客服没有创建")
    c(next(r for r in shop if r["name"] == "店长")["prompt"] == edited["prompt"], "店铺负责人按改过的名字和指令创建")
    c(all(r["agent"] == t.member_agent["id"] and not r["proposeEmployees"] for r in shop) and any(r["lead"] for r in shop),
      "创建的人用选定的 Agent，负责人保留，没有提议数字员工的能力")
    code, text = ctx.api_error("POST", f"/api/chats/{chat}/proposal", {"proposal": proposal["proposal"], "picks": ["3"], "agent": t.member_agent["id"]})
    c(code == 400 and "已经处理过" in text, "同一批不能再创建一次")
    # 招聘顾问 also changes someone it made: 文案 writes live-stream scripts too, and a new 主播 joins.
    copy = next(r for r in shop if r["name"] == "文案")
    with open(os.path.join(t.fake.dir, "team.json"), "w") as f:
        json.dump([{"name": "主播", "duty": "按脚本直播带货", "group": "电商运营", "instructions": "你做直播。"},
                   {"id": copy["id"], "duty": "写商品详情、活动文案和直播脚本"}], f, ensure_ascii=False)
    ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "message", "member": "lead", "text": "再加个主播，文案也写直播脚本 [team]"})
    proposal = wait(lambda: ctx.api("GET", f"/api/chats/{chat}/proposal?lang=zh"), "招聘顾问交出一位新人和一处修改", 60)
    change = proposal["employees"][1]["change"]
    c([r["name"] for r in proposal["employees"]] == ["主播", "文案"] and proposal["employees"][0]["change"] is None
      and change["id"] == copy["id"] and change["summary"] == "改动：职责" and proposal["employees"][1]["prompt"] == copy["prompt"],
      f"修改写明改的是哪一位、改了什么，没写的项保持原样（{change['summary']}）")
    served = card()
    c(served["title"] == "提议了 1 位新的数字员工，修改 1 位" and [x["change"] for x in served["employees"]] == [False, True],
      f"卡片写明一位新人、一处修改（{served['title']}）")
    if ctx.app:
        st = ctx.ui(c, chat, lambda r, s: (lambda p: p is not None and p["state"] == "open" and p["changes"] == ["文案"]
                                           and p["title"] == served["title"])(drawn_card(r)),
                    "卡片画出这一批，标出文案是修改")
        st = ctx.app.do("proposal-open", f"proposal-agent {t.member_agent['id']}", "shot proposal-sheet-change")
        sheet = st["proposalSheet"]
        c(sheet["picked"] == ["1", "2"] and [r["change"] for r in sheet["employees"]] == [None, change["summary"]],
          "应用：确认表单里两位都勾选，修改写着服务端给的改动")
        c(drawn(ctx.app.picture("proposal-sheet-change")), "应用：有修改的确认表单画出来了（proposal-sheet-change.png）")
        ctx.app.do("proposal-create")
        st = ctx.ui(c, chat, lambda r, s: (drawn_card(r) or {}).get("state") == "created" and s.get("proposalSheet") is None,
                    "保存后卡片写明创建了谁、修改了谁")
        if st:
            c(drawn_card(st["run"])["updated"] == ["文案"] and drawn_card(st["run"])["status"] == card()["status"],
              f"应用：卡片的结果和服务端一致（{card()['status']}）")
    else:
        ctx.api("POST", f"/api/chats/{chat}/proposal", {"proposal": proposal["proposal"], "picks": ["1", "2"], "agent": t.member_agent["id"]})
    c(card()["status"] == "已创建 1 位：主播；已修改 1 位：文案", f"对话里的卡片写明创建了主播、修改了文案（{card()['status']}）")
    after = {r["id"]: r for r in ctx.api("GET", "/api/setup")["employees"]}
    mine = after[copy["id"]]
    c(mine["duty"] == "写商品详情、活动文案和直播脚本" and mine["name"] == "文案" and mine["prompt"] == copy["prompt"]
      and mine["agent"] == copy["agent"], "文案原地改了职责，名字、指令和 Agent 照旧")
    c(sum(r["name"] == "文案" for r in after.values()) == 1 and any(r["name"] == "主播" for r in after.values()),
      "修改没有多出一位文案，主播创建了")
    # A batch the person declines (「不用了」): the card says so, nobody is made, and it can't be created afterwards.
    with open(os.path.join(t.fake.dir, "team.json"), "w") as f:
        json.dump([{"name": "美工", "duty": "做商品主图", "group": "电商运营", "instructions": "你做图。"}],
                  f, ensure_ascii=False)
    ctx.api("POST", f"{ctx.at(chat)}/actions", {"type": "message", "member": "lead", "text": "再招个美工 [team]"})
    proposal = wait(lambda: ctx.api("GET", f"/api/chats/{chat}/proposal"), "招聘顾问再交一位美工", 60)
    if ctx.app:
        ctx.ui(c, chat, lambda r, s: (drawn_card(r) or {}).get("state") == "open", "美工这一批画在对话里，还没处理")
        ctx.app.do("proposal-decline")
        st = ctx.ui(c, chat, lambda r, s: (drawn_card(r) or {}).get("state") == "declined", "点「不用了」后卡片写明没有要这一批")
        c(drawn_card(st["run"])["status"] == card()["status"], f"应用：不要的卡片和服务端写的一样（{card()['status']}）")
    else:
        ctx.api("POST", f"/api/chats/{chat}/proposal/decline", {"proposal": proposal["proposal"]})
    declined = [e for e in ctx.api("GET", ctx.at(chat))["events"] if e["type"] == "employees.declined"]
    c(card()["state"] == "declined" and len(declined) == 1 and ctx.api("GET", f"/api/chats/{chat}/proposal") is None,
      "服务端记下不要这一批（employees.declined），卡片写明没有要，没有待处理的提议")
    c(not any(r["name"] == "美工" for r in ctx.api("GET", "/api/setup")["employees"]), "不要的这一批一个也没有创建")
    code, text = ctx.api_error("POST", f"/api/chats/{chat}/proposal", {"proposal": proposal["proposal"], "picks": ["1"], "agent": t.member_agent["id"]})
    c(code == 400 and not any(r["name"] == "美工" for r in ctx.api("GET", "/api/setup")["employees"]),
      f"不要之后再创建这一批被拒绝（{code} {text.strip()[:40]}）")

    # A chat with someone who may not propose has no such tool.
    other = ctx.open_chat(t.member("m1"), what="别的数字员工的对话打开").id
    ctx.api("POST", f"{ctx.at(other)}/actions", {"type": "message", "member": "lead", "text": "也开一家网店 [team]"})
    wait(lambda: [e for e in ctx.api("GET", ctx.at(other))["events"] if e["type"] == "member.message"], "它回复了", 60)
    c(ctx.api("GET", f"/api/chats/{other}/proposal") is None, "不能提议数字员工的对话交不出这一批")


@scenario("employees-delete", app=True)
def employees_delete(ctx, c):
    """应用里从名单一行的菜单删除：没选中的数字员工删掉后选中不变；还在预设里的直接说明在哪里用；正被项目使用的预设能删"""
    t = ctx.team("employees-delete", members=("m1",))
    shown = t.member("m1")
    temp = employee(ctx, name="临时工", duty="帮几天忙", agent=t.member_agent["id"])["id"]
    squad = ctx.api("POST", "/api/setup/presets", {"name": "要删的小队", "lead": t.preset["lead"], "seats": t.preset["seats"]})
    shop = ctx.api("POST", "/api/setup/projects", {"name": "用着小队的项目", "path": ctx.path("employees-delete-squad"), "who": {"preset": squad["id"]}, "readCommits": False})

    def served(kind):
        return {x["id"]: x for x in ctx.api("GET", "/api/setup?lang=zh")[kind]}

    def shows(s):
        return (s.get("employeeEdit") or {}).get("id") == shown
    items = ["试聊", "归档", "导出为文件…", "", "删除…"]
    ctx.app.until(lambda s: shows(s) and s["rightClicked"] == items, f"应用：数字员工一行的菜单是 {items}",
                  "reload", "open settings:employees", f"employee {shown}", f"row-menu employee:{temp}")
    # Once, not until it is done: `answer` forgets what was asked, and the row is soon gone.
    ctx.app.do("answer yes", f"row-menu employee:{temp} 删除…")
    st = ctx.app.until(lambda s: "已删除 临时工" in s["toasts"], "应用：从一行的菜单删掉没选中的数字员工")
    c("临时工" in st["asked"]["title"] and temp not in served("employees") and shows(st), f"应用：先确认再删，选中的还是原来那位（{st['asked']}）")

    # One the presets still have: where, at once, and the way there; nobody is asked to confirm.
    # That card alone, by the server's title, which names the employee: the app is shared, and another
    # scenario's card can still be there or come in after it.
    member = shown
    why = served("employees")[member]["inUse"]
    card = lambda s: next((p for p in s["problems"] if p["title"] == why["title"]), None)  # noqa: E731
    st = ctx.app.until(card, "应用：删还在预设里的人，直接说明还在哪里用", "answer yes", f"row-menu employee:{member} 删除…", "shot employee-in-use")
    said = card(st)
    c((said["title"], said["fix"]) == (why["title"], why["fix"]) and t.preset["name"] in said["fix"] and not st["asked"] and shows(st),
      f"应用：原因和服务端写的一样，没有弹出确认框（{said['title']} {said['fix']}）")
    c(drawn(ctx.app.picture("employee-in-use")), "应用：还在哪里用画出来了（employee-in-use.png）")
    way = why["actions"][0]
    c(way["label"] in [a["label"] for a in said["actions"]], f"应用：这张卡片上有「{way['label']}」")
    st = ctx.app.until(lambda s: s["sheet"] == f"preset:{way['to']['item']}", f"应用：点「{way['label']}」打开那个预设的表单", f"click {way['label']}")
    c(card(st) is None and member in served("employees"), "应用：去了那里，说明就收起，人还在")
    ctx.app.do("close-sheet")

    st = ctx.app.do("open settings:presets", f"row-menu preset:{squad['id']}")
    c(st["rightClicked"] == ["修改…", "用它开始", "", "删除…"], f"应用：团队预设一行的菜单（{st['rightClicked']}）")
    ctx.app.do("answer yes", f"row-menu preset:{squad['id']} 删除…")
    st = ctx.app.until(lambda s: all(p["id"] != squad["id"] for p in s["presets"]), "应用：从一行的菜单删掉正被项目使用的预设")
    c("「用着小队的项目」" in st["asked"]["text"], f"应用：确认框写明谁在用它（{st['asked']}）")
    kept = served("projects")[shop["id"]]["who"]
    c(squad["id"] not in served("presets") and kept == {"team": {"lead": t.preset["lead"], "seats": t.preset["seats"]}}, f"项目改成直接记下这几个人（{kept}）")
    ctx.api("DELETE", f"/api/setup/projects/{shop['id']}")
