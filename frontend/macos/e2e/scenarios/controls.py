"""The person's run operations: pause, interrupt, take over, switch controls, budget, cancel, delete."""

import os

from lib import paths_with, subtask, wait
from scenarios import listed, scenario


@scenario("controls")
def controls(ctx, c):
    """Run 操作：暂停与继续、打断后发消息、接管与交还（负责人在看板上读到用户介入）、切换控制项、没有预算可追加、状态冲突、取消、删除、暂停中交付后不再暂停"""
    t = ctx.team("controls", members=("m1", "m2", "m3"), script={"T1": ["slow", "ok"], "T2": ["slow"], "T3": ["ok"]})
    run = t.run("可以被操作的目标")
    run.orchestrate(subtask("T1", t.member("m1")), subtask("T2", t.member("m2")), subtask("T3", t.member("m3"), deps=["T1"]))
    run.wait_event("attempt.started", subtask="T1")
    run.wait_event("attempt.started", subtask="T2")

    run.act("pause")
    run.wait_event("run.paused")
    c(run.status() == "running", "暂停时 Run 仍是执行中，进行中的尝试继续")
    run.act("resume")
    run.wait_event("run.resumed")
    c(True, "继续")
    code, _ = run.act_error("resumeRun")
    c(code == 409, "Run 正在运行时不能「从中断处继续」（409）")
    code, _ = run.act_error("approve", key="nope", subtask="T1", allow=True)
    c(code == 400, "没有等待中的决定时审批返回 400")

    # Interrupt a turn, then talk to the session: the next prompt finishes the subtask.
    run.act("interrupt", subtask="T1")
    run.wait_event("session.interrupted", subtask="T1")
    c(True, "打断 T1 当前的一轮")
    wait(lambda: any("人工接管" in e["text"] for e in run.has("member.status", subtask="T1")), "T1 转为人工接管")
    c(True, "打断后转为人工接管")
    run.act("message", subtask="T1", text="按原来的说明继续")
    wait(lambda: len(run.has("member.message", subtask="T1")) >= 1, "T1 回复用户的消息")
    c(not run.has("subtask.succeeded", subtask="T1"), "人工接管时 Agent 的回复不自动结束任务")
    run.act("finish", subtask="T1")
    run.wait_event("subtask.succeeded", subtask="T1", timeout=60)
    c(run.wait_event("subtask.succeeded", subtask="T3", timeout=60), "用户以当前结果结束 T1，下游 T3 随后完成")

    # Take a session over and give it back; switch its controls.
    run.act("takeOver", subtask="T2")
    run.wait_event("session.taken_over", subtask="T2")
    run.act("handBack", subtask="T2")
    run.wait_event("session.handed_back", subtask="T2")
    c(True, "接管并交还 T2 的会话")
    # The lead runs the board, so the person's steps into collaborators' sessions reach it.
    board = run.read_board(lambda b: "交还给" in b, timeout=30)
    c(all(x in board for x in ("[用户介入] T1", "用户对", "按原来的说明继续", "以当前结果结束", "[用户介入] T2", "接管了", "交还给")),
      "负责人在看板上读到用户对 T1、T2 会话的介入（打断、消息、结束、接管、交还）")
    run.act("control", subtask="T2", id="mode", value="agent")
    switched = run.wait_event("session.control", subtask="T2", data__id="mode")
    c(switched["data"]["value"] == "agent" and switched["data"].get("by") == "user", "用户在会话中切换权限模式")
    wait(lambda: "set mode \"agent\"" in t.fake.calls(), "Agent 收到 set_config_option")
    code, _ = run.act_error("control", subtask="T2", id="mode", value="")
    c(code == 400, "空的控制项值被拒绝")
    code, _ = run.act_error("extendBudget", minutes=30)
    c(code == 400 and run.status() == "running", "任务没有时间和费用上限：不能追加预算，任务照常执行")

    code, _ = ctx.api_error("DELETE", ctx.at(run.id))
    c(code == 409, "进行中的 Run 不能删除（409）")
    if ctx.app:
        ctx.ui(c, run.id, lambda r, s: r["status"] == "running" and next(x for x in r["subtasks"] if x["id"] == "T2")["status"] == "running",
               "运行中：T2 执行中", pages=("subtask:T2",))
    run.act("cancel")
    run.wait_status("cancelled")
    c(True, "取消 Run，终止所有会话")
    ledger = ctx.api("GET", f"{ctx.at(run.id)}/usage")
    t2 = [a for a in ledger["attempts"] if a.get("subtask") == "T2"]
    c(t2 and t2[-1]["state"] == "cancelled", f"用量账本把进行中的 T2 尝试记为已取消：{[a['state'] for a in t2]}")
    code, _ = run.act_error("cancel")
    c(code == 400, f"已取消的 Run 不能再取消（{code}）")
    ctx.ui(c, run.id, lambda r, s: r["status"] == "cancelled", "Run 显示已停止", pages=("talk",))
    # Its sessions wrote nothing: no patch, and the answer says none (the patch is in worktrees).
    gone = ctx.api("DELETE", ctx.at(run.id))
    patch = os.path.join(ctx.home, "data", "deleted-runs", f"{run.id}.patch")
    c(gone.get("note") is None and not os.path.exists(patch), f"没有没提交的改动时，删除不存补丁，回答也不提（{gone.get('note')}）")
    code, _ = ctx.api_error("GET", ctx.at(run.id))
    c(code == 404, "删除后 Run 不存在（404）")
    c(run.id not in [r["id"] for r in ctx.api("GET", "/api/records?limit=500")["records"]], "删除后不在 Run 列表中")
    # Uncommitted changes of a deleted worktree are kept on purpose, as `data/deleted-runs/<run>.patch`.
    left = [p for p in paths_with(ctx.home, run.id) if os.sep + os.path.join("data", "deleted-runs") + os.sep not in p]
    c(not left, f"删除后 Janus home 中没有留下这个 Run 的任何东西（输出、日志、资源包、worktree）：{left}")
    if ctx.app:
        ctx.app.until(lambda s: any(p["id"] == t.project["id"] for p in s["sidebar"]["projects"]) and run.id not in listed(s, t.project["id"]),
                      "应用侧栏的项目里不再有它", "reload", f"open project:{t.project['id']}")
        c(True, "应用：删除的 Run 不再出现")

    # Delivered while paused: the delivery ends the pause, so the card shows the delivery and
    # neither pausing nor resuming is offered.
    held = t.run("暂停到交付的目标")
    held.wait_status("running")
    held.act("pause")
    held.wait_event("run.paused")
    code, _ = held.act_error("pause")
    c(code == 400, "已暂停的 Run 不能再暂停（400）")
    held.finish("暂停中完成")
    view = ctx.api("GET", f"{ctx.at(held.id)}/view")
    ok = {k: v["ok"] for k, v in view["actions"].items()}
    c(view["capsule"]["text"] in ("已交付 · 等你验收", "Delivered · Awaiting acceptance") and not view["run"]["paused"]
      and not ok["pause"] and not ok["resume"] and ok["accept"],
      f"暂停中交付的 Run 显示已交付、等你验收，不再暂停（{view['capsule']['text']}，{ok}）")
    ctx.ui(c, held.id, lambda r, s: r["status"] == "delivered" and not r["paused"] and r["capsule"] == view["capsule"]["text"],
           "暂停中交付的任务显示已交付、等你验收，不显示已暂停", pages=("talk",))
