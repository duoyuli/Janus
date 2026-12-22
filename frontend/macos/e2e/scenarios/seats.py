"""Agent seats: how many agent processes are open at once, and idle ones giving theirs back
(docs/domains/20261031-run_lifecycle.md#agent_seats)."""

from lib import wait
from scenarios import scenario


@scenario("seats", own=True)
def seats(ctx, c):
    """Agent 进程的上限：两个位置都被对话占着时，第三个对话等空位，闲得最久的对话让出位置、在应用里显示已关闭，给它发消息又会重新打开；值班的会话让出位置后记为已关闭，但不算等你处理，收件箱里没有它"""
    # A server of its own with two seats (one working goal run plus one).
    with ctx.private("seats", JANUS_MAX_RUNNING_RUNS="1", JANUS_MAX_AGENT_SESSIONS="2") as ctx:
        t = ctx.team("seats", members=("m1",))
        employee = t.member("m1")

        def events(run):
            return ctx.run(run).events()

        first = ctx.chat(employee, "一")
        second = ctx.chat(employee, "二")
        third = ctx.chat(employee, "三")
        parked = [e for e in events(first) if e["type"] == "session.parked"]
        c(parked and parked[0]["data"]["reason"] == "full", "两个位置都占着时，闲得最久的第一个对话让出位置")
        c(not [e for e in events(second) if e["type"] == "session.parked"], "只让出需要的那一个")
        c([e for e in events(third) if e["type"] == "member.status" and e["data"].get("status") == "waiting_for_seat"],
          "第三个对话先等空位，并写明在等")
        wait(lambda: ctx.api("GET", ctx.at(first))["run"]["status"] == "interrupted", "第一个对话记为已关闭", 30)
        if ctx.app:
            st = ctx.app.until(lambda s: next((r["status"] for r in s.get("chats", []) if r["id"] == first), None) == "interrupted",
                               "应用里第一个对话显示已关闭", "reload")
            ctx.app.do("open new-chat", "shot seats-chats")
            c(True, "应用：让出位置的对话在列表里是已关闭（seats-chats.png）")
        ctx.api("POST", f"{ctx.at(first)}/actions", {"type": "message", "member": "lead", "text": "回来"})
        wait(lambda: ctx.replied(first, "回来"), "让出位置的对话再收到消息时重新打开并回复", 60)
        c(ctx.api("GET", ctx.at(first))["run"]["status"] == "running", "重新打开的对话又在会话中")
        for run in (first, second, third):
            ctx.api("DELETE", ctx.at(run))

        # A Loop between wakes gives its seat back the same way; that is how it rests, not a
        # stopped run waiting on the person.
        made = ctx.api("POST", f"/api/projects/{t.project['id']}/loops", {"prompt": "巡检", "schedule": None, "wakeNow": True, "by": {"employee": employee}, "to": None})
        loop_id, loop_run = made["id"], made["solo"]
        wait(lambda: [e for e in events(loop_run) if e["type"] == "loop.slept"], "值班醒来一次", 60)
        fourth, fifth = ctx.chat(employee, "四"), ctx.chat(employee, "五")
        wait(lambda: ctx.api("GET", ctx.at(loop_run))["run"]["status"] == "interrupted", "值班的会话让出位置，记为已关闭", 30)
        c([e for e in events(loop_run) if e["type"] == "session.parked"], "两个位置都占着时，闲着的值班让出位置")
        if ctx.app:
            st = ctx.app.until(lambda s: any(l["id"] == loop_id for l in s.get("loops", [])), "应用读到值班", "reload", f"open home:{t.project['id']}")
            mine = [e for e in st.get("pending", []) if e["run"] == loop_run]
            c(not mine, f"应用：让出位置的值班不在收件箱里（{[e['kind'] for e in mine]}）")
        ctx.api("DELETE", f"/api/loops/{loop_id}")
        for run in (fourth, fifth):
            ctx.api("DELETE", ctx.at(run))
