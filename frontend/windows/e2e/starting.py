"""The start page: a team put together for this once, and what is in the way."""

import json

from app import drawn
from lib import wait
from scenarios import fits, leave, scenario
from teaming import served, team

GOAL = "做一个账本，能导出"
LIN, HAN, SU, QIN = ({"employee": f"ledger-{x}"} for x in ("lead", "han", "su", "qin"))
GATHER = "临时拉一支队伍"


def crew(state):
    """The team the page holds: who leads it and everyone in it; None for one person."""
    now = (state["start"]["who"] or {}).get("team")
    return now and (now["lead"], {s.get("employee") or s["agent"]: s for s in now["seats"]})


def picking(state):
    """The list of people is open, and the one with the teams over them is not."""
    return "找人" in [f["name"] for f in state["fields"]] and GATHER not in state["clickable"]


@scenario("start-team")
def start_team(ctx, c):
    """开始页临时拉队伍：不选人关掉仍是一个人；没人能带队时不能开始；换负责人、开分身、写分工；去别的页再回来，写的话和队伍都在；开始后任务里就是这些人；改过的预设能还原；有事挡着时按钮打开对应的设置页；临时对话没有团队"""
    t = team(ctx, {})
    ctx.api("POST", "/api/setup/employees", {"id": QIN["employee"], "name": "秦越", "duty": "拆任务", "agent": t.lead_agent["id"], "lead": True})
    # An Agent nobody checked, and someone on it.
    ctx.api("POST", "/api/setup/agents", {"id": "unchecked", "name": "没检查过的", "kind": "claude", "auth": "apikey", "envText": "export ANTHROPIC_AUTH_TOKEN=e2e-token"})
    ctx.api("POST", "/api/setup/employees", {"id": "ledger-new", "name": "新来的", "duty": "写文档", "agent": "unchecked"})
    app = ctx.open()
    app.ready()
    app.do("appearance light", "size 1100x720", "open start:ledger")
    usual = next(p for p in ctx.api("GET", "/api/setup")["projects"] if p["id"] == "ledger")["who"]
    app.until(lambda s: "agent" in usual and s["start"]["who"] == usual, "没换人时交给项目的 Agent", show=lambda s: s["start"])
    app.do(f"start-who {json.dumps(HAN)}")
    st = app.until(lambda s: s["start"]["who"] == HAN and "拉人一起做" in s["clickable"], "这一次换成韩松", show=lambda s: s["start"])
    c("韩松一个人做，你们直接对话。" in st["texts"] and "移除韩松" not in st["clickable"], "一个人做时写明是对话，旁边能拉人")
    st = app.do(f"type {GOAL}")
    c(st["start"]["text"] == GOAL and st["start"]["hindrance"] is None, "写下目标")

    app.do("click 谁来做：韩松", f"click {GATHER}")
    app.until(picking, "选人的列表自己打开", show=lambda s: s["clickable"])
    st = app.do("key escape")
    c(st["start"]["who"] == HAN and "开始" in st["clickable"], "不选人就关掉，仍是韩松一个人，能开始")
    c(st["focused"] == "拉人一起做", f"键盘回到列表下面的按钮（「{st['focused']}」）")

    app.do("click 谁来做：韩松", f"click {GATHER}")
    app.until(picking, "列表又打开了")
    st = app.do("fill 找人 韩松", "click 韩松")
    c(st["start"]["who"] == HAN, "最后一个人去不掉")
    st = app.do("fill 找人 苏禾", "click 苏禾")
    c("找人" in [f["name"] for f in st["fields"]] and {"移除韩松", "移除苏禾"} <= set(st["clickable"]) and "谁来做：临时队伍" in st["clickable"], "加了苏禾，成了临时队伍，列表还开着")
    c(st["start"]["hindrance"] == "队伍里要有一位能当负责人的" and "队伍里要有一位能当负责人的。" in st["texts"] and not {"开始", "设为负责人", "存为预设"} & set(st["clickable"]), "两位都不能带队：写明原因，不能开始")
    c(app.do("key escape")["focused"] == "加人", "关掉后键盘在「加人」，不因为换了队伍回到页首")
    st = app.do("start-go")
    c(st["screen"] == "start:ledger" and st["start"]["text"] == GOAL, "硬要开始也不会发出去，写的话还在")
    app.do("shot start-no-lead")

    st = app.do("click 加人", "fill 找人 秦越", "click 秦越", "fill 找人 林舟", "click 林舟", "fill 找人 ", "shot-screen start-gather", "appearance dark", "shot-screen start-gather-dark", "appearance light", "key escape")
    c(crew(st)[0] == QIN and "负责人" in st["texts"] and st["start"]["hindrance"] is None, f"先来的能带队的秦越当负责人（{crew(st)[0]}）")
    st = app.do("click 设为负责人")
    c(crew(st)[0] == LIN and len(crew(st)[1]) == 4, "换成林舟当负责人，四个人都在")
    st = app.do("click 移除林舟")
    c(crew(st)[0] == QIN, "移除负责人，秦越接上")
    st = app.do("click 加人", "fill 找人 林舟", "click 林舟", "key escape", "click 设为负责人", "click 移除秦越")
    c(crew(st)[0] == LIN and set(crew(st)[1]) == {x["employee"] for x in (LIN, HAN, SU)}, "林舟带韩松和苏禾")

    st = app.do("click 苏禾加一个分身", "click 加人", f"fill 找人 {t.member_agent['name']}", f"click {t.member_agent['name']}", "key escape", f"fill {t.member_agent['name']} 这次负责什么 对账")
    seats = crew(st)[1]
    c(seats[SU["employee"]].get("clones") == 2 and "×2" in st["texts"] and seats[t.member_agent["id"]].get("job") == "对账", f"苏禾两个分身，Agent 这次负责对账（{seats}）")
    before = st["start"]["who"]
    app.do("open inbox")
    app.until(lambda s: s["screen"] == "inbox", "去了收件箱")
    app.do("open start:ledger")
    st = app.until(lambda s: "移除苏禾" in s["clickable"], "回到开始页")
    c(st["start"]["text"] == GOAL and st["start"]["who"] == before and "对账" in [f.get("text") for f in st["fields"]], "写的话、队伍和分工都还在")
    app.do("shot start-team", "appearance dark", "shot start-team-dark", "appearance light")
    c(all(drawn(app.picture(p)) for p in ("start-no-lead", "start-gather", "start-gather-dark", "start-team", "start-team-dark")), "没有负责人、选人的列表、拼好的队伍，浅色和深色（start-no-lead.png、start-gather.png、start-gather-dark.png、start-team.png、start-team-dark.png）")
    fits(app, c, "有队伍的开始页")

    app.do("click 开始")
    st = app.until(lambda s: s["screen"].startswith("run:") and (s["run"] or {}).get("members"), "任务打开了", show=lambda s: [s["screen"], s["problems"]])
    run = st["run"]["id"]
    members = wait(lambda: ctx.run(run).detail()["run"]["snapshot"].get("members"), "服务端有成员", 30)
    lead = [m for m in members if m["lead"]]
    c([m.get("employee") for m in lead] == [LIN["employee"]] and sum(m.get("employee") == SU["employee"] for m in members) == 2 and len(members) == 5, f"任务由林舟带，苏禾有两个，共五位（{[m['id'] for m in members]}）")
    c(served(ctx, run)["run"]["goal"] == GOAL, "目标就是写的那句")
    ctx.run(run).act("cancel")

    app.do("open start:ledger")
    st = app.until(lambda s: s["start"]["who"] == usual and "拉人一起做" in s["clickable"], "回到开始页，人选回到项目的 Agent")
    c(st["start"]["text"] == "", "写的话发出去了，框里空了")

    app.do(f"click {next(b for b in st['clickable'] if b.startswith('谁来做：'))}", "click 账本小组")
    st = app.do("click 移除苏禾")
    c("账本小组，这次改过" in st["texts"] and {"更新预设", "另存为新预设", "还原"} <= set(st["clickable"]), "从预设里去掉一个人，写着这次改过")
    st = app.do("click 还原")
    c(st["start"]["who"] == {"preset": "ledger"} and "移除苏禾" in st["clickable"] and "还原" not in st["clickable"], "还原后就是那个预设")

    app.do("click 谁来做：账本小组", f"click {GATHER}")
    st = app.until(lambda s: "临时队伍" in s["texts"] and picking(s), "预设的人留下，成了临时队伍")
    c(crew(st)[0] == LIN and "存为预设" in st["clickable"], "能存成新的预设")
    # The list goes first, and the panel comes once it has: a name filled in before finds no field.
    app.do("key escape", "click 存为预设")
    app.until(lambda s: "名字" in [f["name"] for f in s["fields"]], "存预设的面板打开", show=lambda s: (s["sheet"], s["unknown"]))
    app.do("fill 名字 对账小队", "click 保存")
    st = app.until(lambda s: s["sheet"] is None, "存好了，面板关上")
    kept = next((p["id"] for p in ctx.api("GET", "/api/setup")["presets"] if p["name"] == "对账小队"), None)
    c(kept and st["start"]["who"] == {"preset": kept}, "服务端有了这个预设，这次就交给它")

    # What is in the way: who cannot work is not in the list to pick from, but a preset may have them.
    app.do("start-text 写一页说明", 'start-who {"employee":"ledger-new"}')
    app.until(lambda s: "去检查" in s["clickable"], "写着 Agent 没通过检查，旁边有按钮", show=lambda s: s["start"])
    app.do("shot start-problem", "click 去检查")
    st = app.until(lambda s: s["settings"], "设置打开了")
    c(st["settingsTab"] == "agents", "落在设置的 Agent 页")
    st = app.do("back")
    c(not st["settings"] and st["start"]["text"] == "写一页说明" and st["start"]["who"] == {"employee": "ledger-new"}, "返回后写的话和人选都在")
    c(drawn(app.picture("start-problem")), "提示和按钮（start-problem.png）")

    app.do("open start", "start-project loose")
    st = app.until(lambda s: s["start"]["project"] is None and any(b.startswith("谁来做：") for b in s["clickable"]), "临时对话")
    st = app.do(f"click {next(b for b in st['clickable'] if b.startswith('谁来做：'))}")
    c("找人" in [f["name"] for f in st["fields"]] and not {GATHER, "账本小组", "加人", "拉人一起做"} & set(st["clickable"]), "临时对话只能选一个人，没有团队")
    setup = ctx.api("GET", "/api/setup?lang=zh")
    fixed = next(e["name"] for g in setup["employeeGroups"] if g["fixed"] for e in setup["employees"] if e["id"] in g["employees"])
    st = app.do(f"fill 找人 {fixed}")
    c(fixed in st["texts"] and not any(b.startswith("全选") for b in st["clickable"]), f"选一个人时照旧有「对话」分组的 {fixed}，没有「全选」")
    app.do("key escape")
    c(not app.do()["unknown"], f"没有不认的命令，执行中没有出错（{app.do()['unknown']}）")
    leave(app)
